#!/usr/bin/env bash
# Try OpenBoard Online on this computer: starts a Postgres 16 and the server of its own, fills
# them with the requirements prototype's demo workspace (Acme Studio: seven people, five projects)
# and opens the web app in your browser.
#
#   online/scripts/try.sh              build, start and fill; prints who can sign in, opens the browser
#   online/scripts/try.sh open         open the web app in your browser again
#   online/scripts/try.sh people       list who can sign in
#   online/scripts/try.sh stop         stop the server and the database
#   online/scripts/try.sh reset        stop, then delete the demo data (the next start makes it anew)
#
# Needs Postgres 16 (on a Mac: brew install postgresql@16), Rust (rustup) and Node.js 22.12 or
# newer (brew install node). The first start builds the server, which takes a few minutes, and
# the web app. Nothing is installed: data and logs stay in ~/.openboard-online-try, the web app's
# packages in online/web/node_modules. Everything listens on 127.0.0.1 only.
#
# Settings: OB_TRY_DIR (data folder), OB_TRY_PORT (server, 8787), OB_TRY_PG_PORT (database, 55433),
# PGBIN (Postgres programs), OB_TRY_SKIP_BUILD=1, OB_TRY_EMPTY=1 (no demo data: the server prints
# a setup token to set it up with), OB_TRY_NO_BROWSER=1.
set -euo pipefail

ONLINE="$(cd "$(dirname "$0")/.." && pwd)"
REPO="$(cd "$ONLINE/.." && pwd)"
DIR="${OB_TRY_DIR:-$HOME/.openboard-online-try}"
PORT="${OB_TRY_PORT:-8787}"
PG_PORT="${OB_TRY_PG_PORT:-55433}"
PGDATA="$DIR/postgres"
WEB="$ONLINE/web"
SERVER="http://127.0.0.1:$PORT"
DATABASE_URL="postgres://openboard@127.0.0.1:$PG_PORT/openboard"

say() { printf '%s\n' "$*"; }
die() { printf 'try.sh: %s\n' "$*" >&2; exit 1; }

# Is process $1 (from a pid file) still the program $2? Pids get reused after a restart.
# (grep without -q: under pipefail, -q can end the pipe before ps is done and fail it.)
alive() { [ -n "$1" ] && ps -p "$1" -o args= 2>/dev/null | grep "$2" >/dev/null; }

use_rust() {
  local d
  for d in /opt/homebrew/opt/rustup/bin "$HOME/.cargo/bin"; do
    [ -d "$d" ] && PATH="$d:$PATH"
  done
  command -v cargo >/dev/null 2>&1
}

# Where cargo puts the programs (the try profile's folder).
bin_dir() {
  local target=""
  if use_rust; then
    target="$(cd "$ONLINE" && cargo metadata --format-version 1 --no-deps 2>/dev/null |
      sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
  fi
  BIN="${target:-${CARGO_TARGET_DIR:-$ONLINE/target}}/try"
}

# The data folder, marked as this script's so `reset` deletes only it.
make_dir() {
  mkdir -p "$DIR"
  touch "$DIR/.openboard-try"
}

# --- Postgres ---

find_postgres() {
  local candidates=() v d
  [ -n "${PGBIN:-}" ] && candidates+=("$PGBIN")
  if command -v brew >/dev/null 2>&1; then
    for v in 16 17 18; do candidates+=("$(brew --prefix "postgresql@$v" 2>/dev/null)/bin"); done
  fi
  for v in 16 17 18; do
    candidates+=("/opt/homebrew/opt/postgresql@$v/bin" "/usr/local/opt/postgresql@$v/bin"
      "/Applications/Postgres.app/Contents/Versions/$v/bin" "/usr/lib/postgresql/$v/bin")
  done
  for d in "${candidates[@]}"; do
    if [ -x "$d/initdb" ] && [ -x "$d/pg_ctl" ]; then
      PG="$d"
      return 0
    fi
  done
  # An initdb on PATH will do if it is version 16 or newer.
  if command -v initdb >/dev/null 2>&1; then
    v="$(initdb --version | sed -E 's/[^0-9]*([0-9]+).*/\1/')"
    if [ "$v" -ge 16 ] 2>/dev/null; then
      PG="$(dirname "$(command -v initdb)")"
      return 0
    fi
  fi
  return 1
}

