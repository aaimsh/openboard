# M0 report: scaffold and spikes

Date: 2026-12-05. Branch: `claude/project-thread-pnz3up` (the plan named `ccr-2870398e-hpc1tj`; this
session may only push to `claude/project-thread-pnz3up`, so the work is there).

## Done

- `online/` Cargo workspace: `ob-shared`, `ob-server`, `ob-sdk` (stub), `ob-app`, `ob-cli` (stub),
  Rust 1.100.1 pinned, `Cargo.lock` committed.
- Postgres harness: each server test gets its own database cloned from a migrated template. Boot
  refuses a database whose collation is not UTF-8. Arabic trigram search works (`pg_trgm`), and
  position keys sort bytewise (`COLLATE "C"`). 4 tests.
- CI (`.github/workflows/online.yml`): server job (Postgres 16, fmt, clippy, tests, text-wrapper
  check) and app job on Linux, macOS and Windows (clippy, tests, render screenshots, the lab app as
  a download).
- The five text wrappers (`ob-app/src/text/`) and the CI check that screens use only them.
- Arabic spike: see `rtl-spike.md`.
- Bridge spike: Tokio runtime inside GPUI, results reach views; WebSocket frames apply in order, a gap
  asks for a resync; a scripted transport drives a view step by step in tests.
- Interaction spike: dragging a card between lanes sends "after X, before Y" anchors; Cmd/Ctrl-K
  opens the command bar; only one overlay is open at a time.

All tests pass on Linux: 58 pass, 1 ignored (the screenshot test, run separately in CI and here by
hand). `cargo fmt --check` and `clippy -D warnings` are clean.

## Arabic gate

| Surface | Rung | Linux (here) | macOS | Windows |
|---|---|---|---|---|
| Labels, wrapped text, Markdown view | 1 (wrappers) | all D checks pass | all pass (CI); owner's check passed | not checked (owner's call) |
| Single-line field, Markdown editor | 2 (gpui-bidi + gpui-base patch) | all E checks pass | all pass (CI) | not checked (owner's call) |

- Stock kit failed E1, E2, E3, E4, E5, E6 and E8, so editing needs rung 2. The patch is small:
  `gpui-base` 162 lines added in 4 files, `gpui-bidi` 211 lines (mostly tests). No rung 3 work.
- Decision (updated 2026-12-05): **rung 2, gate passes on Linux and macOS.** On a Mac, the real
  Core Text run first showed harakat drawn inside their letters (a sign bug in GPUI's Apple text
  code). That is fixed in a vendored `gpui-pre-apple`, and check D9 now covers it. After that, every
  D and E check passed in CI, and the owner checked the lab app on a Mac. Windows had two DirectWrite
  bugs in GPUI's Windows backend (reversed letters, wrong paragraph side). Both are patched in a
  vendored `gpui-pre-windows`, but the Windows checks were not finished: the owner chose to skip
  them, so Windows is **not verified**. See `vendor/README.md`.
- Time: about 1 day of the 7-day box for rung 2.

## What could not be verified here

- macOS and Windows: the same tests run in CI (Actions is on; the first run started with the push).
- Windows saves no screenshot (GPUI has no headless renderer there); its checks are position-based.
- Real keyboards, Arabic input methods, clipboard with other apps: manual checklist.
- At a direction change, the caret follows the strong-caret rule (one place per offset), which can
  differ slightly from TextEdit or Notepad at those points.
- Known small limits: inline code has no background or monospace font; numbered list markers show
  as "1."; raw Markdown punctuation in the editor can appear mirrored next to Arabic.

## Sizes

- Cold build of the app on this 4-core machine: about 7 minutes; the server about 2 minutes.
- No change to the milestone sizes from the plan. The Arabic work in M2 (title and notes on screen)
  is smaller than planned, because the editing fixes are already done and tested.

## Prototype defaults to confirm

1. Guests don't see workspace-level doc pages (only pages of projects they can view).
2. Guests can start a DM only with people they can see.
3. Members can create public and private channels.

## Asks

1. Run the lab app on a Mac and a PC with the checklist in `rtl-spike.md` (the CI run's `rtl-macos`
   and `rtl-windows` downloads hold the built app).
2. Confirm or change the three defaults above.

Next: M1 (server core), then M2 (screens), which the owner cleared on 2026-12-05 with Windows unchecked.
