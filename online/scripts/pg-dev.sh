#!/usr/bin/env bash
# Start (or stop) a throwaway Postgres 16 for development and tests.
#   eval "$(scripts/pg-dev.sh start)"   prints `export DATABASE_URL=...`
#   scripts/pg-dev.sh stop
# The cluster runs as user postgres with --locale=C.UTF-8, so pg_trgm keeps Arabic letters.
set -euo pipefail
PGBIN="${PGBIN:-/usr/lib/postgresql/16/bin}"
DATA="${OB_PG_DATA:-/tmp/ob-pg}"
PORT="${OB_PG_PORT:-55432}"
as_pg() { if [ "$(id -u)" = 0 ]; then su postgres -s /bin/bash -c "$*"; else bash -c "$*"; fi; }
case "${1:-start}" in
  start)
    if [ ! -f "$DATA/PG_VERSION" ]; then
      mkdir -p "$DATA"; [ "$(id -u)" = 0 ] && chown postgres "$DATA"
      as_pg "$PGBIN/initdb -D $DATA -U postgres --auth=trust --encoding=UTF8 --locale=C.UTF-8" >&2
      echo "max_connections = 300" >> "$DATA/postgresql.conf"
      echo "fsync = off" >> "$DATA/postgresql.conf"
      echo "synchronous_commit = off" >> "$DATA/postgresql.conf"
    fi
    if ! as_pg "$PGBIN/pg_ctl -D $DATA status" >/dev/null 2>&1; then
      as_pg "$PGBIN/pg_ctl -D $DATA -o '-p $PORT -k /tmp -c listen_addresses=127.0.0.1' -l $DATA/log -w start" >&2
    fi
    echo "export DATABASE_URL=postgres://postgres@127.0.0.1:$PORT/postgres"
    ;;
  stop) as_pg "$PGBIN/pg_ctl -D $DATA -m fast stop" >&2 ;;
  *) echo "usage: $0 start|stop" >&2; exit 2 ;;
esac
