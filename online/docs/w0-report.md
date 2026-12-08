# W0 report: the base for the web app

Date: 2026-12-08. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W0 is done and was checked here in Chromium. The desktop app is gone, the server signs browsers
in and sends the web app, and the web project has its generated types, tests, size budget and CI
job. Firefox, WebKit, `try.sh` on a Mac and CI itself have not run: GitHub Actions is still off
for the repository (see "Not verified").

- **The desktop app is removed**: `crates/ob-app`, its GPUI patches for Arabic, the Arabic lab,
  and the Mac and Windows app packages with their release jobs. The server, `ob` and its MCP
  server, Docker Compose, backups, and the release of `ob` and the server image all stay.
- **Browsers sign in with a cookie that the page's scripts can't read.** Sign-in, first-time
  setup, invite and reset links ask for it (`cookie: true`). The answer then sets `ob_session`
  (HttpOnly, SameSite=Strict, 90 days like any session) and holds no token. Over HTTPS the
  cookie is `__Host-ob_session` and Secure, and only that name is read. Sign Out ends the
  session and clears the cookie. Apps and `ob` keep their bearer tokens, which come first, and an
  API token never works as a cookie.
- **Other sites can't act in someone's name.** A change, or a live connection, that another
  site's page starts is refused with "This request came from another site." (403). Browsers say
  where a request comes from (`Sec-Fetch-Site`); older ones send `Origin`, which must be the
  server's own address. This is the same rule as Go's CrossOriginProtection. `ob` and scripts
  send neither and pass.
- **The server sends the web app** from `OB_WEB_DIR`:
  - Files named by their content are kept by browsers for a year; everything else is checked
    each time, so a new version arrives on reload.
  - Page addresses (`/w/acme/…`, invite links) get the app. A missing file is a 404, never a page.
  - Brotli or gzip copies go to browsers that take them, and hidden files (`.env`, `.git/`) are
    never sent.
  - Every answer carries a strict Content-Security-Policy: only the server's own scripts, nothing
    from other sites, no framing. API answers are never stored by the browser, and HTTPS adds
    HSTS.
  - A server whose `OB_WEB_DIR` has no `index.html` stops at start and says so.
- **The web app** (`web/`): Svelte 5, TypeScript (strict) and Vite. So far it signs you in, keeps
  you signed in across reloads and tabs, shows who you are and the live connection's state (Live,
  Connecting…, Offline, trying again), and signs you out. A session ended elsewhere sends the
  page back to sign-in within seconds. The first load is 15.8 KB of script and 1.0 KB of styles,
  compressed. The build fails past 100 KB and 25 KB, or with any inline script.
- **The types come from Rust**: 55 TypeScript files made by ts-rs from the server's own types
  (records, events, live frames, sign-in bodies and answers). The output is the same on every
  run, and CI fails if the committed files differ.
- **`try.sh` builds the web app and opens it in your browser** (it needs Node.js 22.12 or newer:
  `brew install node`). The Docker image holds the web app too (`OB_WEB_DIR` is set), so
  `docker compose up` serves it.
- **CI** (`.github/workflows/online.yml`):
  - The new `web` job checks the types, runs the type checks, unit tests and the build within
    its budget, then runs the browser tests in Chromium, Firefox and WebKit against a real
    server on Postgres 16.
  - The `try` job (Mac) builds the web app and signs a demo person in with a cookie.
  - The `compose` job checks the web app in the image and a browser's sign-in through Caddy over
    HTTPS.
  - The release workflow checks that each server image holds the web app.

Tests: 363 pass in CI's `server` job (349 once the desktop app was gone; 13 browser tests and 1
process test are new). The web app has 27 unit tests and 3 browser tests (plus the setup that
makes their workspace). `cargo fmt`, `clippy -D warnings`, `svelte-check` and `tsc` are clean, and
actionlint passes on both workflows.

It was checked four ways:

- **Rules first.** Each server rule in `crates/ob-server/tests/browser.rs` failed before its code:
  no cookie, no web app files, and a hidden `.env` that was served until the check was added.
  `tests/process.rs` runs the server program with and without a web app folder. The web app's
  unit tests cover error answers, device names, and the live connection: its retries, being
  signed out, and being stopped during its sign-in check. That last test was missing until
  changing the code showed that no test noticed.
- **Browser tests in Chromium** against a real server (`web/tests/e2e/`):
  - the cookie's flags, and that the page can't read it;
  - no Content-Security-Policy violations and no console errors;
  - a reload and a new tab stay signed in, and Sign Out works;
  - a wrong password says so and keeps nothing;
  - a session ended elsewhere returns the page to sign-in.
- **A hand run of `try.sh`** as a person would run it, with the demo workspace. It built the
  server and the web app, started them and printed who can sign in. Then, in Chromium:
  - Maya and Noura signed in, and Noura's Arabic name shows correctly;
  - a wrong password and Tom's deactivated account were refused, each with its own message;
  - a reload was back to Live in 40 ms.

  The checks the `try` job runs (the page, a cached and compressed script, a cookie sign-in)
  passed against the same server. Screens are in `docs/w0/`.
- **Docker, end to end** (`scripts/compose-check.sh`, image built from source) passes here, with
  the web app built in the image by Node 24. Its new checks:
  - the server sends the web app, with page addresses checked each time and a script kept for
    good and sent compressed;
  - through Caddy over HTTPS, a browser's sign-in gets a `__Host-` cookie that is Secure, along
    with HSTS;
  - the cookie signs the browser in and opens the live connection;
  - a change from another site is refused, and the browser stays signed in.

## Not verified

- **Firefox and WebKit** (Safari's engine): they aren't available here. The CI job runs them,
  but GitHub Actions has been off since 2026-12-06, so no workflow has run since then.
- **`try.sh` on a Mac** with Node from Homebrew: the `try` job does this. It was run here on
  Linux only.
- **The speed targets beyond size**: "a change from someone else shows within 50 ms", "a board
  of 1,000 work items draws in under 150 ms" and "a 10,000-message channel scrolls smoothly"
  need the board (W1) and chat (W3), and their checks come with them.
- **The prototype's font** (IBM Plex Sans Arabic) isn't bundled yet, so the system font shows.
  It comes with the prototype's look in W1.

## Choices made

- **Svelte 5, as recommended.** Your answer on the stack is still open. Most of W0 doesn't depend
  on it: the server work, the generated types, the browser tests, CI, Docker and `try.sh`. If you
  pick another stack, about 600 lines in `web/src` change.
- **The cookie lasts 90 days**, like every session, and isn't renewed by use. Signing in again
  after 90 days matches the apps.
- **Node.js only builds the web app.** Nothing runs on Node in production: the Rust server sends
  the files. The Docker image builds it with Node 24, and CI uses Node 24 too.
- **Until W1, first-time setup is done through the API** or by `try.sh`. The web app's setup,
  invite and reset screens are W1 work, and the server already signs browsers in through all
  four.

## Next: W1

Sign in, join, setup and reset links; the sidebar; the Kanban board with dragging; work item
details; new work item; labels and modules; filters; search and Cmd-K; Home; archive; live
updates; Arabic. These are M2's screens, on the web, with the prototype's look. Also in W1: the
first speed checks (a remote change on screen, a board of 1,000 work items).
