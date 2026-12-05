//! The chat screens, driven like a person would on a real window: the sidebar's channels and
//! direct messages, a channel's messages and composer, the channel dialogs, the command bar's
//! channels, people and messages, and where a work item is mentioned.
mod common;

use common::screen::*;
use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AppContext as _, point, px};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::views::actions::COMMANDS;
use ob_app::views::chat::Picker;
use ob_app::views::palette::{self, Item};
use ob_client::calls::Call;
use ob_client::chat::Suggestion;
use ob_client::fixtures::*;
use ob_client::ops::{NewChannel, Op};
use ob_client::store::Update;
use ob_shared::chat::person_mention;
use ob_shared::model::{ChannelKind, WorkspaceRole};
use ob_shared::records::{MessageRecord, Snapshot};
use ob_shared::wire::Live;
use serde_json::json;

/// `channel`'s read state: read up to `last_read` of `newest`, the unread ones at `mentions`
/// mentioning this person.
fn unread(snap: &mut Snapshot, channel: u128, last_read: i64, newest: i64, mentions: Vec<i64>) {
    let r = snap.reads.get_mut(&uid(channel)).expect("a channel here");
    r.last_read_seq = last_read;
    r.newest_seq = newest;
    r.unread = newest - last_read;
    r.mentions = mentions;
}

/// Messages `seqs` of `channel`: odd ones by the member, even ones by the owner.
fn messages(channel: u128, seqs: std::ops::RangeInclusive<i64>) -> Vec<MessageRecord> {
    seqs.map(|n| message(channel, n, if n % 2 == 0 { OWNER } else { MEMBER }, &format!("message {n}"))).collect()
}

fn composer(s: &mut Screen) -> String {
    s.shell.read_with(&s.cx, |sh, cx| {
        sh.chat.as_ref().expect("a channel is open").read(cx).composer.read(cx).value().to_string()
    })
}

fn picker(s: &mut Screen) -> Option<Picker> {
    s.shell.read_with(&s.cx, |sh, cx| sh.chat.as_ref().expect("a channel is open").read(cx).picker.clone())
}

fn top(s: &mut Screen, target: &str) -> f32 {
    let t = target.to_string();
    s.cx.update_window(s.window, move |_, w, _| f32::from(w.find(eid(&t)).bounds().origin.y)).unwrap()
}

fn command_names(items: &[Item]) -> Vec<&'static str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Command(n) => Some(COMMANDS[*n].name),
            _ => None,
        })
        .collect()
}

#[test]
fn the_sidebar_lists_channels_then_direct_messages_with_unread_and_mention_badges() {
    let mut snap = chat_world(OWNER);
    unread(&mut snap, GENERAL, 2, 5, vec![]);
    unread(&mut snap, LEADS, 0, 2, vec![2]);
    let mut s = open(OWNER, snap, View::Home);
    for c in [GENERAL, LEADS, WEB_CHANNEL, DM_OWNER_MEMBER] {
        assert!(s.shows(&id("nav-channel", c)), "channel {c}");
    }
    assert!(s.shows(&id("unread", GENERAL)));
    assert!(s.shows(&id("mentions", LEADS)), "mentions show instead of the count");
    assert!(!s.shows(&id("unread", LEADS)));
    assert!(!s.shows(&id("unread", WEB_CHANNEL)) && !s.shows(&id("mentions", WEB_CHANNEL)), "all read");
    assert!(top(&mut s, &id("nav-channel", DM_OWNER_MEMBER)) > top(&mut s, &id("nav-channel", WEB_CHANNEL)));
    assert!(s.shows("nav-new-channel") && s.shows("nav-new-dm"));
    s.click(&id("nav-channel", LEADS));
    assert_eq!(s.view(), View::Channel(uid(LEADS)));
}

