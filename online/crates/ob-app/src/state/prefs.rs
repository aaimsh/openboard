//! What the app remembers between runs: the server, the last email, and the session token. The
//! token sits in a file only this user can read (`0600` on macOS and Linux; the user's own
//! profile folder on Windows). The system keychain is a later step.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub token: Option<String>,
    #[serde(default)]
    pub workspace: Option<Uuid>,
}

/// The folder for the app's own files: `OB_APP_DIR` if set, else the platform's place.
pub fn dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("OB_APP_DIR") {
        return Some(d.into());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library/Application Support/OpenBoard Online"))
    } else if cfg!(target_os = "windows") {
        std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("OpenBoard Online"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.map(|h| h.join(".config")))
            .map(|d| d.join("openboard-online"))
    }
}

impl Prefs {
    pub fn load_from(dir: &Path) -> Prefs {
        std::fs::read(dir.join("session.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save_to(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join("session.json");
        let tmp = dir.join("session.json.tmp");
        let bytes = serde_json::to_vec_pretty(self).expect("prefs serialize");
        write_private(&tmp, &bytes)?;
        std::fs::rename(tmp, path)
    }

    pub fn load() -> Prefs {
        dir().map(|d| Prefs::load_from(&d)).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Some(d) = dir() {
            let _ = self.save_to(&d);
        }
    }
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_round_trip_and_the_token_file_is_private() {
        let dir = std::env::temp_dir().join(format!("ob-prefs-{}", Uuid::new_v4()));
        assert_eq!(Prefs::load_from(&dir), Prefs::default(), "nothing saved yet");
        let p = Prefs {
            server: "https://board.acme.test".into(),
            email: "maya@acme.test".into(),
            token: Some("secret".into()),
            workspace: Some(Uuid::from_u128(1)),
        };
        p.save_to(&dir).unwrap();
        assert_eq!(Prefs::load_from(&dir), p);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("session.json")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
