//! Jagex account login (OAuth2 + PKCE), token refresh and game sessions.
//!
//! The flow mirrors what the official Jagex Launcher does:
//!   1. Sign in at account.jagex.com in a small browser window -> auth code
//!   2. Exchange the code for access / refresh / id tokens
//!   3. "Consent" step with the id token -> a second id token
//!   4. POST that id token to the game-session API -> session id
//!   5. The game client gets JX_SESSION_ID / JX_CHARACTER_ID / JX_DISPLAY_NAME
//!
//! Staying logged in: the refresh token is used regularly (see the keepalive
//! loop in lib.rs) so it keeps rotating instead of expiring, and each account
//! has its own browser profile so the consent step usually finishes without clicks.

use crate::store::{now, Account, Character, Tokens};
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use rand::{distributions::Alphanumeric, Rng};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};

const AUTH_URL: &str = "https://account.jagex.com/oauth2/auth";
const TOKEN_URL: &str = "https://account.jagex.com/oauth2/token";
const SESSIONS_URL: &str = "https://auth.jagex.com/game-session/v1/sessions";
const ACCOUNTS_URL: &str = "https://auth.jagex.com/game-session/v1/accounts";
const LAUNCHER_CLIENT_ID: &str = "com_jagex_auth_desktop_launcher";
const LAUNCHER_REDIRECT: &str = "https://secure.runescape.com/m=weblogin/launcher-redirect";
const CONSENT_CLIENT_ID: &str = "1fddee4e-b100-4f4e-b2b0-097f9088f9d2";
const CONSENT_REDIRECT: &str = "http://localhost";
const LOGIN_SCOPES: &str = "openid offline gamesso.token.create user.profile.read";

/// Returned when the saved tokens can no longer be used and the user has to sign in again.
pub const NEEDS_LOGIN: &str = "NEEDS_LOGIN";

fn random_string(len: usize) -> String {
    rand::thread_rng().sample_iter(&Alphanumeric).take(len).map(char::from).collect()
}

fn pkce_pair() -> (String, String) {
    let verifier = random_string(64);
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    (verifier, challenge)
}

