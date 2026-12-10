# W2 report: M3's screens on the web

Date: 2026-12-10. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W2 is done and was checked here in Chromium. The web app now has every screen M3 had, with the
prototype's look: Members (roles, deactivating, reset links), Invites and the invite dialog, a
project's Members & access tab (open or private, who can do what and why, adding, changing and
removing people, archiving the project), the audit log, and Account (name, password, sessions).
Cmd-K, the workspace menu and the keys have them too, with Invite People.

M3's exit check passes in two browsers: a guest is invited to one project, joins, gets a work
item, is added to a second project and removed again, is deactivated and signed out, and comes
back with a reset link (details below).

Tests: 301 unit tests and 93 browser tests pass (plus the setup that makes their workspace).
`svelte-check`, both `tsc` checks and the size budget are clean: the first load is 66.6 KB of
script, 5.0 KB of styles and 18.7 KB of fonts, compressed (limits 100, 25 and 50). Of 368 faults
planted on purpose, the tests caught all 368; the few they caught only after a test was made
stronger are listed under "How it was checked". Firefox, WebKit (Safari's
engine), a Mac and CI have not run (see "Not verified").

## What was built

| Step | What | Commit |
|---|---|---|
| 2.1 | People and access in the client state: role changes, deactivating and reactivating, adding, changing and removing someone in a project, one's own name, revoking an invite, all shown at once and refused before sending where the server would refuse; the queries behind the screens; the calls that answer with something (invite and reset links, the audit log, sessions, a new password); the audit log in words. The Rust client's tests, ported | `b24dcea` |
| 2.2 | Members, for the owner and admins: roles, deactivate and reactivate, reset links shown once with Copy | `e54e46d` |
| 2.3 | Invites and the invite dialog: role, projects with their role, how many uses; the link shown once; revoking | `bb6a826` |
| 2.4 | A project's Members & access tab: open or private, everyone with what they can do and why, adding, changing and removing people, archiving and unarchiving the project | `0068c08` |
| 2.5 | The audit log (100 rows at a time, Show older) and Account (name, password, sessions), with a link to it at the bottom of the sidebar | `6edecfa` |
| 2.6 | The guest flow end to end in two browsers | `05f0be0` |
| 2.7 | Cmd-K, the menus and keys for the new screens and Invite People; Arabic on the new screens; a person's name kept on one line in crowded tables; screenshots; this report | the commit with this report |

Also during W2 (`8018197`): the drag test on a 1,000-item board missed a frame in about two runs
of three on this machine. Each frame of a drag read every card of the lane; it now finds its place
by halving, and a drag frame costs 0.6 to 3 ms.

## The guest flow

`web/tests/e2e/guest.spec.ts` runs it through the page, with the owner in one browser and the
guest in another:

1. The owner opens Invites, makes a guest link for one private project as editor, and the guest
   opens it in their own browser: the join screen lists that project, and once joined they see
   only it. No Workspace section, no New project, nothing assigned to them. The server shows
   them no more either: the list of projects it gives them has only that one, and an open
   project's data answers "not found".
2. The owner assigns them a work item there: it shows in their Assigned to me at once, and they
   change its title.
3. The owner adds them to a second project as viewer, from its Members & access tab: it appears
   in their sidebar at once, says "You can view" and they can't add work. Removed, it goes at
   once, and the page they were on says Not found.
4. The owner deactivates them on Members: their page signs out at once with the reason, their
   open work is unassigned, and signing in is refused. Reactivating doesn't bring the old
   session back.
5. The owner makes a reset link; with it the guest chooses a new password and is signed in, to
   the first project alone, where their change stayed. Later they sign in with the new password.

## Arabic

`web/tests/e2e/arabic.spec.ts` has a new test for the W2 screens, signed in as an admin with an
Arabic name, with an Arabic guest, member and project beside English ones: Members, a reset link,
Invites and the invite dialog, the project's Members & access, the audit log and Account. It
checks, by measuring the page, that Arabic names read right to left and start in the same column
as the English ones, that sentences mixing both keep their order, and that the name field writes
right to left.

It found two faults, now fixed:

- The audit log's sentences moved a number before an Arabic name ("Deactivated <name>; 1 open
  task unassigned" showed the 1 first). Names in the log's sentences are now kept apart from the
  words around them, as the add menu's names already were.
- In any language: when a table was crowded, Members and Members & access put a person's name
  under their initials, or broke it over two lines. This showed only in the full run, where the
  workspace had a dozen projects and each person's Projects column was long. The prototype's
  row allows it; now the name stays whole beside the initials and the projects wrap instead. Two
  new browser tests check every row in a narrow window, which crowds the table the same way.

## How it was checked

- **Rules first.** Each rule has a unit test seen failing before its code: the Rust client's
  members tests, ported; the invite dialog, the add row, the audit log's pages, the account
  checks; the table of actions, which now also lists every shortcut.