need_postgres() {
  find_postgres || die "Postgres 16 is needed. On a Mac: brew install postgresql@16
(no need to start it as a service; this script runs a database of its own)."
}

pg_running() { [ -n "${PG:-}" ] && "$PG/pg_ctl" -D "$PGDATA" status >/dev/null 2>&1; }

start_postgres() {
  need_postgres
  make_dir
  if [ ! -f "$PGDATA/PG_VERSION" ]; then
    [ "$(id -u)" != 0 ] || die "Postgres won't run as root; run this as your own user."
    local locale=C.UTF-8
    [ "$(uname)" = Darwin ] && locale=en_US.UTF-8
    say "Making the database in $PGDATA"
    if ! "$PG/initdb" -D "$PGDATA" -U openboard --auth=trust --encoding=UTF8 --locale="$locale" \
      >"$DIR/initdb.log" 2>&1; then
      cat "$DIR/initdb.log" >&2
      die "initdb failed (log above)."
    fi
    {
      echo "# scripts/try.sh: this computer only, no Unix socket."
      echo "port = $PG_PORT"
      echo "listen_addresses = '127.0.0.1'"
      echo "unix_socket_directories = ''"
    } >>"$PGDATA/postgresql.conf"
  fi
  if ! pg_running; then
    if ! "$PG/pg_ctl" -D "$PGDATA" -l "$DIR/postgres.log" -w start >/dev/null; then
      tail -n 20 "$DIR/postgres.log" >&2
      die "Postgres didn't start (log above). Is port $PG_PORT taken? Set OB_TRY_PG_PORT."
    fi
  fi
  if ! "$PG/psql" -h 127.0.0.1 -p "$PG_PORT" -U openboard -d postgres -tAc \
    "SELECT 1 FROM pg_database WHERE datname = 'openboard'" | grep 1 >/dev/null; then
    "$PG/createdb" -h 127.0.0.1 -p "$PG_PORT" -U openboard openboard
  fi
}

# --- Build ---

use_node() {
  local d
  for d in /opt/homebrew/bin /usr/local/bin; do
    [ -d "$d" ] && PATH="$PATH:$d"
  done
  command -v node >/dev/null 2>&1 && command -v npm >/dev/null 2>&1
}

need_node() {
  use_node || die "Node.js is needed for the web app. On a Mac: brew install node"
  node -e 'const [a, b] = process.versions.node.split(".").map(Number); process.exit(a > 22 || (a === 22 && b >= 12) ? 0 : 1)' ||
    die "The web app needs Node.js 22.12 or newer; this is $(node --version). On a Mac: brew upgrade node"
}

# The web app into online/web/dist, which the server sends. Its packages are installed again only
# when package-lock.json changed.
build_web() {
  say "Building the web app..."
  if [ ! -f "$WEB/node_modules/.package-lock.json" ] || [ "$WEB/package-lock.json" -nt "$WEB/node_modules/.package-lock.json" ]; then
    (cd "$WEB" && npm ci --no-audit --no-fund) || die "Installing the web app's packages failed (above)."
  fi
  (cd "$WEB" && npm run build) || die "The web app didn't build (above)."
}

build() {
  [ "${OB_TRY_SKIP_BUILD:-}" = 1 ] && return 0
  use_rust || die "Rust is needed: install rustup (https://rustup.rs, or brew install rustup)."
  need_node
  say "Building (the first time takes a few minutes)..."
  # online/rust-toolchain.toml names the Rust version; rustup fetches it the first time.
  if ! (cd "$ONLINE" && cargo --version >/dev/null 2>&1); then
    (cd "$ONLINE" && rustup toolchain install) ||
      die "Couldn't install the Rust version online/rust-toolchain.toml names."
  fi
  # `ob` too: agents use it with an API token.
  (cd "$ONLINE" && cargo build --locked --profile try -p ob-server -p ob-sdk -p ob-cli --features ob-sdk/demo \
    --bin ob-server --example demo --bin ob)
  build_web
}

# --- Server ---

server_pid() {
  local pid
  pid="$(cat "$DIR/server.pid" 2>/dev/null)" || return 1
  alive "$pid" ob-server && echo "$pid"
}

setup_token() {
  if [ ! -s "$DIR/setup-token" ]; then
    (umask 077 && od -An -N24 -tx1 /dev/urandom | tr -d ' \n' >"$DIR/setup-token")
  fi
  cat "$DIR/setup-token"
}

