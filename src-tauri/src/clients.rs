//! Finds installed game clients and launches them with a Jagex game session.

use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfo {
    pub key: String,
    pub name: String,
    pub game: String,
    pub path: Option<String>,
    pub installed: bool,
    pub custom: bool,
}

const CLIENTS: &[(&str, &str, &str)] = &[
    ("rs3", "RS3", "rs3"),
    ("osrs", "OSRS Official", "osrs"),
    ("runelite", "RuneLite", "osrs"),
    ("hdos", "HDOS", "osrs"),
];

fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from)
}

/// Common install locations on Windows for each client.
fn candidates(key: &str) -> Vec<PathBuf> {
    let pf86 = env_path("ProgramFiles(x86)");
    let pf = env_path("ProgramFiles");
    let local = env_path("LOCALAPPDATA");
    let pdata = env_path("ProgramData");
    let home = env_path("USERPROFILE");
    let mut out = Vec::new();
    let mut add = |base: &Option<PathBuf>, rel: &str| {
        if let Some(b) = base {
            out.push(b.join(rel));
        }
    };
    match key {
        "rs3" => {
            add(&pf86, r"Jagex Launcher\Games\RuneScape\RuneScape.exe");
            add(&pf, r"Jagex Launcher\Games\RuneScape\RuneScape.exe");
            add(&pdata, r"Jagex\launcher\rs2client.exe");
            add(&pf, r"Jagex\RuneScape Launcher\RuneScape.exe");
        }
        "osrs" => {
            add(&pf86, r"Jagex Launcher\Games\Old School RuneScape\Client\osclient.exe");
            add(&pf, r"Jagex Launcher\Games\Old School RuneScape\Client\osclient.exe");
            add(&local, r"Jagex Launcher\Games\Old School RuneScape\Client\osclient.exe");
        }
        "runelite" => {
            add(&local, r"RuneLite\RuneLite.exe");
            add(&pf, r"RuneLite\RuneLite.exe");
            add(&pf86, r"RuneLite\RuneLite.exe");
        }
        "hdos" => {
            add(&local, r"HDOS\HDOS.exe");
            add(&local, r"Programs\HDOS\HDOS.exe");
            add(&local, r"hdos\hdos.exe");
            add(&pf, r"HDOS\HDOS.exe");
            add(&home, r".hdos\HDOS.exe");
        }
        _ => {}
    }
    out
}

pub fn resolve(key: &str, overrides: &HashMap<String, String>) -> Option<PathBuf> {
    if let Some(p) = overrides.get(key) {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
    }
    candidates(key).into_iter().find(|p| p.is_file())
}

pub fn list(overrides: &HashMap<String, String>) -> Vec<ClientInfo> {
    CLIENTS
        .iter()
        .map(|(key, name, game)| {
            let path = resolve(key, overrides);
            ClientInfo {
                key: key.to_string(),
                name: name.to_string(),
                game: game.to_string(),
                installed: path.is_some(),
                path: path.map(|p| p.display().to_string()),
                custom: overrides.contains_key(*key),
            }
        })
        .collect()
}

/// Starts the client. The game reads the session from these environment variables,
/// the same way it does when started by the official launcher.
pub fn launch(exe: &Path, session_id: &str, character_id: &str, display_name: Option<&str>) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    cmd.env("JX_SESSION_ID", session_id)
        .env("JX_CHARACTER_ID", character_id)
        .env_remove("JX_ACCESS_TOKEN")
        .env_remove("JX_REFRESH_TOKEN");
    match display_name {
        Some(n) => cmd.env("JX_DISPLAY_NAME", n),
        None => cmd.env_remove("JX_DISPLAY_NAME"),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Detach so the game keeps running if the launcher is closed.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("Could not start {}: {e}", exe.display()))
}
