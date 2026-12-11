#!/usr/bin/env bash
# Docker Compose, end to end (CI job `compose`; run here too): the server image builds and runs as
# a user without privileges; a server that isn't set up prints a setup token; it sends the web
# app; setup through the API; work added, by a person and by `ob` (in the image) with an API
# token; a backup made, everything wiped, the backup restored and the work found again; HTTPS
# through Caddy, with a browser's sign-in, live connection and the check on other sites; the
# backup settings checked; the server stops cleanly on SIGTERM.
#
# It works on a copy of deploy/ under a project name, ports and folders of its own, so it never
# touches a real installation on the same machine. Needs docker (with compose), curl, jq, openssl.
#   scripts/compose-check.sh
# OB_CHECK_BUILD_ARGS adds arguments to `docker build` (a proxy, say).
set -euo pipefail

ONLINE="$(cd "$(dirname "$0")/.." && pwd)"
IMAGE=openboard-online-server:check
WORK="$(mktemp -d)"
export COMPOSE_PROJECT_NAME="obcheck$$"
PORT=18787
BASE="http://127.0.0.1:$PORT"
API="$BASE/api/v1"

say() { printf '\n== %s\n' "$*"; }
fail() {
  echo "FAILED: $*" >&2
  (cd "$WORK" && docker compose --profile https logs --no-color --tail 60 >&2) || true
  exit 1
}
cleanup() {
  (cd "$WORK" && docker compose --profile https down -v --remove-orphans >/dev/null 2>&1) || true
  # The backups were written by root in a container.
  docker run --rm -v "$WORK:/work" postgres:16 rm -rf /work/backups >/dev/null 2>&1 || true
  rm -rf "$WORK"
}
trap cleanup EXIT

# `call METHOD PATH [JSON]` as the person signed in ($SESSION), printing the answer.
call() {
  local method="$1" path="$2" body="${3:-}"
  local args=(-fsS -X "$method" -H "authorization: Bearer $SESSION")
  [ -n "$body" ] && args+=(-H 'content-type: application/json' --data "$body")
  curl "${args[@]}" "$API$path"
}

# Waits until the server answers /readyz.
ready() {
  for _ in $(seq 1 120); do
    curl -fsS "$BASE/readyz" >/dev/null 2>&1 && return 0
    sleep 1
  done
  fail "the server isn't ready"
}

say "The image builds"
# shellcheck disable=SC2086
docker build ${OB_CHECK_BUILD_ARGS:-} -f "$ONLINE/deploy/Dockerfile" -t "$IMAGE" "$ONLINE"

cp -R "$ONLINE/deploy/." "$WORK/"
cd "$WORK"
rm -rf .env backups
cat > .env <<EOF
OB_DB_PASSWORD=$(openssl rand -hex 16)
OB_PUBLISH=127.0.0.1:$PORT
OB_IMAGE=$IMAGE
OB_DOMAIN=localhost
OB_HTTP_PORT=18080
OB_HTTPS_PORT=18443
EOF

say "A server that isn't set up prints a setup token, in plain text"
docker compose up -d --no-build --wait db server backup || fail "the services didn't start"
LOG="$(docker compose logs --no-color server)"
SETUP="$(sed -n 's/.*give this setup token: \([A-Za-z0-9_-]*\).*/\1/p' <<<"$LOG" | tail -1)"
[ -n "$SETUP" ] || fail "no setup token in the server's log"
[[ "$LOG" != *$'\x1b'* ]] || fail "color codes in the server's log"
[ "$(docker compose exec -T server id -u)" != 0 ] || fail "the server runs as root"
docker compose exec -T server ob-server check || fail "the health check says not ready"

say "The web app: pages checked each time, its files kept for good and sent compressed, and installable"
headers="$(curl -fsS -o "$WORK/page.html" -D - "$BASE/w/acme/projects")" || fail "no page at /w/acme/projects"
grep -q '<div id="app">' "$WORK/page.html" || fail "the page isn't the web app"
grep -qi '^cache-control: no-cache' <<<"$headers" || fail "browsers may keep an old page"
grep -qi "^content-security-policy: default-src 'self'; script-src 'self';" <<<"$headers" ||
  fail "the page has no Content-Security-Policy"
