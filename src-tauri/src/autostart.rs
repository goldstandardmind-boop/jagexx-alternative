//! "Start with Windows": a value under HKCU\...\CurrentVersion\Run.
//! Per-user, no admin needed. Shows up in Task Manager > Startup apps.

pub const ARG: &str = "--autostart";

#[cfg(windows)]
const VALUE_NAME: &str = "ShahidRazaOfficial";

#[cfg(windows)]
pub fn set(on: bool) -> Result<(), String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("Couldn't open the Windows startup list: {e}"))?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value(VALUE_NAME, &format!("\"{}\" {ARG}", exe.display()))
            .map_err(|e| format!("Couldn't add to Windows startup: {e}"))
    } else {
        match key.delete_value(VALUE_NAME) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Couldn't remove from Windows startup: {e}")),
        }
    }
}

#[cfg(not(windows))]
pub fn set(_on: bool) -> Result<(), String> {
    Ok(())
}

/// True when Windows started us at login (we then start minimized).
pub fn launched_at_login() -> bool {
    std::env::args().any(|a| a == ARG)
}