stop_server() {
  local pid
  if pid="$(server_pid)"; then
    kill "$pid" 2>/dev/null || true
    for _ in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || break; sleep 0.25; done
  fi
  rm -f "$DIR/server.pid"
}

start_server() {
  if server_pid >/dev/null; then
    # A server started before the last build runs the old code.
    [ "$BIN/ob-server" -nt "$DIR/server.pid" ] || return 0
    say "Restarting the server on the new build"
    stop_server
  fi
  # Something else on the port?
  local code=0
  curl -s -o /dev/null --max-time 2 "$SERVER/healthz" || code=$?
  [ "$code" = 7 ] || die "Port $PORT is taken by another program. Set OB_TRY_PORT to another port."
  say "Starting the server at $SERVER"
  DATABASE_URL="$DATABASE_URL" OB_BIND="127.0.0.1:$PORT" OB_SETUP_TOKEN="$(setup_token)" OB_WEB_DIR="$WEB/dist" \
    nohup "$BIN/ob-server" >>"$DIR/server.log" 2>&1 &
  local pid=$!
  echo "$pid" >"$DIR/server.pid"
  for _ in $(seq 1 60); do
    if curl -fs -o /dev/null --max-time 2 "$SERVER/readyz"; then
      return 0
    fi
    kill -0 "$pid" 2>/dev/null || break
    sleep 0.5
  done
  tail -n 20 "$DIR/server.log" >&2
  die "The server didn't start (log above, all of it in $DIR/server.log)."
}

set_up() { curl -fs --max-time 5 "$SERVER/api/v1/meta" | grep '"set_up":true' >/dev/null; }

fill() {
  if set_up; then
    return 0
  fi
  if [ "${OB_TRY_EMPTY:-}" = 1 ]; then
    say "The server is empty. Set it up with this setup token:"
    say "  $(setup_token)"
    return 0
  fi
  say "Filling the server with the demo workspace"
  # The program prints who can sign in; the start and `people` show it again later.
  if ! "$BIN/examples/demo" "$SERVER" "$(setup_token)" "$REPO/samples/sample-data.json" >"$DIR/people.txt"; then
    rm -f "$DIR/people.txt"
    die "Filling the demo workspace failed (above). Run $0 reset, then $0 again."
  fi
}

people() {
  if [ -s "$DIR/people.txt" ]; then
    cat "$DIR/people.txt"
  else
    say "No demo data here (OB_TRY_EMPTY): sign in with the account you made."
  fi
}

# The web app in the default browser (not with OB_TRY_NO_BROWSER=1, or without a screen).
open_browser() {
  [ "${OB_TRY_NO_BROWSER:-}" = 1 ] && return 0
  if [ "$(uname)" = Darwin ]; then
    open "$SERVER/"
  elif [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ] && command -v xdg-open >/dev/null 2>&1; then
    xdg-open "$SERVER/" >/dev/null 2>&1 &
  fi
}

stop_all() {
  stop_server
  if [ -f "$PGDATA/PG_VERSION" ] && find_postgres && pg_running; then
    "$PG/pg_ctl" -D "$PGDATA" -m fast -w stop >/dev/null
  fi
  say "Stopped."
}

case "${1:-start}" in
  start)
    make_dir
    build
    bin_dir
    [ -x "$BIN/ob-server" ] || die "Nothing is built in $BIN yet: run without OB_TRY_SKIP_BUILD."
    [ -f "$WEB/dist/index.html" ] || die "The web app isn't built yet: run without OB_TRY_SKIP_BUILD."
    start_postgres
    start_server
    fill
    say ""
    people
    say ""
    say "The web app is at $SERVER (another person at once: a private window or another browser)."
    say "When you're done: $0 stop"
    open_browser
    ;;
  open)
    curl -fs -o /dev/null --max-time 2 "$SERVER/readyz" || die "The server isn't running: $0"
    OB_TRY_NO_BROWSER='' open_browser
    ;;
  people) people ;;
  stop) stop_all ;;
  reset)
    stop_all
    if [ -d "$DIR" ]; then
      [ -f "$DIR/.openboard-try" ] || die "$DIR doesn't look like try.sh's folder; not deleting it."
      rm -rf "$DIR"
      say "Deleted $DIR. The next start makes the demo workspace again."
    fi
    ;;
  *) die "usage: $0 [start | open | people | stop | reset]" ;;
esac