#[test]
fn a_guest_sees_and_finds_only_their_projects_channel_and_makes_no_channels() {
    let mut s = open(GUEST, chat_world(GUEST), View::Home);
    assert!(s.shows(&id("nav-channel", WEB_CHANNEL)));
    for c in [GENERAL, LEADS, DM_OWNER_MEMBER] {
        assert!(!s.shows(&id("nav-channel", c)), "channel {c}");
    }
    assert!(!s.shows("nav-new-channel"));
    assert!(s.shows("nav-new-dm"));
    s.press(&format!("{SECONDARY}-shift-c"));
    assert_eq!(s.overlay(), None);
    assert_eq!(s.toasts(), vec!["Guests can't create channels.".to_string()]);

    // Not found by name, nor by a message the server would never send them anyway.
    let snap = chat_world(GUEST);
    for q in ["general", "leads"] {
        assert!(!palette::items(&snap, View::Home, q).iter().any(|i| matches!(i, Item::Channel(_))), "{q}");
    }
    assert!(palette::items(&snap, View::Home, "web").contains(&Item::Channel(uid(WEB_CHANNEL))));
    assert!(palette::messages(&snap, &[message(GENERAL, 1, OWNER, "secret")]).is_empty());
    assert!(!command_names(&palette::items(&snap, View::Home, "")).contains(&"New Channel…"));

    // Nor opened by link: the same "not found" as for a channel that doesn't exist.
    let mut s = open(GUEST, chat_world(GUEST), View::Channel(uid(GENERAL)));
    assert_eq!(s.view(), View::NotFound);
    assert!(!s.shows("channel"));
    assert_eq!(s.fetches(), vec![], "nothing asked for");
}

#[test]
fn opening_a_channel_asks_for_its_messages_shows_the_new_ones_under_a_line_and_reads_them() {
    let mut snap = chat_world(OWNER);
    unread(&mut snap, GENERAL, 2, 4, vec![]);
    let mut s = open(OWNER, snap, View::Channel(uid(GENERAL)));
    assert_eq!(s.fetches(), vec![(uid(GENERAL), None)]);
    assert_eq!(s.sent(), vec![], "nothing is read before it shows");
    let page = messages(GENERAL, 1..=4);
    s.page(GENERAL, None, page.clone());
    for m in &page {
        assert!(s.shows(&format!("message-{}", m.id)), "message {}", m.seq);
    }
    // Above the first message by someone else after the read mark.
    let line = top(&mut s, "new-line");
    assert!(top(&mut s, &format!("message-{}", page[1].id)) < line);
    assert!(line < top(&mut s, &format!("message-{}", page[2].id)));
    assert_eq!(s.sent(), vec![Op::MarkRead { channel_id: uid(GENERAL), seq: 4 }]);
}

#[test]
fn what_comes_while_something_is_open_over_the_channel_or_the_window_is_away_is_read_later() {
    let mut s = in_channel(OWNER, GENERAL);
    s.page(GENERAL, None, vec![]);
    let _ = s.sent();
    let new = |seq: i64| {
        Update::Event(Box::new(chat_event(
            10 + seq,
            MEMBER,
            "message.created",
            GENERAL,
            message(GENERAL, seq, MEMBER, "hi"),
        )))
    };

    s.press(&format!("{SECONDARY}-k"));
    s.receive(new(1));
    assert_eq!(s.sent(), vec![], "the command bar covers it");
    s.press("escape");
    assert_eq!(s.sent(), vec![Op::MarkRead { channel_id: uid(GENERAL), seq: 1 }]);

    s.ui.update(&mut s.cx, |ui, _| ui.inactive = true);
    s.receive(new(2));
    assert_eq!(s.sent(), vec![], "another window is in front");
    s.ui.update(&mut s.cx, |ui, _| {
        ui.inactive = false;
        ui.tick(t0());
    });
    assert_eq!(s.sent(), vec![Op::MarkRead { channel_id: uid(GENERAL), seq: 2 }]);
}

#[test]
fn the_composer_sends_on_return_and_shift_return_starts_a_new_line() {
    let mut s = in_channel(OWNER, GENERAL);
    s.page(GENERAL, None, vec![]);
    let _ = s.sent();
    s.type_text("first line");
    s.press("shift-enter");
    s.type_text("second line");
    assert_eq!(s.sent(), vec![]);
    assert!(
        s.lives().iter().any(|l| matches!(l, Live::Typing { channel_id, .. } if *channel_id == uid(GENERAL))),
        "the others are told"
    );
    s.press("enter");
    let sent = s.sent();
    let [Op::PostMessage { id, channel_id, body }] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((*channel_id, body.as_str()), (uid(GENERAL), "first line\nsecond line"));
    assert!(s.shows(&format!("message-{id}")), "shown before the server answers");
    assert_eq!(composer(&mut s), "");

    // Nothing to send: Return does nothing.
    s.press("enter");
    assert_eq!(s.sent(), vec![]);
}

