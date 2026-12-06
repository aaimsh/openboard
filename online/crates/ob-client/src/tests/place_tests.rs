//! Where the app and `ob` keep their files, and the server address as typed.
use std::ffi::OsString;
use std::path::PathBuf;

use crate::place::{System, app_dir_for, normalized_server};

fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<OsString> {
    move |name| pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| OsString::from(value))
}

#[test]
fn the_app_and_ob_keep_their_files_in_each_systems_place_for_the_person() {
    assert_eq!(
        app_dir_for(System::Mac, env(&[("HOME", "/Users/lina")])),
        Some(PathBuf::from("/Users/lina/Library/Application Support/OpenBoard Online"))
    );
    let appdata = r"C:\Users\lina\AppData\Roaming";
    assert_eq!(
        app_dir_for(System::Windows, env(&[("APPDATA", r"C:\Users\lina\AppData\Roaming"), ("HOME", "/h")])),
        Some(PathBuf::from(appdata).join("OpenBoard Online"))
    );
    assert_eq!(
        app_dir_for(System::Other, env(&[("HOME", "/home/lina")])),
        Some(PathBuf::from("/home/lina/.config/openboard-online"))
    );
    assert_eq!(
        app_dir_for(System::Other, env(&[("HOME", "/home/lina"), ("XDG_CONFIG_HOME", "/cfg")])),
        Some(PathBuf::from("/cfg/openboard-online"))
    );
    // A relative XDG_CONFIG_HOME is ignored, as the XDG spec asks.
    assert_eq!(
        app_dir_for(System::Other, env(&[("HOME", "/home/lina"), ("XDG_CONFIG_HOME", "cfg")])),
        Some(PathBuf::from("/home/lina/.config/openboard-online"))
    );

    // OB_APP_DIR wins everywhere (tests, try.sh's other windows); set but empty, it isn't set.
    for system in [System::Mac, System::Windows, System::Other] {
        assert_eq!(
            app_dir_for(system, env(&[("OB_APP_DIR", "/tmp/ob"), ("HOME", "/h"), ("APPDATA", "/a")])),
            Some(PathBuf::from("/tmp/ob")),
            "{system:?}"
        );
    }
    assert_eq!(
        app_dir_for(System::Mac, env(&[("OB_APP_DIR", ""), ("HOME", "/Users/lina")])),
        Some(PathBuf::from("/Users/lina/Library/Application Support/OpenBoard Online"))
    );

    // Nowhere to keep them.
    assert_eq!(app_dir_for(System::Windows, env(&[("HOME", "/h")])), None);
    assert_eq!(app_dir_for(System::Mac, env(&[("HOME", "")])), None);
}

#[test]
fn a_server_typed_without_a_scheme_is_https_and_loses_its_trailing_slash() {
    assert_eq!(normalized_server(" board.acme.test/ "), "https://board.acme.test");
    assert_eq!(normalized_server("http://127.0.0.1:8787"), "http://127.0.0.1:8787");
    assert_eq!(normalized_server("https://board.acme.test///"), "https://board.acme.test");
}
