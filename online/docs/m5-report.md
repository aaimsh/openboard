# M5 report: docs

Date: 2026-12-05. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

M5 is done on Linux. The app has the prototype's pages: the workspace's pages as a tree in the
sidebar and each project's pages on its Docs tab, a page with its Markdown editor beside the
formatted text, autosave, one editor at a time while everyone else sees the text as it is typed,
History with Restore, a dialog when two saves cross, `@` page mentions shown as chips, and a
"Mentioned in" list on each page. Cmd-K finds pages, in Arabic too. Pages can also be moved under
another page, archived and restored, which the prototype doesn't show. The demo workspace has the
prototype's nine pages. Screens, wording and behaviour follow the prototype; the differences are
listed below.

Tests: 319 pass in CI's `server` job (270 at M4) and 148 in the app (119 at M4), plus the
end-to-end guest flow (CI job `e2e`) and 29 screenshot tests run with `--ignored` (21 at M4).
`cargo fmt`, `clippy -D warnings` and the text-wrapper check are clean. CI is green on Linux,
macOS and Windows for the M5 commits. The Windows job runs the same tests, but nobody has looked
at Windows screens, as you asked.

The exit check, **a second client sees typing within 2 s, and a forced conflict keeps both
texts**, was checked three ways:

- **Two apps and a real server.** `two_apps_edit_a_page` (`ob-server/tests/client.rs`) runs two
  of the app's client stores against a server over its WebSocket. The owner types an Arabic line:
  the second person's app shows it, with who is typing, in under 2 s (the test measures it), and
  can't start editing meanwhile. After the pause it is saved, and reaches the second app as the
  page's text. Then the conflict: the second person goes offline and types while the owner saves
  a rewrite. Back online, their save is refused as a conflict and nothing changes on the server;
  they keep both, the owner's text first and theirs below it, and the owner's app shows both.
- **In the app.** `tests/docs_screens.rs`: while someone else types, the page shows their text
  live with the "… is editing" line and no editor; the conflict dialog keeps both texts (or
  theirs, if picked), and closing it with Escape keeps both.
- **By hand**, with the real app in two windows on one Linux desktop, against `try.sh`'s server
  and demo workspace (`docs/m5/run-*.png`):
  1. Maya typed in Team handbook. Lina's window showed the text as it was typed, with "Maya Chen
     is editing. You see their changes live; you can edit when they stop (29 s)." and no editor.
     The screenshot, taken 1.6 s after the last key, already had it (`run-1`).
  2. 30 s after Maya stopped, her window said "You stopped typing for 30 s, so your edit lease
     was released." and Lina's "The edit lease expired. You can edit this page now." (`run-2`).
  3. Lina opened History: who saved each version and when. Restore put version 4 back as
     version 7, in both windows, with "Restored as a new version. Nothing is lost: the current
     text stays in history." (`run-3`).
  4. In #general, Lina typed `@How`: the page was offered (`run-4`). The message showed it as a
     chip, and the page in Maya's window listed the message under "Mentioned in" at once
     (`run-5`).
  5. The Arabic page reads right to left in its title, the editor and the page, while its English
     paragraph and code read left to right. Cmd-K found it with `الكتابة` (`run-6`).
  6. While Lina typed in Release checklist, Maya's OpenBoard App Docs tab said "Lina Saleh is
     editing" on that row (`run-7`). After Lina's save, Maya's page showed "v9" and the line
     saying Lina is editing (`run-8`).
  7. New Page (Cmd-Option-N) made "Untitled" with its title selected; Move put it under Release
     checklist; Archive made it read-only with Restore at hand, and Restore brought it back
     (`run-9`).
  8. In a window for Rami, a guest, the sidebar said "Workspace pages are for members. Your
     project pages are in each project." Personal Website's Docs tab listed its two pages, and the
     Arabic draft opened (`run-10`). Cmd-K found nothing for `handbook` (`run-11`).

  A conflict can't be made by hand with two online windows, since only one person can type in a
  page at a time; the tests make one by taking an app offline.

## What the tests, the screenshots and trying it by hand found

Each was fixed with a test written first, which failed before the fix.

The server and screen tests found:

- **The live line about who holds a page could arrive before the change that freed it.** When a
  page was archived while someone typed in it, the "nobody is editing" note could reach the other
  apps before the archive itself. The note now waits until the change is sent.
- **A page archived while someone typed in it lost what they had typed since the last save.** The
  text is now saved before the archive goes out, and the editor only shows on pages that can be
  edited.

The screenshots found:

- **Markdown tables showed as rows of `|` characters**, in pages and also in work item notes and
  messages since M2. They are now tables like the prototype's: a line under each row, the header
  small and grey, each cell in its own direction, and columns from the right in an Arabic table.
- **An Arabic title floated in the middle of the page's header** while editing. The title is now
  a visible field while editing, with an Arabic title at its right edge.
- **The name in "… is editing" wasn't bold**, and "Mentioned in" showed channels as `# #general`.

The hand run found:

- **A narrow window cut the page's title** ("Team handboo"). The title now keeps the room it
  needs, and the buttons go to a second row.
- **Long messages at the bottom of the window were cut** ("… so your edit lease w…"). They now
  wrap, at most 420 wide as in the prototype. This was there since M2, with shorter messages.
- **Archive was offered while someone else was typing in the page**, which would turn it
  read-only under them. Like Edit, it now waits until they stop.
- **Return in a page's title stayed in the title.** It now moves on to the text.
- **Someone else's save showed as yours**: after Lina restored a version, Maya's window said
  "Saved · v7". It now says "v7" until you save again.

## What was built