#[test]
fn at_suggests_people_who_can_read_the_channel_and_work_items_and_the_keys_move_in_the_list() {
    let mut s = in_channel(OWNER, GENERAL);
    s.page(GENERAL, None, vec![]);
    s.type_text("@");
    let p = picker(&mut s).expect("the list opened");
    assert!(s.shows("mention-picker"));
    assert_eq!(p.items[..2], [Suggestion::Person(uid(MEMBER)), Suggestion::Person(uid(VIEWER))]);
    assert!(!p.items.contains(&Suggestion::Person(uid(GUEST))), "a guest can't read a public channel");
    assert!(!p.items.contains(&Suggestion::Person(uid(OWNER))), "not oneself");
    assert!(p.items.contains(&Suggestion::Task(uid(11))));
    s.press("down");
    s.press("down");
    s.press("up");
    assert_eq!(picker(&mut s).unwrap().selected, 1);
    s.press("tab");
    assert_eq!(composer(&mut s), "@Vera Viewer ");
    assert_eq!(picker(&mut s), None);

    s.type_text("and @WEB-2");
    assert_eq!(picker(&mut s).unwrap().items, vec![Suggestion::Task(uid(12))]);
    s.press("escape");
    assert_eq!(picker(&mut s), None, "closed");
    assert_eq!(s.view(), View::Channel(uid(GENERAL)), "nothing else closed");
    s.press("enter");
    let sent = s.sent();
    let [.., Op::PostMessage { body, .. }] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!(*body, format!("{} and @WEB-2", person_mention(uid(VIEWER), "Vera Viewer")));
}

#[test]
fn a_person_picked_with_return_is_sent_as_a_mention_and_return_then_sends() {
    let mut s = in_channel(OWNER, GENERAL);
    s.page(GENERAL, None, vec![]);
    s.type_text("thanks @Om");
    assert_eq!(picker(&mut s).unwrap().items, vec![Suggestion::Person(uid(MEMBER))]);
    s.press("enter");
    assert_eq!(composer(&mut s), "thanks @Omar Member ");
    let _ = s.sent();
    s.press("enter");
    let sent = s.sent();
    let [Op::PostMessage { body, .. }] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!(*body, format!("thanks {}", person_mention(uid(MEMBER), "Omar Member")));
}

#[test]
fn of_two_people_with_one_name_the_one_picked_last_is_mentioned() {
    let mut snap = chat_world(OWNER);
    let (twin, p) = person(6, "Omar Member", WorkspaceRole::Member);
    snap.people.insert(twin, p);
    let mut s = open(OWNER, snap, View::Channel(uid(GENERAL)));
    s.page(GENERAL, None, vec![]);
    let pick = |s: &mut Screen, who: uuid::Uuid| {
        s.type_text("@Om");
        let items = picker(s).unwrap().items;
        let at = items.iter().position(|i| *i == Suggestion::Person(who)).expect("suggested");
        for _ in 0..at {
            s.press("down");
        }
        s.press("enter");
    };
    pick(&mut s, uid(MEMBER));
    pick(&mut s, twin);
    pick(&mut s, uid(MEMBER));
    assert_eq!(composer(&mut s), "@Omar Member @Omar Member @Omar Member ");
    let _ = s.sent();
    s.press("enter");
    let sent = s.sent();
    let [Op::PostMessage { body, .. }] = &sent[..] else { panic!("sent {sent:?}") };
    let m = person_mention(uid(MEMBER), "Omar Member");
    assert_eq!(*body, format!("{m} {m} {m}"), "one name stands for one person: the last picked");
}

