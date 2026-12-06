#!/usr/bin/env bash
# Checks what package.sh made, as someone installing it would find it: the DMG opens and holds the
# app and a link to Applications; the app is signed, runs on Apple silicon and Intel from macOS 12,
# has its icon and version, and opens a window that stays open; the `ob` inside and the `ob` alone
# run. Run on a Mac after package.sh:
#
#   online/packaging/macos/check.sh
set -euo pipefail
cd "$(dirname "$0")/../.."
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
OUT=$PWD/target/package
DMG="$OUT/OpenBoard-Online-$VERSION-macOS.dmg"
OB_TAR="$OUT/ob-$VERSION-macos.tar.gz"
WORK=$(mktemp -d)
MNT="$WORK/mnt"
APP="$WORK/OpenBoard Online.app"
pid=""

fail() { echo "FAILED: $*" >&2; exit 1; }
say() { echo "== $*"; }
cleanup() {
  if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
  hdiutil detach -quiet "$MNT" 2>/dev/null || true
  rm -rf "$WORK"
}
trap cleanup EXIT

say "The DMG holds the app and a link to Applications"
[ -f "$DMG" ] || fail "no $DMG (run package.sh first)"
mkdir -p "$MNT"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$MNT" "$DMG" || fail "the DMG doesn't open"
[ -d "$MNT/OpenBoard Online.app" ] || fail "no app in the DMG"
[ "$(readlink "$MNT/Applications")" = /Applications ] || fail "no link to Applications"
ditto "$MNT/OpenBoard Online.app" "$APP"
hdiutil detach -quiet "$MNT"

say "Signed, and sealed with everything in it"
codesign --verify --strict --deep --verbose=1 "$APP" || fail "the signature doesn't hold"
codesign --verify --strict "$APP/Contents/Helpers/ob" || fail "ob isn't signed"

say "Apple silicon and Intel, macOS 12 or newer"
for bin in "$APP/Contents/MacOS/openboard-online" "$APP/Contents/Helpers/ob"; do
  lipo "$bin" -verify_arch arm64 x86_64 || fail "$bin lacks an architecture: $(lipo -archs "$bin")"
  for arch in arm64 x86_64; do
    minos=$(otool -arch "$arch" -l "$bin" | awk '/LC_BUILD_VERSION/{b=1} b && $1=="minos"{print $2; exit}')
    [ "$minos" = 12.0 ] || fail "$bin ($arch) needs macOS ${minos:-?}, not 12.0"
  done
done

say "Name, version and icon"
plist="$APP/Contents/Info.plist"
[ "$(plutil -extract CFBundleShortVersionString raw "$plist")" = "$VERSION" ] || fail "version isn't $VERSION"
[ "$(plutil -extract CFBundleExecutable raw "$plist")" = openboard-online ] || fail "wrong executable"
[ "$(plutil -extract LSMinimumSystemVersion raw "$plist")" = 12.0 ] || fail "wrong minimum macOS"
[ "$(plutil -extract CFBundleIconFile raw "$plist")" = AppIcon ] || fail "no icon named"
[ "$(head -c 4 "$APP/Contents/Resources/AppIcon.icns")" = icns ] || fail "AppIcon.icns isn't an icon"

say "The ob inside runs"
[ "$("$APP/Contents/Helpers/ob" --version)" = "ob $VERSION" ] || fail "ob --version"
guide=$("$APP/Contents/Helpers/ob" help) || fail "ob help"
grep -q "OpenBoard Online" <<<"$guide" || fail "ob help prints no guide"
if arch -x86_64 /usr/bin/true 2>/dev/null; then
  [ "$(arch -x86_64 "$APP/Contents/Helpers/ob" --version)" = "ob $VERSION" ] || fail "ob (Intel) --version"
else
  echo "(no Rosetta here: the Intel half isn't run)"
fi

say "ob alone"
mkdir -p "$WORK/ob"
tar -xzf "$OB_TAR" -C "$WORK/ob"
lipo "$WORK/ob/ob" -verify_arch arm64 x86_64 || fail "ob alone lacks an architecture"
[ "$("$WORK/ob/ob" --version)" = "ob $VERSION" ] || fail "ob alone --version"

say "The app opens from its bundle and stays open"
# As Finder opens it: through Launch Services, which reads Info.plist.
open -n --stdout "$WORK/app.log" --stderr "$WORK/app.log" "$APP" || fail "open refused the app"
for _ in $(seq 1 30); do
  pid=$(pgrep -f "$APP/Contents/MacOS/openboard-online" | head -1 || true)
  [ -n "$pid" ] && break
  sleep 1
done
[ -n "$pid" ] || fail "the app didn't start"
sleep 12
kill -0 "$pid" 2>/dev/null || { cat "$WORK/app.log" >&2; fail "the app stopped"; }
if [ -n "${SHOTS:-}" ]; then
  mkdir -p "$SHOTS"
  screencapture -x "$SHOTS/macos-app.png" || echo "(no screenshot)"
fi
if grep -i panic "$WORK/app.log"; then fail "the app panicked"; fi
kill "$pid"
pid=""

echo "All good: $DMG"
