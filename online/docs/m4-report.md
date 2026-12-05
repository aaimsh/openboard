# M4 report: chat

Date: 2026-12-05. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

M4 is done on Linux. The app has the prototype's chat: public and private channels, one channel
per project that follows the project's access, and direct messages. Messages are Markdown with
mentions of people and work items, and their authors can edit and delete them. The sidebar shows
unread counts and red @ counts, an open channel puts what's new under a "New" line, people have a
green dot while they're online, and "… is typing…" shows above the composer. Cmd-K finds channels,
people and messages. A work item's sheet lists the messages and notes that mention it, and `@`
works in its notes. The demo workspace has the prototype's chat. Screens, wording and behaviour
follow the prototype; the differences are listed below.

Tests: 270 pass in CI's `server` job (206 at M3) and 119 in the app (89 at M3), plus the
end-to-end guest flow (CI job `e2e`) and 21 screenshot tests run with `--ignored` (15 at M3).
`cargo fmt`, `clippy -D warnings` and the text-wrapper check are clean. CI is green on Linux,
macOS and Windows for the M4 commits. The Windows job runs the same tests, but nobody has looked
at Windows screens, as you asked.

The exit check, **a guest cannot see or find other channels**, was checked three ways:

- **On the server.** `a_guest_sees_and_finds_only_their_projects_channels_and_their_own_conversations`
  (`ob-server/tests/chat.rs`): a guest on one project gets that project's channel and nothing else.
  A public channel, a private one, a direct message between two others and another project's
  channel all answer 404 when the guest opens, reads, posts in or joins them. A word posted in
  all of them is found only in the guest's own project channel, no event from the others reaches
  the guest, and the guest can start a direct message only with people they can see. The live
  tests show the same for presence and typing: guests hear only of people they can see
  (`people_are_online_while_connected_and_guests_hear_only_of_people_they_can_see`), and typing
  reaches only people who can read the channel
  (`typing_reaches_only_people_who_can_see_the_channel_and_only_from_people_who_can`). Who can see
  a channel is one rule (`ob_shared::access::channel_visible`) with a SQL twin, and a test checks
  that they agree on every combination.
- **In the app.** `a_guest_sees_and_finds_only_their_projects_channel_and_makes_no_channels`
  (`ob-app/tests/chat_screens.rs`): the guest's sidebar has their project's channel and no other,
  Cmd-K finds no other channel or message, New Channel isn't offered (its shortcut says "Guests
  can't create channels."), and a link to another channel shows "not found" without asking the
  server for anything.
- **By hand**, with the real app in two windows on one Linux desktop, against `try.sh`'s server and
  demo workspace (`docs/m4/run-*.png`):
  1. In Maya Chen's window, #general showed the unread messages under the "New" line, Lina's
     question to Maya highlighted, and WEB-14 with its Arabic title. Typing `@Li` offered Lina
     Saleh and matching work items (`run-1`), and the message went out with Lina as a mention
     (`run-2`).
  2. In a second window, Rami Kassem, a guest, had only #web and two direct messages in the
     sidebar (`run-3`). Cmd-K found nothing for `general` (`run-4`). `about`, which is also in a
     #general message, found work items from Personal Website and messages from #web and Rami's
     direct messages, but not the one in #general (`run-5`).
  3. Maya mentioned Rami in #web: the message showed in Rami's window at once, highlighted, under
     the "New" line (`run-6`). Opened in Rami's window, WEB-14's sheet listed one mention, in #web,
     with "Only places you can see are listed." Lina's mention of it in #general isn't shown to
     Rami (`run-7`).
  4. While Rami typed, Maya's window showed "Rami Kassem is typing…" and a green dot next to Rami
     (`run-8`). Maya edited the message: Rami's window showed the new text, "(edited)", and the
     mention still highlighted (`run-9`).
  5. Maya picked Lina with `@` in a work item's notes and pressed Escape: the notes were saved
     with the mention, shown by name in the editor and in History (`run-10`).

## What the tests, the screenshots and trying it by hand found

Each was fixed with a test written first, which failed before the fix.

The screen tests found:

- **Shift+Return sent the message** instead of starting a new line (the text field sends "Enter"
  after it has put in the new line).
