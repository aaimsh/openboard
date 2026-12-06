#!/usr/bin/env bash
# Builds "OpenBoard Online.app" for Apple silicon and Intel in one (macOS 12 or newer), with `ob`
# in Contents/Helpers, signs it ad hoc, and puts it in a DMG. Also `ob` alone, for both kinds of
# Mac. Run it on a Mac, from anywhere:
#
#   online/packaging/macos/package.sh
#
# It writes online/target/package/:
#   OpenBoard Online.app
#   OpenBoard-Online-<version>-macOS.dmg
#   ob-<version>-macos.tar.gz
#
# Needs rustup (it adds the two targets) and Xcode or the Command Line Tools. SIGN_IDENTITY names
# a certificate to sign with instead of ad hoc.
set -euo pipefail
cd "$(dirname "$0")/../.."
ONLINE=$PWD

VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
[ -n "$VERSION" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
TOOLCHAIN=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)
BUILT=${CARGO_TARGET_DIR:-$ONLINE/target}
OUT=$ONLINE/target/package
APP="$OUT/OpenBoard Online.app"
DMG="$OUT/OpenBoard-Online-$VERSION-macOS.dmg"
OB_TAR="$OUT/ob-$VERSION-macos.tar.gz"

# Homebrew's rustup is keg-only; rustup.rs installs into ~/.cargo/bin.
for d in /opt/homebrew/opt/rustup/bin /usr/local/opt/rustup/bin "$HOME/.cargo/bin"; do
  if [ -d "$d" ]; then PATH="$d:$PATH"; fi
done
command -v rustup >/dev/null || { echo "Rust is needed: install rustup (https://rustup.rs, or brew install rustup)." >&2; exit 1; }

echo "== Building $VERSION for ${TARGETS[*]}"
rustup toolchain install "$TOOLCHAIN" --profile minimal >/dev/null
rustup target add --toolchain "$TOOLCHAIN" "${TARGETS[@]}" >/dev/null
export MACOSX_DEPLOYMENT_TARGET=12.0
# Symbols are only for debugging; nothing looks them up at run time.
export CARGO_PROFILE_RELEASE_STRIP=symbols
target_args=()
for t in "${TARGETS[@]}"; do target_args+=(--target "$t"); done
cargo build --locked --release "${target_args[@]}" -p ob-app --bin openboard-online -p ob-cli --bin ob

rm -rf "$OUT"
mkdir -p "$OUT"
universal() { # NAME DEST: one binary with both architectures
  lipo -create -output "$2" "$BUILT/${TARGETS[0]}/release/$1" "$BUILT/${TARGETS[1]}/release/$1"
  lipo "$2" -verify_arch arm64 x86_64
}

echo "== $APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Helpers" "$APP/Contents/Resources"
universal openboard-online "$APP/Contents/MacOS/openboard-online"
# The command agents use (`ob help`). Helpers/, as Apple places a bundle's tools; the app's token
# dialog shows this path.
universal ob "$APP/Contents/Helpers/ob"
cp packaging/icons/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
sed "s/__VERSION__/$VERSION/g" packaging/macos/Info.plist.in > "$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist" >/dev/null
printf 'APPL????' > "$APP/Contents/PkgInfo"
xattr -cr "$APP"
# Ad hoc unless SIGN_IDENTITY names a certificate. The tool inside first, then the app, which
# seals everything in it.
SIGN=${SIGN_IDENTITY:--}
codesign --force --sign "$SIGN" --identifier online.openboard.ob "$APP/Contents/Helpers/ob"
codesign --force --sign "$SIGN" "$APP"
codesign --verify --strict --deep "$APP"

echo "== $DMG"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
cp -R "$APP" "$stage/"
ln -s /Applications "$stage/Applications"
# hdiutil now and then answers "Resource busy" on a busy Mac: try again.
for attempt in 1 2 3; do
  if hdiutil create -quiet -volname "OpenBoard Online" -srcfolder "$stage" -ov -format UDZO "$DMG"; then break; fi
  if [ "$attempt" = 3 ]; then exit 1; fi
  sleep 5
done

echo "== $OB_TAR"
cp "$APP/Contents/Helpers/ob" "$stage/ob"
# COPYFILE_DISABLE: no ._ files for extended attributes in the archive.
COPYFILE_DISABLE=1 tar -czf "$OB_TAR" -C "$stage" ob

echo "Done:"
du -h "$DMG" "$OB_TAR"