#[test]
fn ones_own_messages_are_edited_and_deleted_and_others_are_not() {
    let mut s = in_channel(OWNER, GENERAL);
    let page = messages(GENERAL, 1..=2);
    s.page(GENERAL, None, page.clone());
    let (theirs, mine) = (page[0].id, page[1].id);
    assert!(!s.shows(&format!("message-edit-{theirs}")));
    assert!(s.shows(&format!("message-edit-{mine}")));
    let _ = s.sent();

    s.click(&format!("message-edit-{mine}"));
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("message two, fixed");
    s.press("enter");
    assert_eq!(
        s.sent(),
        vec![Op::EditMessage { id: mine, channel_id: uid(GENERAL), body: "message two, fixed".into() }]
    );

    // Emptied: refused, with what to do instead.
    s.click(&format!("message-edit-{mine}"));
    s.press(&format!("{SECONDARY}-a"));
    s.press("backspace");
    s.click("message-save");
    assert_eq!(s.sent(), vec![]);
    assert_eq!(s.toasts(), vec!["A message can't be empty. To remove it, delete it.".to_string()]);
    s.click("message-cancel");

    s.click(&format!("message-delete-{mine}"));
    assert_eq!(s.sent(), vec![Op::DeleteMessage { id: mine, channel_id: uid(GENERAL) }]);
    assert!(!s.shows(&format!("message-edit-{mine}")), "nothing more to do with it");
}

#[test]
fn earlier_messages_load_on_request() {
    let mut s = in_channel(OWNER, GENERAL);
    let _ = s.fetches();
    s.page(GENERAL, None, messages(GENERAL, 51..=100));
    // At the top of what is here, above the oldest message.
    s.scroll_down("messages", -100_000.);
    s.click("messages-older");
    assert_eq!(s.fetches(), vec![(uid(GENERAL), Some(51))]);
    let older = messages(GENERAL, 1..=50);
    s.page(GENERAL, Some(51), older.clone());
    assert!(s.shows(&format!("message-{}", older[0].id)));
    assert!(!s.shows("messages-older"), "the first message is here");
}

#[test]
fn the_new_channel_dialog_makes_a_private_channel_with_the_people_chosen() {
    let mut s = open(OWNER, chat_world(OWNER), View::Home);
    s.press(&format!("{SECONDARY}-shift-c"));
    assert_eq!(s.overlay(), Some(Overlay::NewChannel));
    s.click("nc-create");
    assert_eq!(s.sent(), vec![], "a name is needed");
    assert_eq!(s.overlay(), Some(Overlay::NewChannel));
    s.type_text("design-review");
    s.click("nc-private");
    s.click(&id("nc-member", MEMBER));
    s.click("nc-create");
    let sent = s.sent();
    let [Op::CreateChannel(NewChannel { id, kind, name, topic, members })] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((*kind, name.as_str(), topic.as_str()), (ChannelKind::Private, "design-review", ""));
    assert_eq!(*members, vec![uid(MEMBER)]);
    assert_eq!(s.overlay(), None);
    assert_eq!(s.view(), View::Channel(*id), "opened at once");
    assert!(s.shows(&format!("nav-channel-{id}")));
}

#[test]
fn a_direct_message_starts_with_the_person_chosen_or_opens_the_one_there_is() {
    let mut s = open(OWNER, chat_world(OWNER), View::Home);
    s.press(&format!("{SECONDARY}-shift-m"));
    assert_eq!(s.overlay(), Some(Overlay::NewDm));
    assert!(!s.shows(&id("dm-with", OWNER)), "not oneself");
    s.click(&id("dm-with", MEMBER));
    assert_eq!(s.sent(), vec![], "there is one");
    assert_eq!(s.view(), View::Channel(uid(DM_OWNER_MEMBER)));

    s.press(&format!("{SECONDARY}-shift-m"));
    s.click(&id("dm-with", VIEWER));
    let sent = s.sent();
    let [Op::OpenDm { id, user }] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!(*user, uid(VIEWER));
    assert_eq!(s.view(), View::Channel(*id));
    assert_eq!(s.overlay(), None);
}

