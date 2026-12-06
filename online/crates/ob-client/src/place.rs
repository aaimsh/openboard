//! Where the app and `ob` keep their files on this computer, and the server address as typed.
use std::ffi::OsString;
use std::path::PathBuf;

/// The systems that keep a person's files in different places.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Mac,
    Windows,
    Other,
}

impl System {
    pub fn this() -> Self {
        if cfg!(target_os = "macos") {
            System::Mac
        } else if cfg!(target_os = "windows") {
            System::Windows
        } else {
            System::Other
        }
    }
}

/// The folder for the app's own files and `ob`'s sign-in, from this process's environment.
pub fn app_dir() -> Option<PathBuf> {
    app_dir_for(System::this(), |name| std::env::var_os(name))
}

/// The folder for `system`, reading the environment through `var`: `OB_APP_DIR` if set, else
/// `~/Library/Application Support/OpenBoard Online` on macOS, `%APPDATA%\OpenBoard Online` on
/// Windows, and `$XDG_CONFIG_HOME/openboard-online` (or `~/.config/openboard-online`) elsewhere.
pub fn app_dir_for(system: System, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let var = |name: &str| var(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    if let Some(dir) = var("OB_APP_DIR") {
        return Some(dir);
    }
    let home = var("HOME");
    match system {
        System::Mac => home.map(|h| h.join("Library/Application Support/OpenBoard Online")),
        System::Windows => var("APPDATA").map(|d| d.join("OpenBoard Online")),
        System::Other => var("XDG_CONFIG_HOME")
            .filter(|d| d.is_absolute())
            .or_else(|| home.map(|h| h.join(".config")))
            .map(|d| d.join("openboard-online")),
    }
}

/// The server address as typed, with `https://` when no scheme was given.
pub fn normalized_server(typed: &str) -> String {
    let s = typed.trim().trim_end_matches('/');
    if s.contains("://") { s.to_string() } else { format!("https://{s}") }
}
