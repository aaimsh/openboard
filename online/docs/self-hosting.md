# Running your team's OpenBoard Online server

OpenBoard Online keeps a team's projects, work items, chat and pages on one server that you run.
Everyone opens that server's address in a web browser and signs in; agents and scripts
use `ob` with an API token. This guide sets the server up with Docker Compose: Postgres 16, the
server, nightly backups, and HTTPS through Caddy if you want it.

## What you need

- A machine that stays on: a small Linux server or VM is plenty for a team (1 CPU, 1 GB of memory,
  a few GB of disk). A Mac or PC with Docker Desktop works too, for trying it out.
- Docker Engine with Compose v2 (`docker compose version`).
- For HTTPS: a domain name whose DNS points at the machine, with ports 80 and 443 open to the
  internet (Caddy gets and renews the certificate from Let's Encrypt).

Without HTTPS, browsers talk to the server in plain HTTP: passwords and work go over the network
unencrypted. That is fine on a network you trust (an office LAN, a VPN such as Tailscale), not on
the open internet.

## 1. Get the files and settings

```sh
git clone https://github.com/<owner>/openboard.git
cd openboard/online/deploy
cp .env.example .env
```

Edit `.env`:

- `OB_DB_PASSWORD`: the database's password, letters and digits only. Make one with
  `openssl rand -hex 24`.
- `OB_PUBLISH`: where the server listens on this machine. `8787` (the default) is port 8787 on
  every network interface. With HTTPS, set `127.0.0.1:8787` so it is only reached through Caddy.
- `OB_DOMAIN`: for HTTPS, the server's domain name, such as `board.example.com`.
- `OB_BACKUP_AT`, `OB_BACKUP_TZ`, `OB_BACKUP_KEEP_DAYS`: when the nightly backup runs (03:00 UTC by
  default) and how many days of backups are kept (14).
- `OB_IMAGE`: leave it empty to build the server from this source; or name a released image, such
  as `ghcr.io/<owner>/openboard-online-server:0.1.0`.

`.env` holds a password: it stays on this machine (git ignores it).

## 2. Start it

Built from source (the first build takes several minutes):

```sh
docker compose up -d --build                  # plain HTTP on port 8787
docker compose --profile https up -d --build  # and HTTPS at https://OB_DOMAIN
```

With a released image in `OB_IMAGE`, leave out `--build`: Compose pulls the image.

`docker compose ps` shows the services; the server says `healthy` once it is ready.

## 3. Set up the workspace

The first time, the server has no workspace and no owner. It prints a setup token in its log:

```sh
docker compose logs server | grep "setup token"
```

The line says `give this setup token: …`. (Until setup is done, each start prints a new one; set
`OB_SETUP_TOKEN` in `.env` to choose it yourself.)

Then open the server's address in a browser (`https://board.example.com` with HTTPS, or
`http://<machine>:8787` without it). A server that isn't set up opens on **Set up OpenBoard
Online**: give the setup token, the workspace's name, and your name, email and password. You
become its owner.

Use the address everyone else will use: invite links are made from it.

## 4. Bring the team in

There is no email: you hand out links yourself.

- **Invite** people with Invite People… (in the workspace menu, on the workspace's name at the top
  of the sidebar), or + Invite people on Members. Each invite is a link; the person opens it in a
  browser. A guest sees only the projects they are added to, on each project's Members & access
  tab.
- **Forgotten password**: an owner or admin opens Members and clicks **Reset link** beside the
  person, then passes that one-time link on the same way.
- **Agents**: each person makes their own API tokens (Account > API Tokens) and runs
  `ob login <server>` on the computer the agent uses (`ob help` says the rest). `ob` for macOS,
  Windows and Linux comes with each release.
- **An app of its own**: anyone can install OpenBoard Online from the browser, so it opens in a
  window of its own with its icon in the Dock or taskbar: the Install button at the right of the
  address bar in Chrome and Edge, File > Add to Dock in Safari on a Mac (macOS Sonoma or newer),
  Share > Add to Home Screen on an iPhone or iPad, and the web app button in the address bar in
  Firefox on Windows (143 or newer). Chrome and Edge offer it only over HTTPS.

## Backups

The `backup` service runs `pg_dump` every night at `OB_BACKUP_AT` in `OB_BACKUP_TZ` and keeps the
dumps in `deploy/backups/` for `OB_BACKUP_KEEP_DAYS` days. Copy that folder somewhere else as
well (another machine, a bucket): a backup on the same disk doesn't survive the disk.

```sh
./backup.sh                                            # one more, now
ls backups/                                            # openboard-YYYY-MM-DD-HHMMSS.dump
./restore.sh backups/openboard-2026-12-06-030000.dump  # put one back
```

`restore.sh` stops the server, replaces the whole database with the backup, and starts the server
again. Everything after the backup is gone, so make a fresh `./backup.sh` first if you may want
it back. Open pages reconnect by themselves.

## Updates

Make a backup, then:

```sh
git pull
docker compose up -d --build     # or, with OB_IMAGE: change its version, then docker compose up -d
```

The server updates its database by itself when it starts. Open pages reconnect; reloading one
brings the new version of the web app.

## Looking after it

- `docker compose logs -f server`: what the server is doing. The log is plain text.
- `docker compose exec server ob-server check`: exit code 0 when the server is ready (Docker's
  health check runs it every 10 seconds).
- `docker compose restart server`: requests under way finish; live connections get 5 seconds.
- `docker compose down` stops everything and keeps the data. `docker compose down -v` also deletes
  the database and Caddy's certificates: only when you mean to start over.
- `ob` is in the server's image as well, handy for a quick look with a token:
  `docker compose exec -e OB_SERVER=http://localhost:8787 -e OB_TOKEN=obo_… server ob projects`.
- Another proxy in front instead of Caddy (nginx, a load balancer): it must pass the `Host` and
  `Origin` headers through unchanged and set `X-Forwarded-Proto: https`. The server checks them
  to refuse requests that other sites' pages make in someone's name, and keeps browsers' sign-in
  to HTTPS with them.

## When something goes wrong

- **`set OB_DB_PASSWORD in .env`**: `.env` is missing or has no password.
- **The browser can't reach the server**: check the address (`http://` without HTTPS), that
  `docker compose ps` shows the server healthy, and that the port is open
  (`curl http://<machine>:8787/api/v1/meta` answers with JSON).
- **Every change in the browser says "This request came from another site."**: a proxy in front
  rewrites the `Host` header. Have it pass `Host` through unchanged.
- **HTTPS doesn't work**: `docker compose logs caddy`. The domain's DNS must point at this
  machine and ports 80 and 443 must reach it, or Let's Encrypt can't check the domain.
- **The setup token is refused**: use the one from the latest start (`docker compose logs server`
  shows each), or the `OB_SETUP_TOKEN` you set.
- **A backup didn't happen**: `docker compose logs backup` says when it made each one and when the
  next one is due.