script="$(sed -n 's/.*src="\(\/assets\/[^"]*\.js\)".*/\1/p' "$WORK/page.html" | head -1)"
[ -n "$script" ] || fail "no script in the page"
headers="$(curl -fsS -o /dev/null -D - -H 'accept-encoding: br, gzip' "$BASE$script")" || fail "no $script"
grep -qi '^content-encoding: br' <<<"$headers" || fail "$script isn't sent compressed"
grep -qi '^cache-control: public, max-age=31536000, immutable' <<<"$headers" || fail "$script isn't kept for good"
code="$(curl -s -o /dev/null -w '%{http_code}' "$BASE/assets/missing.js")"
[ "$code" = 404 ] || fail "a missing script answered $code"
# What installing the page as an app takes: the manifest, as one, and the icons it names.
headers="$(curl -fsS -o "$WORK/manifest.json" -D - "$BASE/manifest.webmanifest")" || fail "no manifest.webmanifest"
grep -qi '^content-type: application/manifest+json' <<<"$headers" || fail "the manifest isn't sent as one"
icons="$(jq -r '.icons[].src' "$WORK/manifest.json")" || fail "the manifest isn't JSON"
[ -n "$icons" ] || fail "the manifest names no icons"
for icon in $icons; do
  headers="$(curl -fsS -o /dev/null -D - "$BASE$icon")" || fail "no $icon"
  grep -qi '^content-type: image/png' <<<"$headers" || fail "$icon isn't sent as a PNG"
done

say "Setup through the API, and work added"
signed="$(curl -fsS -X POST "$API/setup" -H 'content-type: application/json' --data "$(jq -n --arg t "$SETUP" \
  '{setup_token: $t, workspace_name: "Acme", name: "Maya Owner", email: "maya@acme.test", password: "maya long password"}')")"
SESSION="$(jq -r .token <<<"$signed")"
WS="$(jq -r '.workspaces[0].id' <<<"$signed")"
project="$(call POST "/workspaces/$WS/projects" '{"name": "Website", "key": "WEB"}' | jq -r .id)"
todo="$(call GET "/projects/$project/snapshot" | jq -r '[.lanes[] | select(.status == "todo")][0].id')"
task="$(call POST "/projects/$project/tasks" "$(jq -n --arg l "$todo" '{lane_id: $l, title: "تصميم الصفحة الرئيسية"}')" | jq -r .id)"
[ "$task" != null ] || fail "no work item made"

say "\`ob\` in the image works with an API token"
secret="$(call POST "/workspaces/$WS/api-tokens" '{"name": "Compose check", "scope": "write", "expires_in_days": 30}' | jq -r .secret)"
ob() { docker compose exec -T -e OB_SERVER=http://localhost:8787 -e OB_TOKEN="$secret" server ob "$@"; }
[ "$(ob whoami | jq -r .token.name)" = "Compose check" ] || fail "ob whoami doesn't name the token"
ob add WEB "Added by ob" --priority high >/dev/null || fail "ob add"
[ "$(ob tasks WEB | jq -r '[.[].title] | sort | join(",")')" = "Added by ob,تصميم الصفحة الرئيسية" ] ||
  fail "ob tasks doesn't list both"

say "A backup, everything wiped, the backup restored"
./backup.sh || fail "backup.sh"
file="$(find backups -maxdepth 1 -name 'openboard-*.dump' -printf '%f\n' | sort | tail -1)"
[ -n "$file" ] || fail "no backup in ./backups"
docker compose down -v
docker compose up -d --no-build --wait db server backup || fail "the services didn't start again"
ready
code="$(curl -s -o /dev/null -w '%{http_code}' -H "authorization: Bearer $SESSION" "$API/tasks/$task")"
[ "$code" = 401 ] || fail "the wiped server still knows the session ($code)"
./restore.sh "backups/$file" || fail "restore.sh"
ready
[ "$(call GET "/tasks/$task" | jq -r .title)" = "تصميم الصفحة الرئيسية" ] || fail "the work item isn't back"
[ "$(ob tasks WEB | jq -r 'length')" = 2 ] || fail "ob doesn't find both work items after the restore"

say "HTTPS through Caddy"
docker compose --profile https up -d --no-build caddy
for _ in $(seq 1 60); do
  curl -fsSk --resolve localhost:18443:127.0.0.1 https://localhost:18443/readyz >/dev/null 2>&1 && break
  sleep 1
done
answer="$(curl -fsSk --resolve localhost:18443:127.0.0.1 -H "authorization: Bearer $SESSION" \
  "https://localhost:18443/api/v1/tasks/$task" | jq -r .title)" || fail "no answer through Caddy"
[ "$answer" = "تصميم الصفحة الرئيسية" ] || fail "Caddy answered '$answer'"

say "A browser through Caddy: a secure cookie, HSTS, the live connection, other sites refused"
SITE=https://localhost:18443
caddy() { curl -sk --resolve localhost:18443:127.0.0.1 "$@"; }
headers="$(caddy -f -o /dev/null -D - -H 'content-type: application/json' -H "origin: $SITE" \
  -H 'sec-fetch-site: same-origin' --data '{"email": "maya@acme.test", "password": "maya long password", "cookie": true}' \
  "$SITE/api/v1/auth/login")" || fail "a browser can't sign in through Caddy"
set_cookie="$(grep -i '^set-cookie: __Host-ob_session=' <<<"$headers")" || fail "no __Host- cookie through Caddy"
[[ "$set_cookie" == *"; HttpOnly; SameSite=Strict; Secure"* ]] || fail "the cookie isn't HttpOnly, Strict and Secure"
cookie="${set_cookie#*: }"
cookie="${cookie%%;*}"
grep -qi '^strict-transport-security: max-age=31536000' <<<"$headers" || fail "no HSTS through Caddy"
[ "$(caddy -f -H "cookie: $cookie" "$SITE/api/v1/me" | jq -r .user.email)" = maya@acme.test ] ||
  fail "the cookie doesn't sign in through Caddy"
# The live connection's handshake (HTTP/1.1 upgrade); the connection is then left to time out.
live="$(caddy --http1.1 -i -N --max-time 3 -H "cookie: $cookie" -H "origin: $SITE" -H 'connection: Upgrade' \
  -H 'upgrade: websocket' -H 'sec-websocket-version: 13' -H 'sec-websocket-key: dGhlIHNhbXBsZSBub25jZQ==' \
  "$SITE/api/v1/workspaces/$WS/ws" || true)"
grep -q '^HTTP/1.1 101' <<<"$live" || fail "no live connection through Caddy: $(head -1 <<<"$live")"
code="$(caddy -o /dev/null -w '%{http_code}' -X POST -H "cookie: $cookie" -H 'origin: https://elsewhere.example' \
  -H 'sec-fetch-site: cross-site' "$SITE/api/v1/auth/logout")"
[ "$code" = 403 ] || fail "a change from another site answered $code"
[ "$(caddy -f -H "cookie: $cookie" "$SITE/api/v1/me" | jq -r .user.email)" = maya@acme.test ] ||
  fail "the refused change signed the browser out"

say "The backup settings are checked"
if docker compose run --rm -T -e OB_BACKUP_AT=25:00 backup >/tmp/obcheck-at.log 2>&1; then
  fail "a backup time of 25:00 was taken"
fi
grep -q "OB_BACKUP_AT is a time of day" /tmp/obcheck-at.log || fail "no word on the bad backup time"

say "The server stops cleanly on SIGTERM"
start=$(date +%s)
docker compose stop server
took=$(($(date +%s) - start))
[ "$took" -lt 10 ] || fail "stopping took ${took}s"
LOG="$(docker compose logs --no-color server)"
grep -q '"stopped"\|stopped$\| stopped' <<<"$LOG" || fail "no clean stop in the log"

say "All good"