- **Typing went nowhere** in a field that had just opened (a dialog's first field): the window took
  the keys back before the field was drawn.
- **A message too long for the server lost its text**: the composer emptied before the server
  refused it. It's now refused in the app, and the composer keeps it.
- **After an error, a dialog's field didn't take the keys back**, so you had to click it.

The screenshots and the hand run found:

- **A work item's notes showed mentions as stored**, `@[Lina Saleh](user:…)`, while editing. The
  editor now shows people by name, as a message being edited does, and saves them as mentions.
  History showed them as stored too; it now shows names.
- **Closing a work item lost what was typed and not yet saved** (with Close, Escape or by opening
  another item). This was there since M2: a field saved only when it was left, and closing didn't
  leave it first. Closing now saves the title, notes and due date; a due date that can't be read
  isn't sent, and a message says so.
- **Text you had just typed could be put back to the stored text** before it was saved, when the
  app redrew the field as you left it. Each field now remembers what it last showed or saved; a
  field that differs holds your edit, which is saved and never overwritten.
- **Of two people with the same name, the wrong one could be mentioned**: picking the first again
  after the second didn't count as the newer pick. The last one picked now wins, in messages and
  in notes.

## What was built

| Part | Where | Tests |
|---|---|---|
| Channels (public, private, one per project), direct messages, messages, mentions, read marks, message search | `ob-server`: `migrations/0009_chat.sql`, `0010_message_events.sql`, `service/chat.rs`, `service/search.rs`; `ob-shared`: `access.rs`, `chat.rs` | 15 in `tests/chat.rs`; unit tests in `access.rs` and `chat.rs` |
| Who is online and who is typing, sent only to people who can see them | `ob-server/src/realtime/` | 2 in `tests/live.rs` |
| Chat in the client's copy: threads, unread counts, presence, typing, the `@` suggestions | `ob-shared/src/replica.rs`; `ob-client`: `chat.rs`, `store.rs`, `ops.rs` | 23 in `src/tests/chat_tests.rs`; `two_apps_chat` in `ob-server/tests/client.rs` |
| Channel view, composer and its `@` list, edit and delete, New Channel, New Direct Message, Channel Members, Edit Channel, the sidebar, Cmd-K, a work item's "Mentioned in" and `@` in its notes | `ob-app`: `views/chat.rs`, `chat_sheets.rs`, `sidebar.rs`, `palette.rs`, `task_sheet.rs`, `text/markdown.rs` | 23 in `tests/chat_screens.rs` |
| The prototype's chat in the demo workspace | `ob-sdk/src/demo.rs` | `the_demo_workspace_has_the_prototypes_chat` in `ob-server/tests/demo.rs` |
| Screenshots | `docs/m4/m4-*-linux.png` | `tests/screen_shots.rs` (also run on macOS in CI) |

The join screen now says a guest will see "these projects, their channels and the people on them".
`docs/try.md` has a "What to try (M4)" list for your Mac.

## Where it differs from the prototype

- **Posting reads what came before.** When you post, everything above your message counts as read.
  So a few of the demo's unread counts differ from the prototype's table, where it left messages
  unread before a person's own reply: Maya's #web and Maya's direct message with Omar have
  nothing unread, for example.
- **Private channels can be changed.** The prototype only lists a private channel's members. The
  app adds people, lets you leave, and lets the channel's maker, the owner and admins take people
  out. Channels can be renamed and their topic changed (Edit Channel). Both are in a Channel menu:
  Channel Members (Cmd-Shift-U) and Edit Channel (Cmd-Shift-R).
- **Cmd-K finds messages.** The prototype's Cmd-K has no messages; the plan's M4 search does, so
  they show as a Messages group.
- **An archived project's channel** is read-only, as in the prototype, and its messages can't be
  edited or deleted either (the prototype still offered that).
- **Work item chips have no kind icon** (the prototype's have one): the text system draws them as
  styled text, which can't hold an icon. They show the id, the title, and "done" when done.
- **The composer says "@ mentions people and work items"**: pages come in M5. Until then the demo
  writes the prototype's page mentions as plain titles.
- **New Channel greys out the member list** while Public is picked, since public channels have no
  member list.
- **A message keeps spaces at its start** (Markdown can need them, for example for indented code);
  the prototype trims both ends. Both drop them at the end.
- **Times in the demo** are when the demo was made, so every message is a few minutes old; the
  prototype spreads them from 5 minutes to a day and a half ago. No one shows as online until
  they open a window.

## Decided where the prototype is silent

- What was said in a channel before you could see it (added to a private channel, put on a
  project) isn't unread for you.
- Mentions of people are kept with the person's id and shown by name everywhere, editors included.
  Work items are mentioned by id (`@WEB-14`), as the prototype writes them, so if a project's key
  ever changes, older mentions of its items no longer point at them.
- Only `http`, `https` and `mailto` links open; links to anything else show as plain text. A
  mention keeps its place inside an Arabic sentence.
- An edit or a deletion takes the old text out of the server's event log too (migration 0010), so
  apps catching up later never receive it.

## Not verified

- **macOS**: the screen tests, the M4 screenshots and `try.sh` pass in CI on a Mac; the two-window
  hand run was on Linux only. Please try it on your Mac with `try.sh` (the M4 list in
  `docs/try.md`, with a second window for Rami: `online/scripts/try.sh open rami`). If you send the
  Mac screenshots (artifact `rtl-macOS`), I'll check them.
- **Saving when you leave a field, by hand**: on this Linux desktop (no window manager) the app
  never counts as the active window, so it isn't told when a field is left. The hand run checked
  saving on Escape and Close; the tests make their window active and check leaving too. A Mac
  window is active as usual, so leaving a field should save there, but I haven't seen it.
- **Large channels**: messages load a page at a time and earlier ones on request; nothing has been
  tried with thousands of messages.
- **Windows**: not checked by eye, as you asked.

## Next, and still waiting on you

M5 (docs) is next: the page tree, viewer, editor with autosave, one editor at a time, live view
and revisions. Two of the three prototype defaults are now built: guests can message only people
they can see, and members can make public and private channels. The third, guests don't see
workspace pages, decides what guests get in M5. Say if any of them should change.
