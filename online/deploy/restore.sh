#!/bin/sh
# Puts a backup back, replacing everything the database holds now:
#   ./restore.sh backups/openboard-2026-12-06-030000.dump
# The server stops, the database is made again from the file, and the server starts; open pages
# reconnect on their own. Make a backup first (./backup.sh) if what is there now matters.
set -eu
cd "$(dirname "$0")"
if [ $# -ne 1 ]; then
    echo "usage: $0 FILE (a .dump in $(pwd)/backups)" >&2
    exit 2
fi
file="$1"
[ -f "$file" ] || file="backups/$1"
if [ ! -f "$file" ]; then
    echo "No such backup: $1" >&2
    exit 1
fi
# The backup service sees ./backups as /backups.
if [ "$(cd "$(dirname "$file")" && pwd -P)" != "$(cd backups && pwd -P)" ]; then
    echo "Copy the file into $(pwd)/backups first." >&2
    exit 1
fi
name="$(basename "$file")"
echo "Restoring $name. The server stops until it is done."
docker compose stop server
docker compose run --rm -T -e NAME="$name" --entrypoint sh backup -euc '
    pg_restore --list "/backups/$NAME" >/dev/null
    dropdb --force --if-exists "$PGDATABASE"
    createdb --template=template0 --encoding=UTF8 --locale=C.UTF-8 "$PGDATABASE"
    pg_restore --exit-on-error --no-owner --role="$PGUSER" --dbname="$PGDATABASE" "/backups/$NAME"
'
docker compose start server
echo "Restored $name. The server is starting."