- **Browser tests in Chromium** against a real server on a new database: Members, Invites,
  Members & access, Account and the audit log, each with a second browser where another
  person's page must follow at once (a role change, an added project, a deactivation); the guest
  flow; Cmd-K and the keys; Arabic. They also fail on any console error or Content-Security-Policy
  violation.
- **Planted faults.** For every step, a script changed the code in one place at a time and ran
  the tests that should notice: 2.1 40, 2.2 44, 2.3 54, 2.4 58, 2.5 62, 2.6 27 (10 of them in
  the server), 2.7 46, and 37 for the drag fix. All were caught. Some only after a test was made
  stronger:
  - seven of the ported Rust tests let a fault through, as the Rust ones would (2.1);
  - two in the invite dialog (2.3), and one in the access tab, where the add row kept the last
    project's choice when going straight from one project's tab to another's (2.4);
  - in the guest flow, a server that showed guests every open project: the page's own copy of
    the access rule hid them, so the test now asks the server what the guest can see (2.6);
  - three in the drag fix are caught by its new unit tests, not by the browser.
- **By hand**, on the demo workspace in Chromium: the screens in `docs/w2/` (Members, Members &
  access and Account in light and dark; Invites, the invite dialog and its link, the audit log,
  the workspace menu, Cmd-K, and a guest's Home and Members & access).

## Differences from the prototype

Where the prototype draws nothing (the dialogs' details, the menus, Account's sessions), M3's
desktop app was followed. These differ from the prototype, or from M3:

**Members**

- Sorted by name (M3); the prototype keeps the order people joined in, which the server doesn't
  record.
- A person's initials and name stay on one line, the name whole; a long list of projects wraps
  instead (the prototype's row put the name under the initials once the list was long).
- Status says active or deactivated; presence (online) comes with chat, in W3.
- The reset link dialog has Done and Copy (M3) instead of the prototype's pretend "Open as", and
  says this is the only time the link is shown.

**Invites and the invite dialog**

- Projects are in the sidebar's order (M3 used the order they were made in).
- No Link column: the server keeps only a hash of each link, so it can't be shown again (M3).
- The link dialog has Done and Copy instead of "Open as new person".
- A guest invite says what a guest will see (M3).
- An error goes away as soon as anything in the form changes (the prototype and M3 kept it).
- A link the server makes after the dialog was closed still shows; a refusal that late is a
  toast.

**A project's Members & access**

- "Unarchive project" brings an archived project back (the desktop's last wording; the
  prototype has no way back).
- Names in the add menu keep their place in either direction.
- Each person's initials and name stay on one line, as on Members.
- Offline, every control is off and says why.
- After Remove, the keyboard goes to the next row's Remove, or the one before, or the add row.
- The role picked in the add row stays after adding (desktop), so a second person gets it too.
- In the project's header, the tabs and New work item stay together at the end of the line.

**Audit log and Account**

- The log shows the full time on hover. A page that didn't come says why, with Try again.
- The current session says "This browser" (desktop: "This app").
- Offline, Save, Change password and Sign out are off (desktop: only Save).
- The sessions table has no header row (as the prototype).
- Account opens from a person icon at the bottom of the sidebar.

**Cmd-K, menus and keys**

- New: Invite People (Shift+I), Members (G then M), Invites (G then I), Audit Log (G then L),
  Members & Access (4, after the tabs' 1 to 3) and Account (G then U). The desktop used Cmd
  with numbers, which the browser keeps.
- Invite People, Members, Invites and the audit log are offered to the owner and admins only,
  like their screens; Members & Access to anyone who can see the project.
- Invite People opens its dialog offline too; only making the link waits for the connection.

## Not verified

- **Firefox and WebKit** (Safari's engine) aren't available here. CI runs every browser test in
  them too, but GitHub Actions has been off since 2026-12-06.
- **A Mac**: Safari, and the keys with a Mac keyboard. Safari doesn't focus a button when it is
  clicked; the dialogs give the keyboard back to the button that opened them anyway, which the
  tests check by emulating that in Chromium only.
- **Screen readers** weren't run; names, roles and focus are checked by the browser tests only.
- **Copy** was checked with and without the browser's clipboard access in Chromium; other
  browsers' permission prompts weren't.

## Choices made

- **Keys** as above: single keys and G sequences, since the browser keeps Cmd with numbers.
- **The audit log's names are isolated**, so Arabic and English mix safely in one sentence.
- **A guest's view is checked on the server too**, not only on the page.

## Still waiting on you

- Three defaults from the prototype, built in M4 and M5 and coming back in W3 and W4: guests
  have no workspace pages; guests can message only people they can see; members can make public
  and private channels.

## Next: W3

Chat on the web: channels, direct messages, Markdown, unread and mentions, presence, search (M4).
