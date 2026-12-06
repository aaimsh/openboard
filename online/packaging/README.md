# Packages

How OpenBoard Online's app and `ob` are packaged. The release workflow
(`.github/workflows/online-release.yml`) runs these scripts on GitHub's Mac and Windows machines;
you can run them yourself on a Mac or a PC.

| What | Made by | Checked by |
|---|---|---|
| `OpenBoard Online.app` in `OpenBoard-Online-<version>-macOS.dmg`: Apple silicon and Intel in one, macOS 12 or newer, `ob` in `Contents/Helpers`, signed ad hoc | `macos/package.sh` | `macos/check.sh` |
| `ob-<version>-macos.tar.gz`: `ob` alone for both kinds of Mac | `macos/package.sh` | `macos/check.sh` |
| `OpenBoard-Online-<version>-Windows-Setup.exe`: installs for one person, no administrator; Start menu entry, `ob` on their PATH, uninstall from Settings > Apps; not signed | `windows/package.ps1` with `windows/openboard-online.iss` (Inno Setup 6) | `windows/check.ps1` |
| `OpenBoard-Online-<version>-Windows.zip` and `ob-<version>-windows.zip` | `windows/package.ps1` | `windows/check.ps1` |
| `ob-<version>-linux-x86_64.tar.gz`, `ob-<version>-linux-aarch64.tar.gz` (glibc 2.35 or newer) | the release workflow | the release workflow |
| The server image `ghcr.io/<owner>/openboard-online-server:<version>` (amd64 and arm64) | the release workflow, from `deploy/Dockerfile` | the release workflow; `scripts/compose-check.sh` |

Everything lands in `online/target/package/`. The version is the one in `online/Cargo.toml`.

## On a Mac

Needs rustup (Homebrew's is fine) and Xcode or the Command Line Tools.

```sh
online/packaging/macos/package.sh   # builds both architectures, the app, the DMG and ob alone
online/packaging/macos/check.sh     # opens the DMG, checks the app and starts it
```

`SIGN_IDENTITY="Developer ID Application: …"` signs with a certificate instead of ad hoc. Without
one (no Apple Developer ID here), macOS won't open the app the first time it comes from a download:
choose Open Anyway in System Settings > Privacy & Security, or run
`xattr -dr com.apple.quarantine "/Applications/OpenBoard Online.app"`.

## On Windows

Needs rustup, the Visual Studio C++ build tools and Inno Setup 6 (`winget install
JRSoftware.InnoSetup`).

```powershell
powershell -ExecutionPolicy Bypass -File online\packaging\windows\package.ps1
powershell -ExecutionPolicy Bypass -File online\packaging\windows\check.ps1
```

`check.ps1` installs the app for you, opens it, and uninstalls it again. The installer isn't
signed, so SmartScreen may stop it the first time: More info > Run anyway.

## The icon

`make-icons.py` draws `icons/` from the prototype's mark, a white bold "O" (IBM Plex Sans Arabic
Bold, the app's own font) on a square with a 135° gradient from #6E5BF0 to #C45BD8. The macOS icon
puts the square on Apple's grid (824 px in 1024) with Apple's continuous corners and no shadow or
outline: macOS 26 shows such an icon as it is, and puts others in a gray box (the Mac app found
this). The Windows icon is the prototype's square filling each size; `crates/ob-app/build.rs` puts
it into `openboard-online.exe` with the version. Run it again after changing the mark:

```sh
python3 -m pip install pillow
python3 online/packaging/make-icons.py
```

## A release

Change the version in `online/Cargo.toml`, push, then push a tag `online-v<version>`. The workflow
runs the Online checks, builds and checks every package, pushes the server image (`<version>` and
`latest`) and makes a GitHub release with the files and their SHA-256 checksums. The first time,
the image's package on GitHub is private: make it public under the package's settings so anyone can
pull it. Run by hand (Actions > Online release > Run workflow), or on a push that changes the
packaging, the workflow builds and checks everything and keeps the files as the run's artifacts,
with no release and no image pushed.
