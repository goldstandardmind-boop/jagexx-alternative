mod auth;
mod callback;
mod clients;
mod crypto;
mod stats;
mod store;

use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use store::{now, Account, Settings, Store};
use tauri::{AppHandle, Emitter, Manager, State};

static LOG_PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Appends a line to %APPDATA%\com.altdeck.launcher\altdeck.log (never tokens or codes).
pub(crate) fn log(msg: &str) {
    use std::io::Write;
    if let Some(p) = LOG_PATH.get() {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "[{}] {msg}", now());
        }
    }
}

/// How often the background task refreshes tokens so they never expire.
const KEEPALIVE_EVERY: Duration = Duration::from_secs(4 * 60 * 60);

struct AppState {
    store: Mutex<Store>,
    store_path: PathBuf,
    profiles_dir: PathBuf,
    http: reqwest::Client,
    /// Only one login/refresh at a time: refresh tokens rotate, and two
    /// refreshes racing with the same token can get it revoked.
    auth_lock: tokio::sync::Mutex<()>,
    pending: Mutex<Option<(auth::PendingLogin, Option<String>)>>,
    consent_paste: Mutex<Option<tokio::sync::oneshot::Sender<String>>>,
}

impl AppState {
    fn save(&self) {
        let s = self.store.lock().unwrap();
        if let Err(e) = s.save(&self.store_path) {
            eprintln!("failed to save store: {e}");
        }
    }
    fn profile(&self, id: &str) -> PathBuf {
        self.profiles_dir.join(id)
    }
    fn account(&self, id: &str) -> Result<Account, String> {
        self.store.lock().unwrap().accounts.iter().find(|a| a.id == id).cloned().ok_or("Account not found".into())
    }
    fn put_account(&self, acc: Account) {
        let mut s = self.store.lock().unwrap();
        if let Some(a) = s.account_mut(&acc.id) {
            *a = acc;
        }
    }
}

/// What the UI sees: everything except the tokens.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountView {
    id: String,
    label: String,
    characters: Vec<store::Character>,
    needs_login: bool,
    last_ok: i64,
}