#[test]
fn a_private_channels_members_are_added_and_taken_out_and_leaving_goes_home() {
    let mut s = in_channel(OWNER, LEADS);
    s.page(LEADS, None, vec![]);
    let _ = s.sent();
    s.click("channel-members");
    assert_eq!(s.overlay(), Some(Overlay::ChannelMembers(uid(LEADS))));
    assert!(s.shows(&id("cm-member", OWNER)) && s.shows(&id("cm-member", MEMBER)));
    assert!(!s.shows(&id("cm-add", MEMBER)), "already in it");
    s.click(&id("cm-add", VIEWER));
    assert_eq!(s.sent(), vec![Op::AddChannelMember { channel_id: uid(LEADS), user: uid(VIEWER) }]);
    s.click(&id("cm-remove", MEMBER));
    assert_eq!(s.sent(), vec![Op::RemoveChannelMember { channel_id: uid(LEADS), user: uid(MEMBER) }]);
    s.click(&id("cm-remove", OWNER));
    assert_eq!(s.sent(), vec![Op::RemoveChannelMember { channel_id: uid(LEADS), user: uid(OWNER) }]);
    assert_eq!(s.view(), View::Home);

    // Someone who didn't make it can leave, not take others out.
    let mut s = in_channel(MEMBER, LEADS);
    s.click("channel-members");
    assert!(s.shows(&id("cm-remove", MEMBER)));
    assert!(!s.shows(&id("cm-remove", OWNER)));
}

#[test]
fn the_channels_maker_renames_it_and_others_are_told_why_they_cannot() {
    let mut s = in_channel(OWNER, GENERAL);
    s.page(GENERAL, None, vec![]);
    let _ = s.sent();
    s.click("channel-edit");
    assert_eq!(s.overlay(), Some(Overlay::EditChannel(uid(GENERAL))));
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("all-hands");
    s.click("ec-save");
    assert_eq!(s.sent(), vec![Op::UpdateChannel { id: uid(GENERAL), name: "all-hands".into(), topic: String::new() }]);
    assert_eq!(s.overlay(), None);

    let mut s = in_channel(MEMBER, GENERAL);
    assert!(!s.shows("channel-edit"));
    s.press(&format!("{SECONDARY}-shift-r"));
    assert_eq!(s.overlay(), None);
    assert_eq!(
        s.toasts(),
        vec!["Only the channel's maker, the owner and admins can rename it or change its topic.".to_string()]
    );
}

#[test]
fn channel_commands_are_offered_where_they_apply() {
    let owner = chat_world(OWNER);
    let at = |snap: &Snapshot, c: u128| command_names(&palette::items(snap, View::Channel(uid(c)), ""));
    assert!(at(&owner, LEADS).contains(&"Channel Members…"));
    assert!(at(&owner, LEADS).contains(&"Edit Channel…"));
    assert!(!at(&owner, GENERAL).contains(&"Channel Members…"), "a public channel lists no members");
    assert!(!at(&owner, WEB_CHANNEL).contains(&"Edit Channel…"), "named after its project");
    assert!(!at(&chat_world(MEMBER), GENERAL).contains(&"Edit Channel…"));
    assert!(command_names(&palette::items(&owner, View::Home, "")).contains(&"New Channel…"));
}

#[test]
fn the_command_bar_finds_channels_people_and_messages() {
    let snap = chat_world(OWNER);
    assert!(palette::items(&snap, View::Home, "lead").contains(&Item::Channel(uid(LEADS))));
    assert!(palette::items(&snap, View::Home, "vera").contains(&Item::Person(uid(VIEWER))));
    let omar = palette::items(&snap, View::Home, "omar");
    assert!(omar.contains(&Item::Channel(uid(DM_OWNER_MEMBER))), "the direct message is called by their name");
    assert!(omar.contains(&Item::Person(uid(MEMBER))));

    let mut s = open(OWNER, snap, View::Home);
    s.press(&format!("{SECONDARY}-k"));
    s.type_text("release");
    let calls = s.calls();
    let [(call, Call::Search { q })] = &calls[..] else { panic!("calls {calls:?}") };
    assert_eq!(q, "release");
    let found = message(GENERAL, 3, MEMBER, "release notes are out");
    s.answer(*call, json!({ "messages": [found] }));
    assert!(s.shows("pal-0"));
    s.press("enter");
    assert_eq!(s.view(), View::Channel(uid(GENERAL)));
    assert_eq!(s.overlay(), None);
}

