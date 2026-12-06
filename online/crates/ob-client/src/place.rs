//! Where the app and `ob` keep their files on this computer, and the server address as typed.
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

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

/// Where this app's `ob` is, from the app's own path (`std::env::current_exe`): in a macOS app
/// (`….app/Contents/MacOS/<app>`) it is `Contents/Helpers/ob`; elsewhere it is beside the app.
pub fn ob_beside(app: &Path, system: System) -> PathBuf {
    let dir = app.parent().unwrap_or(Path::new(""));
    let name = if system == System::Windows { "ob.exe" } else { "ob" };
    let contents = dir.parent().filter(|c| c.file_name() == Some(OsStr::new("Contents")));
    if system == System::Mac
        && dir.file_name() == Some(OsStr::new("MacOS"))
        && let Some(contents) = contents
    {
        return contents.join("Helpers").join(name);
    }
    dir.join(name)
}

/// How a person types the `ob` at `ob` in a terminal: `ob` when the first one the shell finds on
/// their PATH (`path_var`) is this one, else its whole path, quoted when the shell needs it to be
/// (single quotes for sh and zsh; double quotes on Windows, which cmd and PowerShell both read).
pub fn ob_word(ob: &Path, path_var: Option<&OsStr>, system: System) -> String {
    let first = ob.file_name().and_then(|name| {
        path_var.and_then(|p| std::env::split_paths(p).map(|dir| dir.join(name)).find(|found| found.is_file()))
    });
    if first.is_some_and(|found| same_file(&found, ob)) {
        return "ob".into();
    }
    let path = ob.display().to_string();
    let plain =
        |c: char| c.is_ascii_alphanumeric() || "/._-+,:@%=".contains(c) || (system == System::Windows && c == '\\');
    if path.chars().all(plain) {
        path
    } else if system == System::Windows {
        format!("\"{path}\"")
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// Whether two paths name one file (through links), or are the same when they can't be read.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
