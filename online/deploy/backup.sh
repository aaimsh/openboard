#!/bin/sh
# Makes a backup now, into ./backups beside this script, where the nightly ones are:
#   ./backup.sh
set -eu
cd "$(dirname "$0")"
exec docker compose run --rm -T backup now