/// Reads one claim from a JWT payload (no signature check: only used for ids and labels).
pub fn jwt_claim(token: &str, claim: &str) -> Option<String> {
    let payload = token.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .or_else(|_| URL_SAFE.decode(payload))
        .ok()?;
    let v: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    match &v[claim] {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn query_param(url: &Url, key: &str) -> Option<String> {
    url.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned())
}

fn fragment_param(url: &Url, key: &str) -> Option<String> {
    let frag = url.fragment()?;
    url::form_urlencoded::parse(frag.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

/// How the sign-in window behaves.
#[derive(Clone, Copy)]
#[allow(dead_code)]
enum Show {
    /// Visible from the start (normal login).
    Now,
    /// Hidden; shown to the user if it has not finished after this long.
    AfterDelay(Duration),
    /// Hidden; give up after this long (background refresh, never pops up).
    Never(Duration),
}

type Matcher = Arc<dyn Fn(&Url) -> bool + Send + Sync>;

/// URL for the log, without query strings or fragments (they can hold codes and tokens).
fn safe_url(u: &Url) -> String {
    format!("{}://{}{}", u.scheme(), u.host_str().unwrap_or(""), u.path())
}

const NO_LOAD: &str = "NO_LOAD";

/// Opens a browser window at `start` and resolves with the first URL that `is_done`
/// accepts (that navigation is cancelled). Tries the account's own profile folder
/// first; if the page never starts loading there (a WebView2 quirk on some PCs),
/// retries in a private window without one.
async fn browser_flow(app: &AppHandle, profile_dir: PathBuf, start: Url, is_done: Matcher, show: Show) -> Result<Url, String> {
    match browser_flow_once(app, Some(profile_dir), start.clone(), is_done.clone(), show).await {
        Err(e) if e == NO_LOAD => {
            crate::log("profile window never loaded; retrying without a profile folder");
            match browser_flow_once(app, None, start, is_done, show).await {
                Err(e) if e == NO_LOAD => Err("The Jagex sign-in page didn't load. Check your internet connection and try again.".into()),
                other => other,
            }
        }
        other => other,
    }
}

async fn browser_flow_once(app: &AppHandle, profile_dir: Option<PathBuf>, start: Url, is_done: Matcher, show: Show) -> Result<Url, String> {
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<Url, String>>();
    let tx = Arc::new(Mutex::new(Some(tx)));
    let loaded = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let label = format!("auth-{}", random_string(8));
    crate::log(&format!("open window {label} profile={} start={}", profile_dir.is_some(), safe_url(&start)));

    let nav_tx = tx.clone();
    let nav_loaded = loaded.clone();
    let load_flag = loaded.clone();
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(start))
        .title("Sign in to your Jagex account")
        .inner_size(500.0, 780.0)
        .center()
        .visible(matches!(show, Show::Now))
        .on_navigation(move |url| {
            nav_loaded.store(true, std::sync::atomic::Ordering::SeqCst);
            crate::log(&format!("navigate {}", safe_url(url)));
            if is_done(url) {
                if let Some(tx) = nav_tx.lock().unwrap().take() {
                    let _ = tx.send(Ok(url.clone()));
                }
                return false;
            }
            true
        })
        .on_page_load(move |_w, payload| {
            load_flag.store(true, std::sync::atomic::Ordering::SeqCst);
            crate::log(&format!("page {:?} {}", payload.event(), safe_url(payload.url())));
        });
    builder = match profile_dir {
        Some(dir) => {
            let _ = std::fs::create_dir_all(&dir);
            builder.data_directory(dir)
        }
        None => builder.incognito(true),
    };
    let window = builder.build().map_err(|e| {
        crate::log(&format!("window build failed: {e}"));
        format!("Could not open sign-in window: {e}")
    })?;

    // Watchdog: if nothing at all has loaded after 10 s, give up on this window.
    let wd_tx = tx.clone();
    let wd_loaded = loaded.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        if !wd_loaded.load(std::sync::atomic::Ordering::SeqCst) {
            if let Some(tx) = wd_tx.lock().unwrap().take() {
                let _ = tx.send(Err(NO_LOAD.into()));
            }
        }
    });

    let close_tx = tx.clone();
    window.on_window_event(move |ev| {
        if matches!(ev, WindowEvent::Destroyed | WindowEvent::CloseRequested { .. }) {
            if let Some(tx) = close_tx.lock().unwrap().take() {
                let _ = tx.send(Err("Sign-in window was closed".into()));
            }
        }
    });

    let cancelled = || Err::<Url, String>("Sign-in cancelled".into());
    let mut rx = rx;
    let result = match show {
        Show::Now => rx.await.unwrap_or_else(|_| cancelled()),
        Show::AfterDelay(d) => match tokio::time::timeout(d, &mut rx).await {
            Ok(r) => r.unwrap_or_else(|_| cancelled()),
            Err(_) => {
                // Jagex wants the user (password, 2FA or a captcha): show the window.
                let _ = window.show();
                let _ = window.set_focus();
                rx.await.unwrap_or_else(|_| cancelled())
            }
        },
        Show::Never(d) => match tokio::time::timeout(d, &mut rx).await {
            Ok(r) => r.unwrap_or_else(|_| cancelled()),
            Err(_) => Err("Silent sign-in timed out".into()),
        },
    };
    if let Err(e) = &result {
        crate::log(&format!("window {label} ended: {e}"));
    }
    let _ = window.destroy();
    result
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    id_token: Option<String>,
    expires_in: Option<i64>,
}

impl TokenResponse {
    fn apply(self, t: &mut Tokens) {
        if self.access_token.is_some() {
            t.access_token = self.access_token;
        }
        // Refresh tokens rotate: always keep the newest one.
        if self.refresh_token.is_some() {
            t.refresh_token = self.refresh_token;
        }
        if self.id_token.is_some() {
            t.id_token = self.id_token;
        }
        t.expires_at = now() + self.expires_in.unwrap_or(1800);
    }
}

