//! Where `ob` finds its server and token: `OB_SERVER` and `OB_TOKEN`, or what `ob login` kept in
//! `ob.json`, next to the app's own files and readable only by the person.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use ob_client::place::{System, app_dir_for, normalized_server};
use serde::{Deserialize, Serialize};

/// What `ob login` keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub server: String,
    pub token: String,
}

/// Where the token in use came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Env,
    File(PathBuf),
}

/// The server and token to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignIn {
    pub server: String,
    pub token: String,
    pub from: Source,
}

pub const NOT_SIGNED_IN: &str = "Not signed in. Make an API token in OpenBoard Online (Account > API Tokens), then \
     run `ob login <SERVER>` and paste it, or set OB_SERVER and OB_TOKEN.";

/// `ob.json`'s place, reading the environment through `var`: with the app's own files.
pub fn file_from(var: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    app_dir_for(System::this(), var).map(|dir| dir.join("ob.json"))
}

/// `ob.json`'s place on this computer.
pub fn file() -> Option<PathBuf> {
    file_from(&|name| std::env::var_os(name))
}

/// The sign-in to use, reading the environment through `var`: `OB_SERVER` and `OB_TOKEN` where
/// set, the rest from what `ob login` kept.
pub fn sign_in_from(var: &dyn Fn(&str) -> Option<OsString>) -> Result<SignIn, String> {
    let env = |name: &str| {
        var(name).and_then(|v| v.into_string().ok()).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
    };
    let (server, token) = (env("OB_SERVER").map(|s| normalized_server(&s)), env("OB_TOKEN"));
    if let (Some(server), Some(token)) = (&server, &token) {
        return Ok(SignIn { server: server.clone(), token: token.clone(), from: Source::Env });
    }
    let kept = match file_from(var) {
        Some(path) => load(&path)?.map(|saved| (saved, path)),
        None => None,
    };
    let server = server.or_else(|| kept.as_ref().map(|(k, _)| k.server.clone()));
    let (token, from) = match (token, kept) {
        (Some(token), _) => (Some(token), Source::Env),
        (None, Some((saved, path))) => (Some(saved.token), Source::File(path)),
        (None, None) => (None, Source::Env),
    };
    match (server, token) {
        (Some(server), Some(token)) => Ok(SignIn { server, token, from }),
        _ => Err(NOT_SIGNED_IN.to_string()),
    }
}

/// The sign-in to use in this process.
pub fn sign_in() -> Result<SignIn, String> {
    sign_in_from(&|name| std::env::var_os(name))
}

/// What `ob login` kept at `path`, if anything.
pub fn load(path: &Path) -> Result<Option<Saved>, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map(Some).map_err(|e| {
            format!("The sign-in kept in {} can't be read ({e}). Run `ob login <SERVER>` again.", path.display())
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("The sign-in kept in {} can't be read ({e}).", path.display())),
    }
}

/// Keeps a sign-in at `path`, readable only by this person: written beside it, then moved in
/// place, so it is whole or not there.
pub fn save(path: &Path, saved: &Saved) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let written = options.open(&tmp).and_then(|mut file| {
        use std::io::Write;
        file.write_all(&serde_json::to_vec_pretty(saved).map_err(std::io::Error::other)?)?;
        file.sync_all()
    });
    match written.and_then(|()| std::fs::rename(&tmp, path)) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Forgets the sign-in at `path`. False when there was none.
pub fn forget(path: &Path) -> std::io::Result<bool> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ob-config-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn env(pairs: Vec<(&'static str, String)>) -> impl Fn(&str) -> Option<OsString> {
        move |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| OsString::from(value))
    }

    #[test]
    fn ob_json_is_readable_only_by_the_person_and_logout_removes_it() {
        let dir = scratch().join("OpenBoard Online");
        let file = dir.join("ob.json");
        assert_eq!(load(&file).unwrap(), None);
        let saved = Saved { server: "https://board.example.com".into(), token: "obo_secret".into() };
        save(&file, &saved).unwrap();
        assert_eq!(load(&file).unwrap(), Some(saved.clone()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&file), 0o600);
            // Even over a file others could read.
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
            save(&file, &saved).unwrap();
            assert_eq!(mode(&file), 0o600);
        }
        assert!(!std::fs::read_dir(&dir).unwrap().any(|e| e.unwrap().file_name() != "ob.json"), "no leftovers");

        assert!(forget(&file).unwrap());
        assert_eq!(load(&file).unwrap(), None);
        assert!(!forget(&file).unwrap());

        // A damaged file says so, and how to fix it.
        std::fs::write(&file, "{").unwrap();
        assert!(load(&file).unwrap_err().contains("ob login"));
    }

    #[test]
    fn ob_server_and_ob_token_win_over_what_ob_login_kept() {
        let dir = scratch();
        let file = dir.join("ob.json");
        let base = vec![("OB_APP_DIR", dir.display().to_string())];
        assert_eq!(file_from(&env(base.clone())), Some(file.clone()));

        // Nothing yet: says how to sign in.
        assert_eq!(sign_in_from(&env(base.clone())).unwrap_err(), NOT_SIGNED_IN);

        save(&file, &Saved { server: "https://kept.example.com".into(), token: "obo_kept".into() }).unwrap();
        let kept = sign_in_from(&env(base.clone())).unwrap();
        assert_eq!(
            kept,
            SignIn {
                server: "https://kept.example.com".into(),
                token: "obo_kept".into(),
                from: Source::File(file.clone())
            }
        );

        let mut both = base.clone();
        both.push(("OB_SERVER", "board.example.com/".into()));
        both.push(("OB_TOKEN", " obo_env ".into()));
        assert_eq!(
            sign_in_from(&env(both)).unwrap(),
            SignIn { server: "https://board.example.com".into(), token: "obo_env".into(), from: Source::Env }
        );
        // Each one on its own: the other comes from the file.
        let mut token_only = base.clone();
        token_only.push(("OB_TOKEN", "obo_env".into()));
        assert_eq!(
            sign_in_from(&env(token_only)).unwrap(),
            SignIn { server: "https://kept.example.com".into(), token: "obo_env".into(), from: Source::Env }
        );
        let mut server_only = base.clone();
        server_only.push(("OB_SERVER", "http://127.0.0.1:8787".into()));
        assert_eq!(
            sign_in_from(&env(server_only)).unwrap(),
            SignIn {
                server: "http://127.0.0.1:8787".into(),
                token: "obo_kept".into(),
                from: Source::File(file.clone())
            }
        );
        // Set but empty is not set.
        let mut empty = base.clone();
        empty.push(("OB_TOKEN", "".into()));
        assert_eq!(sign_in_from(&env(empty)).unwrap().token, "obo_kept");

        // Without the file, the environment alone needs both.
        forget(&file).unwrap();
        let mut token_only = base;
        token_only.push(("OB_TOKEN", "obo_env".into()));
        assert_eq!(sign_in_from(&env(token_only)).unwrap_err(), NOT_SIGNED_IN);
    }
}
