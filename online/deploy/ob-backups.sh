#!/bin/sh
# OpenBoard Online's backups, run by the backup service (postgres:16, so pg_dump matches the
# database). With no argument: a backup every day at OB_BACKUP_AT (HH:MM) in OB_BACKUP_TZ, each
# kept OB_BACKUP_KEEP_DAYS days, in /backups (./backups beside compose.yaml). `now`: one now.
#
# A backup is `pg_dump --format=custom` of the whole database, named
# openboard-YYYY-MM-DD-HHMMSS.dump in OB_BACKUP_TZ; restore.sh puts one back. It holds everything
# the team keeps in OpenBoard Online, so it is readable only by root.
set -eu
AT="${OB_BACKUP_AT:-03:00}"
ZONE="${OB_BACKUP_TZ:-UTC}"
KEEP="${OB_BACKUP_KEEP_DAYS:-14}"
DIR=/backups
umask 077

say() { echo "ob-backups: $*"; }

backup() {
    name="openboard-$(TZ="$ZONE" date +%Y-%m-%d-%H%M%S).dump"
    part="$DIR/.$name.part"
    if ! pg_dump --format=custom --file="$part"; then
        rm -f "$part"
        say "pg_dump failed: no backup made"
        return 1
    fi
    mv "$part" "$DIR/$name"
    say "made $name ($(du -h "$DIR/$name" | cut -f1))"
    find "$DIR" -maxdepth 1 -name 'openboard-*.dump' -mmin +$((KEEP * 1440)) -print -delete |
        sed 's|^.*/|ob-backups: removed |'
}

# The settings, checked once.
case "$KEEP" in '' | *[!0-9]*) say "OB_BACKUP_KEEP_DAYS is a number of days (got '$KEEP')"; exit 1 ;; esac
[ -f "/usr/share/zoneinfo/$ZONE" ] || { say "OB_BACKUP_TZ is a time zone like UTC or Asia/Riyadh (got '$ZONE')"; exit 1; }
case "$AT" in
    [0-9][0-9]:[0-9][0-9]) TZ="$ZONE" date -d "today $AT" +%s >/dev/null 2>&1 || AT=bad ;;
    *) AT=bad ;;
esac
[ "$AT" != bad ] || { say "OB_BACKUP_AT is a time of day like 03:00 (got '${OB_BACKUP_AT:-}')"; exit 1; }
mkdir -p "$DIR"

case "${1:-}" in
    now) backup; exit ;;
    '') ;;
    *) echo "usage: ob-backups [now]" >&2; exit 2 ;;
esac

# Docker stops the service with SIGTERM: go at once, between backups.
trap 'exit 0' TERM INT
say "a backup every day at $AT ($ZONE), each kept $KEEP days"
while :; do
    now=$(date +%s)
    next=$(TZ="$ZONE" date -d "today $AT" +%s) || next=$((now + 3600))
    if [ "$next" -le "$now" ]; then
        # A time that doesn't exist that day (a clock change) is tried again in an hour.
        next=$(TZ="$ZONE" date -d "tomorrow $AT" +%s) || next=$((now + 3600))
    fi
    sleep $((next - now)) &
    wait $!
    backup || true
done