impl From<&Account> for AccountView {
    fn from(a: &Account) -> Self {
        AccountView { id: a.id.clone(), label: a.label.clone(), characters: a.characters.clone(), needs_login: a.needs_login, last_ok: a.last_ok }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StateView {
    accounts: Vec<AccountView>,
    settings: Settings,
    clients: Vec<clients::ClientInfo>,
}

fn view(state: &AppState) -> StateView {
    let s = state.store.lock().unwrap();
    StateView {
        accounts: s.accounts.iter().map(AccountView::from).collect(),
        settings: s.settings.clone(),
        clients: clients::list(&s.settings.client_paths),
    }
}

#[tauri::command]
fn get_state(state: State<'_, AppState>) -> StateView {
    view(&state)
}

/// Step 1 of browser sign-in: opens the Jagex login in the user's browser.
/// `relogin_id` is set when signing an existing account in again.
#[tauri::command]
fn browser_login_start(app: AppHandle, state: State<'_, AppState>, relogin_id: Option<String>) -> Result<(), String> {
    let pending = auth::start_browser_login(&app)?;
    *state.pending.lock().unwrap() = Some((pending, relogin_id));
    Ok(())
}

/// Step 2: the user pasted the link from the browser's address bar.
#[tauri::command]
async fn browser_login_finish(app: AppHandle, state: State<'_, AppState>, link: String) -> Result<StateView, String> {
    let (pending, relogin_id) = state.pending.lock().unwrap().clone().ok_or("Click Add Jagex Account first.")?;
    let _guard = state.auth_lock.lock().await;
    let (paste_tx, paste_rx) = tokio::sync::oneshot::channel();
    *state.consent_paste.lock().unwrap() = Some(paste_tx);

    let id = relogin_id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
    let result = auth::finish_browser_login(&app, &state.http, pending, &link, id, paste_rx).await;
    *state.consent_paste.lock().unwrap() = None;
    let acc = result.map_err(|e| {
        log(&format!("browser sign-in failed: {e}"));
        e
    })?;
    *state.pending.lock().unwrap() = None;

    {
        let mut s = state.store.lock().unwrap();
        let existing = s.accounts.iter_mut().find(|a| Some(&a.id) == relogin_id.as_ref() || a.sub == acc.sub);
        match existing {
            Some(old) => {
                let label = old.label.clone();
                let keep_id = old.id.clone();
                *old = Account { label, id: keep_id, ..acc };
            }
            None => s.accounts.push(acc),
        }
    }
    state.save();
    Ok(view(&state))
}

/// Fallback for step 3: the user pasted the http://localhost/... address.
#[tauri::command]
fn submit_consent_link(state: State<'_, AppState>, link: String) -> Result<(), String> {
    let tx = state.consent_paste.lock().unwrap().take().ok_or("Not waiting for that link right now.")?;
    tx.send(link).map_err(|_| "Sign-in already finished.".to_string())
}

#[tauri::command]
fn browser_login_cancel(state: State<'_, AppState>) {
    *state.pending.lock().unwrap() = None;
    // Dropping the sender ends a waiting finish step.
    *state.consent_paste.lock().unwrap() = None;
}

#[tauri::command]
fn remove_account(state: State<'_, AppState>, id: String) -> StateView {
    state.store.lock().unwrap().accounts.retain(|a| a.id != id);
    let _ = std::fs::remove_dir_all(state.profile(&id));
    state.save();
    view(&state)
}

#[tauri::command]
fn rename_account(state: State<'_, AppState>, id: String, label: String) -> StateView {
    if let Some(a) = state.store.lock().unwrap().account_mut(&id) {
        a.label = label.trim().to_string();
    }
    state.save();
    view(&state)
}

#[tauri::command]
async fn check_account(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<StateView, String> {
    let _guard = state.auth_lock.lock().await;
    let mut acc = state.account(&id)?;
    let r = auth::ensure_session(&app, &state.http, &mut acc, state.profile(&id), true).await;
    state.put_account(acc);
    state.save();
    r.map(|_| view(&state))
}

#[tauri::command]
async fn launch(app: AppHandle, state: State<'_, AppState>, account_id: String, character_id: String, client: String) -> Result<StateView, String> {
    let exe = {
        let s = state.store.lock().unwrap();
        clients::resolve(&client, &s.settings.client_paths)
    }
    .ok_or("That client is not installed. Set its location in Settings.")?;

    let _guard = state.auth_lock.lock().await;
    let mut acc = state.account(&account_id)?;
    let r = auth::ensure_session(&app, &state.http, &mut acc, state.profile(&account_id), true).await;
    let session = acc.tokens.session_id.clone();
    let name = acc.characters.iter().find(|c| c.account_id == character_id).and_then(|c| c.display_name.clone());
    state.put_account(acc);
    {
        let mut s = state.store.lock().unwrap();
        s.settings.selected_client = client.clone();
        s.settings.selected_character = Some(character_id.clone());
    }
    state.save();
    r?;
    clients::launch(&exe, &session.ok_or(auth::NEEDS_LOGIN)?, &character_id, name.as_deref())?;
    Ok(view(&state))
}

#[tauri::command]
fn set_client_path(state: State<'_, AppState>, key: String, path: Option<String>) -> StateView {
    {
        let mut s = state.store.lock().unwrap();
        match path {
            Some(p) if !p.trim().is_empty() => s.settings.client_paths.insert(key, p),
            _ => s.settings.client_paths.remove(&key),
        };
    }
    state.save();
    view(&state)
}

#[tauri::command]
fn set_selection(state: State<'_, AppState>, client: Option<String>, character: Option<String>, theme: Option<String>) {
    {
        let mut s = state.store.lock().unwrap();
        if let Some(c) = client {
            s.settings.selected_client = c;
        }
        if character.is_some() {
            s.settings.selected_character = character;
        }
        if let Some(t) = theme {
            s.settings.theme = t;
        }
    }
    state.save();
}

#[tauri::command]
async fn get_hiscores(state: State<'_, AppState>, name: String) -> Result<serde_json::Value, String> {
    stats::hiscores(&state.http, &name).await
}

#[tauri::command]
async fn get_gains(state: State<'_, AppState>, name: String) -> Result<serde_json::Value, String> {
    stats::gains(&state.http, &name).await
}

/// Every few hours, refresh each account's tokens and check its session,
/// so nothing expires while the app is running. Never shows a window.
async fn keepalive(app: AppHandle) {
    loop {
        let state = app.state::<AppState>();
        let ids: Vec<String> = state.store.lock().unwrap().accounts.iter().filter(|a| !a.needs_login).map(|a| a.id.clone()).collect();
        for id in ids {
            let _guard = state.auth_lock.lock().await;
            let Ok(mut acc) = state.account(&id) else { continue };
            // Rotate the refresh token first; this is what keeps the login alive long-term.
            if acc.tokens.refresh_token.is_some() {
                match auth::refresh_tokens(&state.http, &mut acc.tokens).await {
                    Ok(()) => acc.last_ok = now(),
                    Err(e) if e == auth::NEEDS_LOGIN => acc.needs_login = true,
                    Err(_) => {} // offline: try again next round
                }
                // Save right away so a crash never loses the newly rotated token.
                state.put_account(acc.clone());
                state.save();
            }
            if !acc.needs_login {
                let _ = auth::ensure_session(&app, &state.http, &mut acc, state.profile(&id), false).await;
                state.put_account(acc);
                state.save();
            }
        }
        let _ = app.emit("state-changed", ());
        tokio::time::sleep(KEEPALIVE_EVERY).await;
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data = app.path().app_data_dir()?;
            let _ = std::fs::create_dir_all(&data);
            let _ = LOG_PATH.set(data.join("altdeck.log"));
            log(concat!("AltDeck ", env!("CARGO_PKG_VERSION"), " started"));
            let store_path = data.join("store.bin");
            let state = AppState {
                store: Mutex::new(Store::load(&store_path)),
                store_path,
                profiles_dir: data.join("profiles"),
                http: reqwest::Client::builder()
                    .user_agent(concat!("AltDeck/", env!("CARGO_PKG_VERSION")))
                    .timeout(Duration::from_secs(20))
                    .build()?,
                auth_lock: tokio::sync::Mutex::new(()),
                pending: Mutex::new(None),
                consent_paste: Mutex::new(None),
            };
            app.manage(state);
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                // Let the UI load first.
                tokio::time::sleep(Duration::from_secs(5)).await;
                keepalive(handle).await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            browser_login_start,
            browser_login_finish,
            submit_consent_link,
            browser_login_cancel,
            remove_account,
            rename_account,
            check_account,
            launch,
            set_client_path,
            set_selection,
            get_hiscores,
            get_gains
        ])
        .run(tauri::generate_context!())
        .expect("error while running AltDeck");
}
