# W3 report: M4's chat on the web

Date: 2026-12-10. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W3 is done and was checked here in Chromium. The web app now has M4's chat with the prototype's
look: the sidebar's channels and direct messages with unread and @ counts and who is online, a
channel's page with Markdown messages and mention chips, the New line, editing and deleting
one's own messages, `@` suggestions, who is typing, New channel, New message, a private
channel's members, Edit channel, Cmd-K finding channels, people and messages, a work item's
"Mentioned in" and `@` in its notes.

M4's exit check passes in the browser and against the server: a guest sees and finds only their
project's channel and their own conversations, and nothing from other channels reaches their
page (details below). A channel of 10,000 messages scrolls at the display's frame rate.

Tests: 406 unit tests and 111 browser tests pass (plus the setup that makes their workspace): 108
in the last full run, and the 3 new tests that failed there, once fixed (see "How it was
checked"). `svelte-check`, both `tsc` checks and the size budget are clean: the first load is
76.6 KB of script, 5.4 KB of styles and 18.7 KB of fonts, compressed (limits 100, 25 and 50);
chat's code loads when chat is first opened. Of 401 faults planted on purpose, the tests caught
398; the other 3 change nothing that can show. Firefox, WebKit (Safari's engine), a Mac and CI
have not run (see "Not verified").

## What was built

| Step | What | Commit |
|---|---|---|
| 3.1 | Chat in the client state: channel names, topics, message text and mentions as stored and as the composer shows them; the sidebar's channels and direct messages, who is in them and who may post, rename, let people in and take them out; unread and @ counts; a channel's messages a page at a time, kept current by events; who is online and typing; the changes (post, edit, delete, read, new channel, rename, direct message, add and remove people) shown at once and refused before sending where the server would refuse; what `@` offers. The Rust tests, ported, and cases the Rust code writes | `5efcaa3` |
| 3.2 | Chat in the live session: pages of messages fetched in the same queue as the live connection's frames, so pages and events meet without gaps; who is online and typing; "typing" sent at most every 3 s; pages asked for again after a reload or a lost connection | `e4ffdcb` |
| 3.3 | The sidebar's Channels and Direct messages; a channel's page at `/w/<workspace>/c/<channel>`: header, Markdown messages with mention chips, the New line, edited and deleted messages, earlier pages as you scroll up, the composer, read marks; drawn a screen at a time | `ee7cfe6` |
| 3.4 | `@` suggestions in the composer, editing and deleting one's own messages, who is typing, who is online | `23a966d` |
| 3.5 | New channel, New message, a private channel's members (add, leave, take out), Edit channel, and a Channel menu and keys for them | `71ae3ed` |
| 3.6 | Cmd-K finds channels, people and messages (the server's search); a work item's "Mentioned in"; `@` in its notes | `b1ddf0a` |
| 3.7 | M4's exit check in the browser; the 10,000-message channel; Arabic on the chat screens; screenshots; this report | the commit with this report |

## M4's exit check: a guest sees only their own

`web/tests/e2e/guest.spec.ts` has a new test, with the owner, a member and a guest in their own
browsers. The guest is on one project; the workspace also has a public channel, a private one,
another project's channel, a private project's channel and a direct message between the owner
and the member, and a message in one of those mentions the guest's own work item.

1. The guest's sidebar lists their project's channel alone and no direct messages. New channel
   isn't offered, and its key does nothing.
2. Cmd-K finds none of the other channels and not the member (they share no project). A search
   for a word said everywhere finds only the message in their own channel.
3. New message lists only the people they can see.
4. Each other channel's address says Not found, and the page asks the server nothing about it.
5. While the others type and post everywhere, the guest's live connection brings nothing from
   the other channels and nothing about the member: no messages, no typing, no presence. Their
   own channel's messages and typing do arrive.
6. Asked directly with the guest's sign-in, the server agrees: their snapshot and channel list
   have their channel alone, and the member isn't in their people; the other channels' messages
   and members, posting there and joining answer "not found"; search finds only their channel's
   message; a direct message with the member is refused.
7. Their work item's "Mentioned in" lists their own channel only.

The server's own test of the same rule (`crates/ob-server/tests/chat.rs`, since M4) still passes,
and the hand run shows it too (`docs/w3/w3-guest.png`, `w3-guest-cmd-k.png`): Rami sees `#web`
and his two direct messages, and Cmd-K finds nothing for "general".

## A channel of 10,000 messages

Measured by `web/tests/e2e/speed.spec.ts` in headless Chromium here, against a debug build of
the server, on a channel of 10,000 messages that four people post through the API (lists, code,
Arabic, mentions of people and work items, several paragraphs). Messages are drawn a screen at a
time (virtua): scrolling through it, at most 19 were in the page at once.

| Target | Measured here |
|---|---|
| Scrolled through as fast as a wheel or trackpad flings it (240 px a frame) and as a scroll bar dragged (1,200 px a frame), it keeps the display's frame rate | 800 frames at each speed, 16.7 ms apart (60 a second), none late, in the last full run. In the run before, one pass at 1,200 px a frame had one frame of 33 ms; done again, it had none |
| Scrolled from its end up to its start, its 199 earlier pages coming in as the top nears | 7.9 to 9.6 s, and no long frame: the longest 16.8 to 33.4 ms (browsers count 50 ms as long) |
| Opening it from Home, until its newest messages are drawn | 77 to 114 ms the first time, when chat's code and Markdown load too; then 18 to 33 ms |

These are from the speed test run on its own and from the whole suite. The W1 targets still hold
in the full run: a change someone else makes shows in 11 to 23 ms, the board of 1,000 work items
draws in 50 to 63 ms, and dragging on it misses no frame.

## Arabic

`web/tests/e2e/arabic.spec.ts` has a new test for chat, signed in as someone with an Arabic name,
with an Arabic and an English colleague: an Arabic project with an Arabic work item, channels
named and described in Arabic beside an English one, a private channel and direct messages. It
checks, by measuring the page, the sidebar, a channel's header and topic, messages in either
language and mixed, who wrote them, who is typing, the composer, the `@` list, New message, New
channel, the members dialog, Edit channel, Cmd-K's channels, people and messages, and "Mentioned
in": Arabic names and titles read right to left and start in the same column as English ones, an
Arabic message runs from the right, a sentence mixing both keeps its order, and fields write
right to left.

It found one fault, now fixed: in a work item's "Mentioned in", an Arabic channel's name started
at the right edge, far from the English ones. Those rows now line up as Cmd-K's do.

## How it was checked

- **Rules first.** Each rule has a unit test seen failing before its code: the Rust client's chat
  tests, ported; cases the Rust code writes (`web/tests/spec/chat.json`), which the port must
  answer alike; the session with a fake server; the channel page's, the picker's, the dialogs'
  and Cmd-K's rules.
- **Against the server without a page**: people's sessions run under Node (`chat-session.spec.ts`)
  and check that pages and events meet without gaps, catching up after going offline, and
  presence and typing from one person to another.
- **Browser tests in Chromium** against a real server on a new database: the channel page in two
  browsers (presence, typing, posting, editing, deleting, a 230-message channel scrolled both
  ways), the dialogs, Cmd-K, "Mentioned in", notes, the guest, Arabic and the long channel. They
  also fail on any console error or Content-Security-Policy violation.
- **The full run** of the browser tests failed 3 of the new ones, which passed alone: the whole
  run shares one workspace, and they made a person another test had already made, posted a
  greeting another test searches for, and looked up a field by a word in another test's person's
  name. They now use their own, and pass re-run with those tests.
- **Planted faults.** For every step, a script changed the code in one place at a time and ran
  the tests that should notice: 3.1 119, 3.2 32, 3.3 58, 3.4 52, 3.5 54, 3.6 59, and in 3.7 27
  (2 for the long channel, 12 for the guest, 10 of them in the server, and 13 for Arabic). The
  tests caught 398. The other 3 change nothing that can show: a link's label that would span
  lines, which never happens since mentions are read a line at a time (3.1); a caret already at
  the end of the edit box in Chromium (3.4); and the page asking the server for a channel it
  doesn't have, which its store never does (3.7; that guard has a unit test of its own). Redrawing
  a long channel's rows that didn't change is caught by a unit test, not by the speed test, which
  stays fast enough either way here. Some were caught only after a test was made stronger:
  - several on the channel page (3.3), and one that was dead code, now removed;
  - in Cmd-K (3.6): searching while offline (the test never paused long enough for a search to
    start), and where the keyboard goes after choosing a channel or a message (Cmd-K giving it
    back to what had it before hid the fault); one line in the notes' `@` list did nothing and is
    gone.
- **By hand**, on a fresh demo workspace in Chromium: the screens in `docs/w3/` (a channel in
  light and dark, the `@` list, someone typing, a guest's page and Cmd-K, New channel, New
  message, a private channel's members, Edit channel, Cmd-K's messages, a work item's "Mentioned
  in" and `@` in its notes, and an Arabic guest's direct message). It found one fault, now fixed:
  the composer said "@ mentions people, work items and pages" while `@` doesn't offer pages yet.

## Differences from the prototype

Where the prototype draws nothing (the dialogs' details, the menus, Edit channel), M4's desktop
app was followed. These differ from the prototype, or from M4:

**The sidebar and a channel's page**

- The top of a channel always has one line: "Show earlier messages" (or "Loading…") while there
  are earlier ones, then "This is the start of #name." or "This is the start of your messages
  with Name.", so nothing moves when the last page comes. Earlier pages also come by themselves
  as you scroll near the top.
- The New line waits until the messages before the first new one are here (M4 put it at the top
  of a partial page and moved it as pages came).
- The list keeps to its end only while you are at the end; scrolled up, it stays where you are.
- A draft stays with its channel while the app is open (M4 lost it).
- A message keeps the spaces at its start, which Markdown can need (as M4); the prototype trims
  both ends.
- The composer says "@ mentions people and work items" until pages come in W4 (the prototype
  adds "and pages"). It gets the keyboard back when the connection returns, if nothing else
  took it.
- Unread counts are read out as "3 unread" or "1 unread mentioning you".
- A mention doesn't decide which way its paragraph runs, and `user:` or `doc:` links written
  without `@` show as text.
- The prototype's rule for the sidebar's footer also matched the chips that mention you, which
  made them blocks; it no longer does.

**The composer, editing, who is typing**

- A message's edit and delete buttons also show when the keyboard is on the message, not only
  under the mouse.
- The `@` list always opens above the composer, and its work items' titles line up as Cmd-K's do.
- A draft keeps the names picked from the `@` list; a name typed by hand stays text. The edit box
  has no `@` list (as the prototype and M4).
- "Is typing" stays on one line, ending with "…" when long.
- While offline, Members shows everyone as away (as M4).

**New channel, New message, members, Edit channel**

- Keys: N then C (New Channel…), N then M (New Direct Message…), Shift+U (Channel Members…),
  Shift+R (Edit Channel…), and a Channel menu between View and Account. M4 used Cmd-Shift with
  C, M, U and R, which browsers keep. Single keys wait while the composer has the keyboard.
- New message and a channel's members open offline: a direct message that exists opens, while
  starting one, adding, removing and leaving are off and say why.
- New channel's people are off while Public is picked (M4); only people still active are sent.
- A field's error takes the keyboard and goes as soon as anything in the form changes. Edit
  channel with nothing changed sends nothing.
- Empty lists say so: "No one to message yet." and "Everyone is in it already."
- After a channel is made or chosen, the composer has the keyboard. A refused new channel or
  direct message goes back to where you were (M4 went Home after a refused direct message). If
  the other person starts the same direct message at the same moment, theirs opens.
- A dialog closes when what it is about goes: its channel, the right to change it, or, for New
  channel, the right to make channels (someone made a guest while it is open).
- A channel's header has M4's Edit button for those who may change it, off while offline; a
  private channel's also has the prototype's members button, with the count.
- A guest's New channel key does nothing (M4 said "Guests can't create channels.").

**Cmd-K, "Mentioned in" and notes**

- Channels are found by their names as rows show them (`#name`), direct messages by the other
  person's name. A person without a direct message yet waits for the connection: offline,
  choosing them says so and Cmd-K stays open.
- A found message opens its channel at its end (as M4), and its line shows mentions as chips say
  them, with today's names and hidden items hidden (M4 showed the names as written).
- Messages are searched once typing pauses for 150 ms, from two characters (M4 asked on every
  key). Cmd-K's placeholder leaves pages out until W4.
- A work item's notes open the `@` list under the field (the composer's opens above).
- "Mentioned in" says "Only places you can see are listed." and its rows line up as Cmd-K's do.

## Not verified

- **Firefox and WebKit** (Safari's engine) aren't available here. CI runs every browser test in
  them too, the long channel included, but GitHub Actions has been off since 2026-12-06.
- **A Mac**: Safari, a trackpad on a long channel, and the keys with a Mac keyboard.
- **The speed numbers** come from headless Chromium in a Linux container, at 60 frames a second,
  with a debug build of the server. A 120 Hz display, a slower machine and the other browsers
  weren't tried.
- **Screen readers** weren't run; names, roles and focus (the `@` list's chosen option included)
  are checked by the browser tests only.
- **Many people at once**: presence and typing were tried with up to four browsers.

## Choices made

- **A long channel is drawn a screen at a time** (virtua), and the page keeps to its end itself.
- **Pages and events meet without gaps**: the page asks for messages in the same queue as the
  live connection's frames, so no event is missed or applied twice.
- **Chat's code loads when chat is first opened**: the channel page (7.8 KB, with Markdown's
  36.8 KB, which notes share) and the dialogs (2.7 KB), compressed as the first load is counted.
  The first load grew from 66.6 KB to 76.6 KB of script: the chat state and rules that the
  sidebar, the live session, Cmd-K and the work item sheet use.
- **Names are isolated** in "is typing", Cmd-K's lines and the dialogs, so Arabic and English mix
  safely in one line.
- **A guest's view is checked on the server too**, not only on the page.

## Still waiting on you

- Three defaults from the prototype: guests can message only people they can see, and members
  can make public and private channels (both built, in M4 and now on the web); guests have no
  workspace pages, which decides what guests get in W4. Say if any of them should change.

## Next: W4

Docs on the web: the page tree, the editor with autosave, one editor at a time, the live view,
history and conflicts (M5).
