# M3 report: members and access

Date: 2026-12-05. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

M3 is done on Linux. The owner and admins now manage people in the app: Members (roles,
deactivate and reactivate, reset links), Invites and the invite dialog, the Audit log, and each
project's Members & access tab (open or private, who can do what and why, add or remove someone
with a role). Everyone has an Account screen (name, password, sessions). The join and reset screens
show what the prototype shows, and only people who can edit are offered as assignees. Screens,
wording and behaviour follow the prototype; the differences are listed below.

Tests: 206 pass in CI's `server` job (server, shared rules, SDK, client state, Arabic layout) and
89 in the app, plus the end-to-end guest flow (CI job `e2e`) and 15 screenshot tests run with
`--ignored`. `cargo fmt`, `clippy -D warnings` and the text-wrapper check are clean. CI is green
on Linux and macOS for the M3 commits; Windows isn't checked.

The exit check, **the guest flow works end to end through the UI**, was checked two ways:

- **In a test.** `ob-app/tests/guest_flow.rs` drives two app windows against a real server: Maya
  invites a guest to one project; Noura joins from the link and sees only that project; Maya
  assigns her a work item, adds her to a second project and removes her again, and Noura's window
  follows each change; deactivating Noura sends her window back to sign-in; a reset link lets her
  back in. It runs in the CI job `e2e`.
- **By hand**, with the real app in separate windows on one Linux desktop, against `try.sh`'s server
  and demo workspace (`docs/m3/run-*.png`):
  1. Maya Chen made a guest link for Personal Website (editor) and Learning Japanese (viewer) and
     copied it (`run-1`).
  2. In a new window, the pasted link showed who invited, to which workspace, and both projects with
     their role (`run-2`). Yusuf Rahman joined and saw only those two projects; Maya's open Members
     list added him and her Invites count went down, with nothing reloaded (`run-3`).
  3. Earlier in the run, with another guest, Sara Lindqvist: on Learning Japanese's Members & access
     tab Maya added Sara as viewer (`run-4`), and Sara's window showed the project without a restart
     (`run-5`).
  4. Maya deactivated Sara: Sara's window went back to sign-in and said why (`run-6`).
  5. Maya reactivated Sara (her project rows were kept) and made a reset link (`run-7`). Pasted in
     Sara's window, it said whose password it sets (`run-8`), and the new password signed her back
     in with both projects (`run-9`).

## What trying it by hand found

Each was fixed with a test written first, which failed before the fix:

- **Live updates never arrived over https.** The live connection had no TLS built in, so against
  an https server (the deployment the plan describes) it failed, and screens only changed after a
  restart. It now uses the same TLS setup as the other calls: this computer's own certificate check
  (`tls_trusted`).
- **The app stopped on a computer whose trusted certificates can't be loaded** (a Linux system
  without its CA bundle): the HTTP library panics then. Now http servers still work, and https ones
  are refused with the reason (`tls_unavailable`, and sign-in says so).
- **Text cut off at the window's edge**: the invite link and its note, the task sheet's assignee
  note, long audit lines. They wrap now; the link breaks anywhere, left to right, like the
  prototype's link box.
- **A menu past the bottom of the window**: the "add someone" select at the foot of the access tab
  opened downward out of the window, so the last people couldn't be picked. Selects now open upward
  when there's no room below.
- **The join screen showed less than the prototype.** It now has the sender's avatar, "Maya Chen
  invited you to Acme Studio", the projects with their role, and a "Join Acme Studio" button. A
  reset link says whose password it sets, and a used or expired one says so as soon as it's pasted.
- **An Arabic name pulled "(guest)" to its left** in the add-someone select. The role is now shown
  apart from the name.

The end-to-end test found three more, fixed in the first M3 commit: shortcuts did nothing right
after signing in, a deactivated person's window kept showing the workspace, and sessions made by
signing in were named differently from the others.

## What was built

| Part | Where | Tests |
|---|---|---|
| Members and roles, deactivation, invites (kept only as a hash, shown once), reset links, project members and visibility, sessions, the audit log in words | `ob-server`: `service/members.rs`, `invites.rs`, `auth.rs`, `projects.rs`, `audit.rs` | `members.rs`, `auth.rs`, `access.rs` and M1's access rules |
| The calls the screens make; people and access queries | `ob-client`: `calls.rs`, `query.rs` | unit tests; two-client tests |
| Members, Invites, invite dialog, reset links, Audit log, Account, Members & access tab, assignees | `ob-app`: `views/people.rs`, `invite.rs`, `access.rs`, `task_sheet.rs` | 23 in `tests/people_screens.rs` |
| Sign in, join and reset | `views/auth.rs` | `guest_flow.rs`, screenshots |
| Secure connections | `ob-sdk/src/tls.rs` | `tls_trusted`, `tls_unavailable` |
| Screenshots | `docs/m3/m3-*-linux.png` | `tests/screen_shots.rs` (also run on macOS in CI) |

`docs/try.md` has a "What to try (M3)" list for your Mac.

## Where it differs from the prototype

- Members are listed by name; the prototype lists them in the order they joined. The app doesn't
  get join dates yet. It's a small change if you want the prototype's order.
- No online dots next to people yet: presence comes with chat in M4.
- Invites has no link column. The server keeps only a hash of each link, so a link is shown once,
  when it's made; if it's lost, revoke it and make a new one. The screen says so.
- The prototype's "Open as a new person" buttons and its event pop-ups were there to act out a
  second computer. The app has Copy, and the other person's window simply updates.

## Not verified

- **macOS**: the screen tests and the M3 screenshots pass in CI on a Mac, and `try.sh` runs there in
  CI too. The two-window guest flow, in the test and by hand, ran on Linux only. Please try it on
  your Mac with `try.sh` (the M3 list in `docs/try.md`). If you send the Mac screenshots (artifact
  `rtl-macOS`), I'll check them.
- **https on a Mac**: the secure connection uses the Mac's own certificate check, which is tested on
  Linux only. `try.sh` runs over http on your own computer, so it doesn't touch this.
- **Windows**: not checked, as you asked.
- The session token is still kept in a `0600` file, not the system keychain.

## Next, and still waiting on you

M4 (chat) is next. The three prototype defaults matter from there: guests don't see workspace
pages; guests can DM only people they can see; members can create public and private channels.
In M4 the join screen's sentence will also say the guest gets their projects' channels.
