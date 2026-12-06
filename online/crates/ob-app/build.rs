//! On Windows, puts the app icon and the version into `openboard-online.exe`. GPUI shows icon
//! resource 1 on the window and the taskbar; Explorer, the Start menu and the installer show it
//! too. The icon is drawn by `packaging/make-icons.py`.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon = manifest_dir.join("../../packaging/icons/app.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    assert!(icon.is_file(), "the app icon is missing: {}", icon.display());
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    // "1.2.3" or "1.2.3-beta.1": the numbers for the version resource.
    let numbers: Vec<u16> = version.split(['-', '+']).next().unwrap().split('.').map(|n| n.parse().unwrap()).collect();
    let [major, minor, patch] = numbers[..] else { panic!("version {version} is not MAJOR.MINOR.PATCH") };
    // Resource scripts read backslashes in strings as escapes.
    let icon = icon.display().to_string().replace('\\', "\\\\");
    let script = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "OpenBoard Online"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "openboard-online"
      VALUE "OriginalFilename", "openboard-online.exe"
      VALUE "ProductName", "OpenBoard Online"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let rc = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("openboard-online.rc");
    std::fs::write(&rc, script).unwrap();
    embed_resource::compile_for(&rc, ["openboard-online"], embed_resource::NONE).manifest_required().unwrap();
}
