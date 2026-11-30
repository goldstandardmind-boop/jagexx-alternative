//! Persistent app data: accounts (with tokens) and settings.
//! Saved as one DPAPI-encrypted file in %APPDATA%\com.altdeck.launcher.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Tokens {
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub id_token: Option<String>,
    pub consent_id_token: Option<String>,
    pub session_id: Option<String>,
    /// Unix seconds when the access token expires.
    pub expires_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub account_id: String,
    pub display_name: Option<String>,
    pub is_member: Option<bool>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Account {
    /// Local id; also names this account's private browser profile folder.
    pub id: String,
    /// Jagex account subject (from the id token).
    pub sub: String,
    pub label: String,
    pub characters: Vec<Character>,
    pub tokens: Tokens,
    pub needs_login: bool,
    /// Unix seconds of the last successful token refresh or session check.
    pub last_ok: i64,
}

/// A daily time window, e.g. 06:00-17:00 or 18:00-04:00 (crosses midnight).
/// The XP gained inside it is posted to Discord when it ends.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ReportWindow {
    pub start: String,
    pub end: String,
    /// Who works this shift. Empty = use the PC's worker name.
    #[serde(default)]
    pub worker: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub client_paths: HashMap<String, String>,
    pub selected_client: String,
    pub selected_character: Option<String>,
    pub theme: String,
    pub discord_webhook: Option<String>,
    pub reports_enabled: bool,
    pub report_windows: Vec<ReportWindow>,
    /// Name for this PC / its worker, shown on every Discord report.
    pub worker_name: String,
    /// Open automatically (minimized) when Windows starts.
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            client_paths: HashMap::new(),
            selected_client: "runelite".into(),
            selected_character: None,
            theme: "dark".into(),
            discord_webhook: None,
            reports_enabled: false,
            report_windows: vec![
                ReportWindow { start: "06:00".into(), end: "18:00".into(), worker: String::new() },
                ReportWindow { start: "18:00".into(), end: "04:00".into(), worker: String::new() },
            ],
            worker_name: std::env::var("COMPUTERNAME").unwrap_or_default(),
            autostart: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Store {
    pub accounts: Vec<Account>,
    pub settings: Settings,
}

impl Store {
    pub fn load(path: &Path) -> Store {
        let Ok(bytes) = std::fs::read(path) else { return Store::default() };
        crate::crypto::unprotect(&bytes)
            .ok()
            .and_then(|plain| serde_json::from_slice(&plain).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let plain = serde_json::to_vec(self)?;
        let enc = crate::crypto::protect(&plain)?;
        // Write to a temp file then rename, so a crash never leaves a half-written store.
        let tmp: PathBuf = path.with_extension("tmp");
        std::fs::write(&tmp, enc)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn account_mut(&mut self, id: &str) -> Option<&mut Account> {
        self.accounts.iter_mut().find(|a| a.id == id)
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