| Part | Where | Tests |
|---|---|---|
| Pages: who sees and edits them, the tree, archive, delete (API only), saves with conflicts, revisions and restore, search, mentions | `ob-server`: `migrations/0011_docs.sql`, `service/docs.rs`, `service/search.rs`; `ob-shared`: `access.rs` (`doc_level` and its SQL twin), `docs.rs` | 13 in `tests/docs.rs`; unit tests in `ob-shared` |
| One editor at a time and live text: the lease, frames, who is editing | `ob-server/src/realtime/` | 5 page tests in `tests/live.rs` |
| Pages in the client's copy: typing goes out at most every 250 ms, saves 700 ms after the last key, one save at a time, conflicts, lease ended | `ob-client/src/docs.rs` | 19 in `src/tests/docs_tests.rs`; `two_apps_edit_a_page` |
| The sidebar's Docs, a project's Docs tab, the page with its editor and preview, History, the conflict dialog, Move, archive and restore, `@` pages in messages, notes and pages, page chips, "Mentioned in", Cmd-K pages and page commands, Markdown tables | `ob-app`: `views/docs.rs`, `sidebar.rs`, `shell.rs`, `chat.rs`, `palette.rs`, `task_sheet.rs`, `text/markdown.rs`, `text/markdown_view.rs` | 14 in `tests/docs_screens.rs`; tables in `tests/rtl_display.rs` |
| The prototype's pages in the demo workspace | `ob-sdk/src/demo.rs` | `the_demo_workspace_has_the_prototypes_pages` in `ob-server/tests/demo.rs`; CI's `try` job checks the pages each person sees and the Arabic search |
| Screenshots | `docs/m5/m5-*-linux.png` (8), `docs/m5/run-*.png` (11) | `tests/screen_shots.rs` (also run on macOS in CI) |

The page menu has Edit or View Page (Cmd-Shift-E), Page History (Cmd-Shift-H), Move Page
(Cmd-Option-M) and Archive or Restore Page (Cmd-Option-A); New Page is Cmd-Option-N. Each is in
Cmd-K too. `docs/try.md` has a "What to try (M5)" list for your Mac.

## Where it differs from the prototype

- **Docs is a project's second tab** (Cmd-Option-2), and Archive, Labels and modules, and Members
  & access move to Cmd-Option-3 to 5. The prototype has Overview between Board and Docs; Overview
  comes in M6, and Docs will follow it then.
- **New Page makes "Untitled" with empty text** and opens it to edit with the title selected; the
  prototype puts "# Untitled" in the text as well.
- **The title is a field while editing**, so a page can be renamed. The prototype's title is fixed.
- **Move, Archive and Restore are added** (the prototype has neither). Move picks where a page
  goes, under a page of the same place or at its top. Archived pages are grey at the end of the
  sidebar's Docs and the Docs tab, read-only, with Restore on the page. The app doesn't delete
  pages; the API can, for an archived page with nothing under it.
- **The editor says "Write in Markdown. @ mentions people, work items and pages."** while empty;
  the prototype's editor has no placeholder.
- **The demo's Team handbook is at version 2** (the prototype says v3), and no one holds Release
  checklist when the demo starts: the prototype shows Lina editing it, but a lease needs a window
  that is typing.

## Decided where the prototype is silent

- Workspace pages are for the owner, admins and members; guests see only the pages of their
  projects, with the project's access (viewers read, editors and managers edit). This is the
  third default from the plan.
- One person's saves within 5 minutes are one History entry. A restore always gets its own entry
  ("Restored by …") and is never folded into.
- A page's text is at most 256 KiB, and a title is one line.
- Leaving a page saves what was typed at once, then lets the page go for others.
- Someone who loses access to a page while holding it holds nothing from then on.
- Cmd-K finds pages by title first, then by text, including the pages of archived projects (as
  the prototype does), but not archived pages.
- A page mention is kept with the page's id and shown by the page's current title; a page the
  reader can't see shows as "@Hidden page".

## Not verified, and known limits

- **macOS**: the screen tests, the M5 screenshots and `try.sh` (with its page checks) pass in CI
  on a Mac; the two-window hand run was on Linux only. Please try it on your Mac with `try.sh`
  (the M5 list in `docs/try.md`, with a second window for Lina:
  `online/scripts/try.sh open lina`). If you send the Mac screenshots (artifact `rtl-macOS`),
  I'll check them.
- **A list item that starts with `[x]` before Arabic** (`- [x] كتابة`) reads left to right in the
  editor, because the system's text shaper takes the line's direction from the `x`. The page next
  to it shows it right. Fixing it needs a direction hint to each system's shaper (macOS, Windows,
  Linux).
- **Italic shows upright**: the bundled font (IBM Plex Sans Arabic) has no italic. This has been
  so since M2; the demo's "*Team handbook › Onboarding*" shows it.
- **Typing in the last 0.7 s before quitting or signing out can be lost**: neither waits for the
  save. Leaving the page saves at once. I'd make quitting and Sign out wait for the save in M7,
  with the rest of the app's shipping work.
- **One person in two windows**: the lease is per person, so two windows of the same person can
  both type in a page.
- **"… is editing" can stay up to 30 s** after the editor lost access to the page without typing
  again.
- **Windows**: not checked by eye, as you asked.

## Next, and still waiting on you

M6 (the Mac app's extras) is next: list view, Overview stats, pins, project themes, the icon
picker, display options, managing projects, settings and import from the app. All three prototype
defaults are now built: guests see no workspace pages, guests message only people they can see,
and members can make public and private channels. The differences listed in this report and in
the M3 and M4 reports stay as they are unless you say otherwise.