#[test]
fn a_mention_chip_opens_its_work_item_and_one_out_of_reach_opens_nothing() {
    let mut s = in_channel(VIEWER, GENERAL);
    let (visible, hidden) = (message(GENERAL, 1, OWNER, "@WEB-1"), message(GENERAL, 2, OWNER, "@SEC-1"));
    s.page(GENERAL, None, vec![visible.clone(), hidden.clone()]);
    let body = format!("message-body-{}", hidden.id);
    s.act(move |w, cx, _| w.click_at(eid(&body), point(px(6.), px(8.)), cx));
    assert_eq!(s.overlay(), None, "the viewer can't see SEC");
    let body = format!("message-body-{}", visible.id);
    s.act(move |w, cx, _| w.click_at(eid(&body), point(px(6.), px(8.)), cx));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(11))));
}

#[test]
fn a_work_item_lists_the_messages_and_notes_that_mention_it() {
    let mut snap = chat_world(OWNER);
    snap.tasks.get_mut(&uid(12)).unwrap().notes = "after @WEB-1".into();
    let mut s = open(OWNER, snap, View::Home);
    s.act(|_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(11)), cx)));
    let calls = s.calls();
    let [(call, Call::TaskMentions { task })] = &calls[..] else { panic!("calls {calls:?}") };
    assert_eq!(*task, uid(11));
    assert!(s.shows(&id("mentioned-task", 12)), "notes are known here at once");
    let found = message(GENERAL, 3, MEMBER, "see @WEB-1");
    s.answer(*call, json!([found]));
    assert!(s.shows(&format!("mentioned-message-{}", found.id)));
    s.click(&format!("mentioned-message-{}", found.id));
    assert_eq!(s.view(), View::Channel(uid(GENERAL)));
    assert_eq!(s.overlay(), None);

    s.act(|_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(11)), cx)));
    s.click(&id("mentioned-task", 12));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(12))));
}

#[test]
fn at_in_the_notes_suggests_who_can_see_the_project_and_writes_the_mention_into_them() {
    let mut s = open(OWNER, chat_world(OWNER), View::Home);
    s.act(|_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(11)), cx)));
    s.click("notes-box");
    s.type_text("ask @Gu");
    let sheet_picker =
        |s: &mut Screen| s.shell.read_with(&s.cx, |sh, cx| sh.task_sheet.as_ref().unwrap().read(cx).picker.clone());
    assert_eq!(
        sheet_picker(&mut s).map(|p| p.items),
        Some(vec![Suggestion::Person(uid(GUEST))]),
        "the guest is on WEB"
    );
    s.press("escape");
    assert_eq!(sheet_picker(&mut s), None);
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(11))), "the sheet stays");
    s.type_text("s");
    s.press("enter");
    assert_eq!(sheet_notes(&mut s), "ask @Gus Guest ", "by name, as in a message");
}

fn sheet_notes(s: &mut Screen) -> String {
    s.shell.read_with(&s.cx, |sh, cx| sh.task_sheet.as_ref().unwrap().read(cx).notes.read(cx).value().to_string())
}

#[test]
fn notes_show_people_by_name_while_editing_and_keep_them_as_mentions() {
    let omar = person_mention(uid(MEMBER), "Omar Member");
    let gus = person_mention(uid(GUEST), "Gus Guest");
    let mut snap = chat_world(OWNER);
    snap.tasks.get_mut(&uid(11)).unwrap().notes = format!("ask {omar} first");
    let mut s = open(OWNER, snap.clone(), View::Home);
    s.act(|_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(11)), cx)));
    assert_eq!(sheet_notes(&mut s), "ask @Omar Member first");

    // Changed elsewhere while not being edited: the editor follows, by name.
    snap.tasks.get_mut(&uid(11)).unwrap().notes = format!("ask {omar} and {gus} first");
    s.receive(Update::Snapshot(Box::new(snap)));
    assert_eq!(sheet_notes(&mut s), "ask @Omar Member and @Gus Guest first");

    // In and out without a change saves nothing.
    s.click("notes-box");
    s.click("task-close");
    assert_eq!(s.sent(), vec![]);

    // Typed and picked: both names saved as the mentions they stand for.
    s.act(|_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(11)), cx)));
    s.click("notes-box");
    s.press("end");
    s.type_text(", then @Gu");
    s.press("enter");
    assert_eq!(sheet_notes(&mut s), "ask @Omar Member and @Gus Guest first, then @Gus Guest ");
    s.click("task-close");
    let sent = s.sent();
    let [Op::UpdateTask { id, patch }] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!(*id, uid(11));
    assert_eq!(patch.notes.as_deref(), Some(format!("ask {omar} and {gus} first, then {gus} ").as_str()));
}