async fn post_token(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<TokenResponse, String> {
    let res = http.post(TOKEN_URL).form(form).send().await.map_err(|e| format!("Network error: {e}"))?;
    let status = res.status();
    if !status.is_success() {
        let body = res.text().await.unwrap_or_default();
        // Jagex's error body is like {"error":"invalid_grant","error_description":"..."}; no secrets.
        let short: String = body.chars().take(300).collect();
        crate::log(&format!("token endpoint {status}: {short}"));
        if status.as_u16() == 400 || status.as_u16() == 401 {
            return Err(NEEDS_LOGIN.into());
        }
        return Err(format!("Token request failed ({status}): {body}"));
    }
    res.json().await.map_err(|e| format!("Bad token response: {e}"))
}

/// Uses the refresh token to get fresh tokens. Rotates the refresh token.
pub async fn refresh_tokens(http: &reqwest::Client, t: &mut Tokens) -> Result<(), String> {
    let rt = t.refresh_token.clone().ok_or(NEEDS_LOGIN)?;
    post_token(
        http,
        &[("grant_type", "refresh_token"), ("client_id", LAUNCHER_CLIENT_ID), ("refresh_token", &rt)],
    )
    .await?
    .apply(t);
    Ok(())
}

/// The consent step: turns the login id token into the id token the game-session API accepts.
async fn consent(app: &AppHandle, profile: PathBuf, id_token: &str, show: Show) -> Result<String, String> {
    let state = random_string(32);
    let nonce = random_string(48);
    let mut url = Url::parse(AUTH_URL).unwrap();
    url.query_pairs_mut()
        .append_pair("id_token_hint", id_token)
        .append_pair("nonce", &nonce)
        .append_pair("prompt", "consent")
        .append_pair("redirect_uri", CONSENT_REDIRECT)
        .append_pair("response_type", "id_token code")
        .append_pair("state", &state)
        .append_pair("client_id", CONSENT_CLIENT_ID)
        .append_pair("scope", "openid offline");

    let done = browser_flow(app, profile, url, Arc::new(|u: &Url| u.host_str() == Some("localhost")), show).await?;

    let got_state = fragment_param(&done, "state").or_else(|| query_param(&done, "state"));
    if got_state.as_deref() != Some(state.as_str()) {
        return Err("Consent state mismatch".into());
    }
    fragment_param(&done, "id_token")
        .or_else(|| query_param(&done, "id_token"))
        .ok_or_else(|| "Consent step returned no id token".into())
}

async fn create_session(http: &reqwest::Client, consent_id_token: &str) -> Result<String, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Resp {
        session_id: String,
    }
    let res = http
        .post(SESSIONS_URL)
        .json(&serde_json::json!({ "idToken": consent_id_token }))
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Game session request failed ({})", res.status()));
    }
    Ok(res.json::<Resp>().await.map_err(|e| format!("Bad session response: {e}"))?.session_id)
}

