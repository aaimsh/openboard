# Releases

What an OpenBoard Online release holds, made by `.github/workflows/online-release.yml`:

| What | Built on |
|---|---|
| The server image `ghcr.io/<owner>/openboard-online-server:<version>` (and `latest`), amd64 and arm64, from `deploy/Dockerfile` | Ubuntu 24.04, each kind of machine |
| `ob-<version>-macos.tar.gz`: `ob` for macOS 12 or newer, Apple silicon and Intel in one file, signed ad hoc | macOS |
| `ob-<version>-windows.zip`: `ob.exe` for Windows 10 or 11, x64, not signed | Windows |
| `ob-<version>-linux-x86_64.tar.gz`, `ob-<version>-linux-aarch64.tar.gz` (glibc 2.35 or newer) | Ubuntu 22.04 |

Each file is checked before it is kept: `ob --version` names the version, `ob help` is the
guide, the Mac `ob` has both architectures and needs macOS 12, and the image runs without
privileges.

## A release

Change the version in `online/Cargo.toml`, push, then push a tag `online-v<version>`. The workflow
runs the Online checks, builds and checks everything, pushes the server image (`<version>` and
`latest`) and makes a GitHub release with the files and their SHA-256 checksums. The first time,
the image's package on GitHub is private: make it public under the package's settings so anyone can
pull it. Run by hand (Actions > Online release > Run workflow), or on a push that changes the
release files, the workflow builds and checks everything and keeps the files as the run's
artifacts, with no release and no image pushed.

The desktop app (macOS DMG, Windows installer) was dropped on 2026-12-08 for the web app; its
packaging is in the history before that date.