#[test]
fn members_shows_who_is_online() {
    let mut s = open(OWNER, chat_world(OWNER), View::Members);
    s.receive(Update::Live(Live::Online { users: vec![uid(MEMBER)] }));
    assert!(s.shows(&id("online", MEMBER)));
    assert!(!s.shows(&id("online", VIEWER)));
}

#[test]
fn a_projects_channel_opens_from_its_board() {
    let mut s = open(OWNER, chat_world(OWNER), View::Project { id: uid(WEB), tab: Tab::Board });
    s.click("project-channel");
    assert_eq!(s.view(), View::Channel(uid(WEB_CHANNEL)));
}

#[test]
fn a_work_item_sheet_saves_its_fields_when_they_are_left_and_when_it_closes() {
    let mut s = open(OWNER, chat_world(OWNER), View::Home);
    let open_item = |s: &mut Screen, n: u128| {
        s.act(move |_, cx, shell| shell.update(cx, |sh, cx| sh.open(Overlay::Task(uid(n)), cx)))
    };
    let notes_patch = |sent: Vec<Op>| match &sent[..] {
        [Op::UpdateTask { id, patch }] => (*id, patch.notes.clone()),
        _ => panic!("sent {sent:?}"),
    };
    open_item(&mut s, 11);
    let _ = s.sent();

    // Leaving the notes for another field saves them.
    s.click("notes-box");
    s.type_text("one");
    s.act(|w, cx, shell| {
        let sheet = shell.read(cx).task_sheet.clone().unwrap();
        let field = sheet.read(cx).title.clone();
        field.update(cx, |t, cx| t.focus(w, cx));
    });
    assert_eq!(notes_patch(s.sent()), (uid(11), Some("one".into())));

    // Closing it while typing saves too: the field goes before it can say it was left.
    s.click("notes-box");
    s.type_text(" two");
    s.click("task-close");
    assert_eq!(s.overlay(), None);
    assert_eq!(notes_patch(s.sent()), (uid(11), Some("one two".into())));

    // And with Escape, which takes focus from the field before the sheet goes.
    open_item(&mut s, 11);
    s.click("notes-box");
    s.type_text(" three");
    s.press("escape");
    assert_eq!(s.overlay(), None);
    assert_eq!(notes_patch(s.sent()), (uid(11), Some("one two three".into())));

    // Something else changing as the field is left (a message, a minute passing) doesn't take
    // what was typed.
    open_item(&mut s, 11);
    s.click("notes-box");
    s.type_text(" four");
    let ui = s.ui.clone();
    s.act(move |w, cx, shell| {
        let sheet = shell.read(cx).task_sheet.clone().unwrap();
        let field = sheet.read(cx).title.clone();
        field.update(cx, |t, cx| t.focus(w, cx));
        ui.update(cx, |_, cx| cx.notify());
    });
    assert_eq!(notes_patch(s.sent()), (uid(11), Some("one two three four".into())));
    s.press("escape");

    // So does opening another item from it, and a title typed without Return.
    open_item(&mut s, 11);
    s.act(|w, cx, shell| {
        let sheet = shell.read(cx).task_sheet.clone().unwrap();
        let field = sheet.read(cx).title.clone();
        field.update(cx, |t, cx| t.focus(w, cx));
    });
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("Header and nav");
    open_item(&mut s, 12);
    let sent = s.sent();
    let [Op::UpdateTask { id, patch }] = &sent[..] else { panic!("sent {sent:?}") };
    assert_eq!((*id, patch.title.as_deref()), (uid(11), Some("Header and nav")));

    // Nothing typed: nothing sent. A due date that isn't one says so as the sheet closes.
    s.act(|w, cx, shell| {
        let sheet = shell.read(cx).task_sheet.clone().unwrap();
        let field = sheet.read(cx).due.clone();
        field.update(cx, |t, cx| t.focus(w, cx));
    });
    s.type_text("soon");
    s.click("task-close");
    assert_eq!(s.sent(), vec![]);
    assert!(s.toasts().iter().any(|t| t.starts_with("The due date wasn't saved.")), "toasts {:?}", s.toasts());
}