/// Lists the characters on the account. Fails if the session id is no longer valid.
pub async fn fetch_characters(http: &reqwest::Client, session_id: &str) -> Result<Vec<Character>, String> {
    let res = http
        .get(format!("{ACCOUNTS_URL}?fetchMembership=true"))
        .bearer_auth(session_id)
        .send()
        .await
        .map_err(|e| format!("Network error: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("Session no longer valid ({})", res.status()));
    }
    let list: Vec<serde_json::Value> = res.json().await.map_err(|e| format!("Bad accounts response: {e}"))?;
    Ok(list
        .into_iter()
        .filter_map(|v| {
            let id = match v.get("accountId")? {
                serde_json::Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let member = v
                .get("isMember")
                .or_else(|| v.get("membership").and_then(|m| m.get("isMember")))
                .or_else(|| v.get("membership").and_then(|m| m.get("member")))
                .and_then(|m| m.as_bool());
            Some(Character {
                account_id: id,
                display_name: v.get("displayName").and_then(|d| d.as_str()).map(String::from),
                is_member: member,
            })
        })
        .collect())
}

/// A sign-in started in the user's own browser, waiting for the pasted link.
#[derive(Clone)]
pub struct PendingLogin {
    pub verifier: String,
    pub state: String,
}

/// Opens the Jagex login in the user's default browser (Chrome passes Cloudflare
/// where the built-in window may not). Returns what is needed to finish it.
pub fn start_browser_login(app: &AppHandle) -> Result<PendingLogin, String> {
    use tauri_plugin_opener::OpenerExt;
    let (verifier, challenge) = pkce_pair();
    let state = random_string(32);
    let mut url = Url::parse(AUTH_URL).unwrap();
    url.query_pairs_mut()
        .append_pair("auth_method", "")
        .append_pair("login_type", "")
        .append_pair("flow", "launcher")
        .append_pair("response_type", "code")
        .append_pair("client_id", LAUNCHER_CLIENT_ID)
        .append_pair("redirect_uri", LAUNCHER_REDIRECT)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("prompt", "login")
        .append_pair("scope", LOGIN_SCOPES)
        .append_pair("state", &state);
    crate::log("opening browser for login");
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|e| format!("Could not open your browser: {e}"))?;
    Ok(PendingLogin { verifier, state })
}

/// Finishes a browser sign-in from the link the user pasted (the
/// secure.runescape.com/m=weblogin/launcher-redirect?code=... address).
/// `paste_rx` receives a pasted consent link if the automatic catch fails.
pub async fn finish_browser_login(
    app: &AppHandle,
    http: &reqwest::Client,
    pending: PendingLogin,
    pasted: &str,
    local_id: String,
    paste_rx: tokio::sync::oneshot::Receiver<String>,
) -> Result<Account, String> {
    let link = Url::parse(pasted.trim())
        .map_err(|_| "That doesn't look like a link. Copy the whole address from your browser's address bar.".to_string())?;
    let code = query_param(&link, "code")
        .ok_or("That link has no login code in it. Copy the address of the page you land on after signing in.")?;
    if query_param(&link, "state").as_deref() != Some(pending.state.as_str()) {
        return Err("That link is from an older sign-in. Click Add Jagex Account and try again.".into());
    }

    let mut tokens = Tokens::default();
    post_token(
        http,
        &[
            ("grant_type", "authorization_code"),
            ("client_id", LAUNCHER_CLIENT_ID),
            ("code", &code),
            ("code_verifier", &pending.verifier),
            ("redirect_uri", LAUNCHER_REDIRECT),
        ],
    )
    .await
    .map_err(|e| if e == NEEDS_LOGIN { "Jagex rejected that link (it may have expired). Please sign in again.".into() } else { e })?
    .apply(&mut tokens);
    crate::log("login code exchanged");

    let id_token = tokens.id_token.clone().ok_or("Login returned no id token")?;
    let sub = jwt_claim(&id_token, "sub").unwrap_or_else(|| local_id.clone());

    let consent_token = consent_in_browser(app, &id_token, Some(paste_rx)).await?;
    let session = create_session(http, &consent_token).await?;
    let characters = fetch_characters(http, &session).await?;
    crate::log(&format!("signed in, {} character(s)", characters.len()));
    tokens.consent_id_token = Some(consent_token);
    tokens.session_id = Some(session);

    let label = jwt_claim(&id_token, "nickname")
        .or_else(|| jwt_claim(&id_token, "email"))
        .or_else(|| characters.first().and_then(|c| c.display_name.clone()))
        .unwrap_or_else(|| "Jagex account".into());

    Ok(Account { id: local_id, sub, label, characters, tokens, needs_login: false, last_ok: now() })
}

/// The consent step in the user's browser. Jagex redirects to http://localhost,
/// which a tiny local server catches automatically. If that can't work (port 80
/// in use), the user can paste the localhost address instead via `paste_rx`.
pub async fn consent_in_browser(app: &AppHandle, id_token: &str, paste_rx: Option<tokio::sync::oneshot::Receiver<String>>) -> Result<String, String> {
    use tauri_plugin_opener::OpenerExt;
    let state = random_string(32);
    let nonce = random_string(48);
    let mut url = Url::parse(AUTH_URL).unwrap();
    url.query_pairs_mut()
        .append_pair("id_token_hint", id_token)
        .append_pair("nonce", &nonce)
        .append_pair("prompt", "consent")
        .append_pair("redirect_uri", CONSENT_REDIRECT)
        .append_pair("response_type", "id_token code")
        .append_pair("state", &state)
        .append_pair("client_id", CONSENT_CLIENT_ID)
        .append_pair("scope", "openid offline");

    let (srv_tx, srv_rx) = tokio::sync::oneshot::channel::<String>();
    let server = crate::callback::start(srv_tx).await;
    if let Err(e) = &server {
        crate::log(&format!("local callback server unavailable: {e}"));
    }
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|e| format!("Could not open your browser: {e}"))?;
    crate::log("opened browser for consent");

    let pasted = async move {
        match paste_rx {
            Some(rx) => rx.await.ok(),
            None => std::future::pending().await,
        }
    };
    let got = tokio::select! {
        r = srv_rx => r.ok(),
        p = pasted => p,
        _ = tokio::time::sleep(Duration::from_secs(300)) => None,
    };
    if let Ok(handle) = server {
        handle.abort();
    }
    let got = got.ok_or("Timed out waiting for the Jagex page in your browser. Please try again.")?;
    let done = Url::parse(got.trim()).map_err(|_| "That doesn't look like a link.".to_string())?;

    let got_state = fragment_param(&done, "state").or_else(|| query_param(&done, "state"));
    if got_state.as_deref() != Some(state.as_str()) {
        return Err("Consent link didn't match. Please try again.".into());
    }
    fragment_param(&done, "id_token")
        .or_else(|| query_param(&done, "id_token"))
        .ok_or_else(|| "The Jagex page returned no id token".into())
}

/// Makes sure the account has a working game session, trying the cheapest fix first:
///   saved session -> new session from saved consent token -> refresh + silent consent.
/// With `interactive`, the consent window is shown if Jagex needs the user;
/// otherwise (background keepalive) it never pops up.
pub async fn ensure_session(app: &AppHandle, http: &reqwest::Client, acc: &mut Account, profile: PathBuf, interactive: bool) -> Result<(), String> {
    if let Some(sid) = acc.tokens.session_id.clone() {
        if let Ok(chars) = fetch_characters(http, &sid).await {
            acc.characters = chars;
            acc.needs_login = false;
            acc.last_ok = now();
            return Ok(());
        }
    }

    if let Some(ct) = acc.tokens.consent_id_token.clone() {
        if let Ok(sid) = create_session(http, &ct).await {
            if let Ok(chars) = fetch_characters(http, &sid).await {
                acc.tokens.session_id = Some(sid);
                acc.characters = chars;
                acc.needs_login = false;
                acc.last_ok = now();
                return Ok(());
            }
        }
    }

    if let Err(e) = refresh_tokens(http, &mut acc.tokens).await {
        if e == NEEDS_LOGIN {
            acc.needs_login = true;
        }
        return Err(e);
    }
    let id_token = acc.tokens.id_token.clone().ok_or(NEEDS_LOGIN)?;
    // Try silently in a hidden window first; if Jagex/Cloudflare needs the user,
    // finish in their browser (only when they pressed Play, never in the background).
    let ct = match consent(app, profile, &id_token, Show::Never(Duration::from_secs(25))).await {
        Ok(ct) => ct,
        Err(e) if !interactive => return Err(e),
        Err(_) => consent_in_browser(app, &id_token, None).await?,
    };
    let sid = create_session(http, &ct).await?;
    acc.characters = fetch_characters(http, &sid).await?;
    acc.tokens.consent_id_token = Some(ct);
    acc.tokens.session_id = Some(sid);
    acc.needs_login = false;
    acc.last_ok = now();
    Ok(())
}
