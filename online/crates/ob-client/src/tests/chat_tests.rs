use chrono::Duration;
use ob_sdk::SdkError;
use ob_shared::model::{ChannelKind, WorkspaceRole};
use ob_shared::records::{MessageRecord, PersonRecord, ReadState};
use ob_shared::wire::Live;
use serde_json::json;

use super::*;
use crate::chat::{self, TYPING_EVERY, TYPING_SHOWS};
use crate::ops::{NewChannel, Op};
use crate::store::{Cmd, Conn, Refusal, Store, Update};

fn live(me: u128) -> Store {
    let mut s = Store::new();
    s.receive(Update::Snapshot(Box::new(chat_world(me))), t0());
    s.receive(Update::Status(Conn::Live), t0());
    s
}

fn page(channel: u128, seqs: std::ops::RangeInclusive<i64>) -> Vec<MessageRecord> {
    seqs.map(|n| message(channel, n, if n % 2 == 0 { OWNER } else { MEMBER }, &format!("message {n}"))).collect()
}

fn seqs(s: &Store, channel: u128) -> Vec<i64> {
    s.messages(uid(channel)).expect("loaded").iter().map(|m| m.record.seq).collect()
}

/// Opens a channel and answers its newest page, as the session would.
fn open(s: &mut Store, channel: u128, newest: Vec<MessageRecord>) {
    assert_eq!(s.load_messages(uid(channel)), Some(Cmd::FetchMessages { channel: uid(channel), before: None }));
    s.receive(Update::Messages { channel: uid(channel), before: None, result: Ok(newest) }, t0());
}

fn ev(seq: i64, kind: &str, m: &MessageRecord) -> Update {
    let channel = m.channel_id.as_u128();
    Update::Event(Box::new(chat_event(seq, m.author_id.as_u128(), kind, channel, m)))
}

fn op_id(cmd: &Cmd) -> u64 {
    match cmd {
        Cmd::Perform { op, .. } => *op,
        other => panic!("expected a perform, got {other:?}"),
    }
}

fn refused(status: u16) -> SdkError {
    SdkError::from_status(status, &json!({"error": {"code": "not_found", "message": "Not found."}}).to_string())
}

#[test]
fn the_sidebar_lists_made_channels_then_project_channels_and_direct_messages_apart() {
    let snap = chat_world(OWNER);
    let (named, dms) = chat::sidebar(&snap);
    let titles: Vec<String> = named.iter().map(|c| chat::title(&snap, c)).collect();
    assert_eq!(titles, ["general", "leads", "web"]);
    let titles: Vec<String> = dms.iter().map(|c| chat::title(&snap, c)).collect();
    assert_eq!(titles, ["Omar Member"], "a direct message is called after the other person");

    let guest = chat_world(GUEST);
    let (named, dms) = chat::sidebar(&guest);
    assert_eq!(named.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["web"], "only their project's channel");
    assert!(dms.is_empty());
    assert!(!chat::can_create_channel(&guest) && chat::can_create_channel(&chat_world(MEMBER)));
}

#[test]
fn who_can_post_edit_the_channel_and_change_its_people() {
    let owner = chat_world(OWNER);
    let member = chat_world(MEMBER);
    let (general, leads, web, dm) = (uid(GENERAL), uid(LEADS), uid(WEB_CHANNEL), uid(DM_OWNER_MEMBER));
    assert!(chat::can_post(&member, general) && chat::can_post(&member, web) && chat::can_post(&member, dm));
    // The maker, the owner and admins rename public and private channels; nobody renames the
    // others (a project's channel follows its project).
    assert!(chat::can_edit_channel(&owner, general) && !chat::can_edit_channel(&member, general));
    assert!(!chat::can_edit_channel(&owner, web) && !chat::can_edit_channel(&owner, dm));
    // Anyone in a private channel who isn't a guest lets people in; only oneself leaves, unless
    // one made it or runs the workspace.
    assert!(chat::can_add_members(&member, leads) && !chat::can_add_members(&member, general));
    assert!(chat::can_remove_member(&member, leads, uid(MEMBER)));
    assert!(!chat::can_remove_member(&member, leads, uid(OWNER)));
    assert!(chat::can_remove_member(&owner, leads, uid(MEMBER)));
    let addable: Vec<&str> = chat::addable(&member, leads).iter().map(|p| p.name.as_str()).collect();
    assert_eq!(addable, ["Gus Guest", "Vera Viewer"]);

    // A project's channel is read-only while the project is archived.
    let mut archived = chat_world(MEMBER);
    archived.projects.get_mut(&uid(WEB)).unwrap().archived_at = Some(t0());
    assert!(!chat::can_post(&archived, web));
    let mut s = Store::new();
    s.receive(Update::Snapshot(Box::new(archived)), t0());
    s.receive(Update::Status(Conn::Live), t0());
    let post = Op::PostMessage { id: uid(900), channel_id: web, body: "hi".into() };
    assert_eq!(s.begin(post, t0()), Err(Refusal::NotAllowed));
}

#[test]
fn a_direct_message_is_with_people_one_can_see_and_never_oneself() {
    let mut s = live(MEMBER);
    let me = Op::OpenDm { id: uid(901), user: uid(MEMBER) };
    assert_eq!(s.begin(me, t0()), Err(Refusal::NotAllowed));
    let stranger = Op::OpenDm { id: uid(901), user: uid(77) };
    assert_eq!(s.begin(stranger, t0()), Err(Refusal::NotAllowed), "someone this person can't see");

    // It shows at once, with its two people, and opening it again keeps the one there.
    s.begin(Op::OpenDm { id: uid(901), user: uid(VIEWER) }, t0()).unwrap();
    let shown = s.shown().unwrap();
    assert_eq!(chat::dm_with(shown, uid(VIEWER)).map(|c| c.id), Some(uid(901)));
    assert_eq!(chat::title(shown, &shown.channels[&uid(901)]), "Vera Viewer");
    assert_eq!(chat::dm_with(shown, uid(OWNER)).map(|c| c.id), Some(uid(DM_OWNER_MEMBER)));
    s.begin(Op::OpenDm { id: uid(902), user: uid(OWNER) }, t0()).unwrap();
    assert!(!s.shown().unwrap().channels.contains_key(&uid(902)), "the existing one is kept");

    // Candidates: everyone one can see who is active, not oneself.
    let mut snap = chat_world(MEMBER);
    snap.people.get_mut(&uid(VIEWER)).unwrap().deactivated = true;
    let names: Vec<&str> = chat::dm_candidates(&snap).iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Gus Guest", "Maya Owner"]);
}

#[test]
fn a_channel_made_here_shows_at_once_with_no_page_to_fetch() {
    let mut s = live(MEMBER);
    let new = NewChannel {
        id: uid(910),
        kind: ChannelKind::Private,
        name: "Design Review".into(),
        topic: " Weekly ".into(),
        members: vec![uid(VIEWER)],
    };
    let cmd = s.begin(Op::CreateChannel(new), t0()).unwrap();
    let shown = s.shown().unwrap();
    let c = &shown.channels[&uid(910)];
    assert_eq!((c.name.as_str(), c.topic.as_str()), ("design-review", "Weekly"));
    assert_eq!(chat::members(shown, uid(910)), [uid(MEMBER), uid(VIEWER)]);
    // The server doesn't have it yet: nothing to ask for, and nothing said in it.
    assert_eq!(s.load_messages(uid(910)), None);
    assert_eq!(s.messages(uid(910)), Some(vec![]));

    // Refused: it goes, with its messages.
    s.receive(Update::Done { op: op_id(&cmd), result: Err(refused(409)) }, t0());
    assert!(!s.shown().unwrap().channels.contains_key(&uid(910)));
    assert_eq!(s.thread(uid(910)), None);

    // A guest makes no channels; a public channel takes no list of people.
    let mut g = live(GUEST);
    let public =
        NewChannel { id: uid(911), kind: ChannelKind::Public, name: "x".into(), topic: String::new(), members: vec![] };
    assert_eq!(g.begin(Op::CreateChannel(public.clone()), t0()), Err(Refusal::NotAllowed));
    let with_people = NewChannel { members: vec![uid(OWNER)], ..public };
    assert_eq!(s.begin(Op::CreateChannel(with_people), t0()), Err(Refusal::NotAllowed));
}

#[test]
fn the_newest_page_comes_once_and_older_pages_join_the_front() {
    let mut s = live(OWNER);
    assert_eq!(s.messages(uid(GENERAL)), None, "nothing until a page comes");
    assert!(s.load_messages(uid(GENERAL)).is_some());
    assert_eq!(s.load_messages(uid(GENERAL)), None, "asked once");
    s.receive(Update::Messages { channel: uid(GENERAL), before: None, result: Ok(page(GENERAL, 51..=100)) }, t0());
    assert_eq!(seqs(&s, GENERAL), (51..=100).collect::<Vec<_>>());
    assert_eq!(s.load_messages(uid(GENERAL)), None, "here already");

    assert_eq!(s.load_older(uid(GENERAL)), Some(Cmd::FetchMessages { channel: uid(GENERAL), before: Some(51) }));
    assert_eq!(s.load_older(uid(GENERAL)), None, "one older page at a time");
    s.receive(Update::Messages { channel: uid(GENERAL), before: Some(51), result: Ok(page(GENERAL, 1..=50)) }, t0());
    assert_eq!(seqs(&s, GENERAL), (1..=100).collect::<Vec<_>>());
    assert!(!s.thread(uid(GENERAL)).unwrap().has_older());
    assert_eq!(s.load_older(uid(GENERAL)), None, "nothing before the first message");
}

#[test]
fn events_reach_open_channels_and_an_edit_before_the_first_message_here_waits_for_its_page() {
    let mut s = live(OWNER);
    open(&mut s, GENERAL, page(GENERAL, 51..=100));
    s.receive(ev(11, "message.created", &message(GENERAL, 101, MEMBER, "new")), t0());
    assert_eq!(*seqs(&s, GENERAL).last().unwrap(), 101);

    // An edit of a message here replaces it; of one before the first here, it is left for its
    // page (adding it would leave a gap that "load older" would never fill).
    let mut edited = message(GENERAL, 60, MEMBER, "edited");
    edited.edited_at = Some(t0() + Duration::hours(2));
    s.receive(ev(12, "message.updated", &edited), t0());
    let mut early = message(GENERAL, 10, MEMBER, "early, edited");
    early.edited_at = Some(t0() + Duration::hours(2));
    s.receive(ev(13, "message.updated", &early), t0());
    let ms = s.messages(uid(GENERAL)).unwrap();
    assert_eq!(ms.iter().find(|m| m.record.seq == 60).unwrap().record.body, "edited");
    assert_eq!(ms.first().unwrap().record.seq, 51, "no message 10 in a run that starts at 51");
    assert_eq!(s.load_older(uid(GENERAL)), Some(Cmd::FetchMessages { channel: uid(GENERAL), before: Some(51) }));

    // A deletion wins over an older copy that comes later (a page read before it).
    let mut deleted = message(GENERAL, 70, OWNER, "");
    deleted.deleted_at = Some(t0() + Duration::hours(3));
    s.receive(ev(14, "message.deleted", &deleted), t0());
    s.receive(Update::Messages { channel: uid(GENERAL), before: Some(51), result: Ok(page(GENERAL, 1..=50)) }, t0());
    let ms = s.messages(uid(GENERAL)).unwrap();
    assert!(ms.iter().find(|m| m.record.seq == 70).unwrap().record.deleted_at.is_some());
    assert_eq!(ms.len(), 101);

    // Events for channels not open change nothing shown here.
    s.receive(ev(15, "message.created", &message(LEADS, 1, MEMBER, "psst")), t0());
    assert_eq!(s.thread(uid(LEADS)), None);
}

#[test]
fn an_older_page_that_no_longer_reaches_the_messages_here_is_dropped() {
    let mut s = live(OWNER);
    open(&mut s, GENERAL, page(GENERAL, 81..=130));
    let older = s.load_older(uid(GENERAL)).unwrap();
    assert_eq!(older, Cmd::FetchMessages { channel: uid(GENERAL), before: Some(81) });
    // The replica is loaded again meanwhile; the newest page replaces the messages.
    s.receive(Update::Snapshot(Box::new(chat_world(OWNER))), t0());
    open(&mut s, GENERAL, page(GENERAL, 151..=200));
    s.receive(Update::Messages { channel: uid(GENERAL), before: Some(81), result: Ok(page(GENERAL, 31..=80)) }, t0());
    assert_eq!(seqs(&s, GENERAL), (151..=200).collect::<Vec<_>>(), "no gap between 80 and 151");
}

#[test]
fn after_a_reload_the_newest_page_is_asked_again_and_replaces_the_messages() {
    let mut s = live(OWNER);
    open(&mut s, GENERAL, page(GENERAL, 1..=10));
    s.receive(Update::Snapshot(Box::new(chat_world(OWNER))), t0());
    assert_eq!(seqs(&s, GENERAL).len(), 10, "still shown while the page comes");
    // Events may have been missed: a message posted meanwhile, another deleted.
    let mut newest = page(GENERAL, 1..=12);
    newest[4].deleted_at = Some(t0());
    open(&mut s, GENERAL, newest);
    let ms = s.messages(uid(GENERAL)).unwrap();
    assert_eq!(ms.len(), 12);
    assert!(ms[4].record.deleted_at.is_some());
}

#[test]
fn a_refused_page_is_not_asked_again_until_the_next_load_and_a_lost_one_is() {
    let mut s = live(OWNER);
    s.load_messages(uid(GENERAL)).unwrap();
    s.receive(Update::Messages { channel: uid(GENERAL), before: None, result: Err(refused(404)) }, t0());
    assert_eq!(s.load_messages(uid(GENERAL)), None, "the channel went; its event is on the way");
    s.receive(Update::Snapshot(Box::new(chat_world(OWNER))), t0());
    assert!(s.load_messages(uid(GENERAL)).is_some());
    s.receive(
        Update::Messages { channel: uid(GENERAL), before: None, result: Err(SdkError::Network("reset".into())) },
        t0(),
    );
    s.receive(Update::Status(Conn::Offline { reason: "reset".into(), retry_in_secs: 1 }), t0());
    assert_eq!(s.load_messages(uid(GENERAL)), None, "not while offline");
    s.receive(Update::Status(Conn::Live), t0());
    assert!(s.load_messages(uid(GENERAL)).is_some(), "asked again once back");
}

#[test]
fn my_message_shows_at_once_as_sending_and_once_when_its_event_arrives() {
    let mut s = live(OWNER);
    open(&mut s, GENERAL, page(GENERAL, 1..=3));
    let post = Op::PostMessage { id: uid(920), channel_id: uid(GENERAL), body: " hello all ".into() };
    let cmd = s.begin(post, t0()).unwrap();
    let ms = s.messages(uid(GENERAL)).unwrap();
    let last = ms.last().unwrap();
    assert_eq!((last.record.body.as_str(), last.record.author_id, last.sending), ("hello all", uid(OWNER), true));
    s.receive(Update::Done { op: op_id(&cmd), result: Ok(Some(11)) }, t0());
    assert!(!s.messages(uid(GENERAL)).unwrap().last().unwrap().sending, "accepted");
    let mut mine = message(GENERAL, 4, OWNER, "hello all");
    mine.id = uid(920);
    s.receive(ev(11, "message.created", &mine), t0());
    let ms = s.messages(uid(GENERAL)).unwrap();
    assert_eq!(ms.iter().filter(|m| m.record.id == uid(920)).count(), 1);
    assert_eq!(ms.last().unwrap().record.seq, 4);
    assert_eq!(s.pending_count(), 0);
}

#[test]
fn only_ones_own_messages_are_edited_or_deleted_and_it_shows_at_once() {
    let mut s = live(OWNER);
    open(&mut s, GENERAL, page(GENERAL, 1..=4));
    let theirs = message(GENERAL, 3, MEMBER, "");
    let mine = message(GENERAL, 4, OWNER, "");
    let edit_theirs = Op::EditMessage { id: theirs.id, channel_id: uid(GENERAL), body: "no".into() };
    assert_eq!(s.begin(edit_theirs, t0()), Err(Refusal::NotAllowed));
    let delete_theirs = Op::DeleteMessage { id: theirs.id, channel_id: uid(GENERAL) };
    assert_eq!(s.begin(delete_theirs, t0()), Err(Refusal::NotAllowed));

    s.begin(Op::EditMessage { id: mine.id, channel_id: uid(GENERAL), body: "fixed".into() }, t0()).unwrap();
    let shown = s.messages(uid(GENERAL)).unwrap().pop().unwrap();
    assert_eq!((shown.record.body.as_str(), shown.record.edited_at.is_some()), ("fixed", true));
    s.begin(Op::DeleteMessage { id: mine.id, channel_id: uid(GENERAL) }, t0()).unwrap();
    let shown = s.messages(uid(GENERAL)).unwrap().pop().unwrap();
    assert!(shown.record.deleted_at.is_some() && shown.record.body.is_empty());
    let again = Op::EditMessage { id: mine.id, channel_id: uid(GENERAL), body: "back".into() };
    assert_eq!(s.begin(again, t0()), Err(Refusal::NotAllowed), "a deleted message stays deleted");

    // A message still on its way can't be changed yet.
    s.begin(Op::PostMessage { id: uid(921), channel_id: uid(GENERAL), body: "soon".into() }, t0()).unwrap();
    let early = Op::EditMessage { id: uid(921), channel_id: uid(GENERAL), body: "sooner".into() };
    assert_eq!(s.begin(early, t0()), Err(Refusal::NotAllowed));
}

#[test]
fn unread_counts_and_mention_badges_follow_messages_and_reading() {
    let mut s = live(MEMBER);
    let mention = format!("{} look", ob_shared::chat::person_mention(uid(MEMBER), "Omar"));
    s.receive(ev(11, "message.created", &message(GENERAL, 1, OWNER, "hello")), t0());
    s.receive(ev(12, "message.created", &message(GENERAL, 2, OWNER, &mention)), t0());
    assert_eq!(chat::unread(s.shown().unwrap(), uid(GENERAL)), (2, 1));
    // Reading shows at once; the server's state follows as an event.
    s.begin(Op::MarkRead { channel_id: uid(GENERAL), seq: 2 }, t0()).unwrap();
    assert_eq!(chat::unread(s.shown().unwrap(), uid(GENERAL)), (0, 0));
    let read = ReadState { last_read_seq: 2, newest_seq: 2, ..ReadState::new(uid(GENERAL)) };
    s.receive(Update::Event(Box::new(chat_event(13, MEMBER, "channel.read", GENERAL, read))), t0());
    assert_eq!(chat::unread(s.replica().unwrap(), uid(GENERAL)), (0, 0));
    // Posting reads the channel too.
    s.receive(ev(14, "message.created", &message(GENERAL, 3, OWNER, "more")), t0());
    assert_eq!(chat::unread(s.shown().unwrap(), uid(GENERAL)), (1, 0));
    s.begin(Op::PostMessage { id: uid(930), channel_id: uid(GENERAL), body: "ok".into() }, t0()).unwrap();
    assert_eq!(chat::unread(s.shown().unwrap(), uid(GENERAL)), (0, 0));
}

#[test]
fn people_online_and_typing_come_and_go() {
    let mut s = live(MEMBER);
    s.receive(Update::Live(Live::Online { users: vec![uid(OWNER), uid(MEMBER)] }), t0());
    assert!(s.is_online(uid(OWNER)) && !s.is_online(uid(VIEWER)));
    s.receive(Update::Live(Live::Presence { user_id: uid(VIEWER), online: true }), t0());
    s.receive(Update::Live(Live::Presence { user_id: uid(OWNER), online: false }), t0());
    assert!(s.is_online(uid(VIEWER)) && !s.is_online(uid(OWNER)));

    let typing = |who: u128| Update::Live(Live::Typing { channel_id: uid(GENERAL), user_id: uid(who) });
    s.receive(typing(OWNER), t0());
    s.receive(typing(VIEWER), t0() + Duration::seconds(2));
    s.receive(typing(MEMBER), t0());
    assert_eq!(s.typing_in(uid(GENERAL), t0() + Duration::seconds(1)), [uid(OWNER), uid(VIEWER)], "not oneself");
    let snap = s.shown().unwrap().clone();
    let line = chat::typing_line(&snap, &s.typing_in(uid(GENERAL), t0()));
    assert_eq!(line.as_deref(), Some("Maya Owner and Vera Viewer are typing…"));
    // It shows for a few seconds after the last word that someone is typing.
    let later = t0() + TYPING_SHOWS + Duration::milliseconds(500);
    s.tick(later);
    assert_eq!(s.typing_in(uid(GENERAL), later), [uid(VIEWER)]);
    // Their message ends it.
    s.receive(ev(11, "message.created", &message(GENERAL, 1, VIEWER, "done")), later);
    assert!(s.typing_in(uid(GENERAL), later).is_empty());

    // Offline, nobody is known to be online or typing.
    s.receive(typing(OWNER), later);
    s.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 1 }), later);
    assert!(!s.is_online(uid(VIEWER)) && s.typing_in(uid(GENERAL), later).is_empty());
}

#[test]
fn this_person_says_they_are_typing_every_few_seconds_while_they_are() {
    let mut s = live(MEMBER);
    let frame = Cmd::Live(Live::Typing { channel_id: uid(GENERAL), user_id: uid(MEMBER) });
    assert_eq!(s.typing(uid(GENERAL), t0()), Some(frame.clone()));
    assert_eq!(s.typing(uid(GENERAL), t0() + Duration::seconds(1)), None);
    assert_eq!(s.typing(uid(GENERAL), t0() + TYPING_EVERY), Some(frame.clone()));
    // Sending the message ends it for the others; the next words say so again at once.
    let at = t0() + TYPING_EVERY + Duration::seconds(1);
    s.begin(Op::PostMessage { id: uid(940), channel_id: uid(GENERAL), body: "hi".into() }, at).unwrap();
    assert_eq!(s.typing(uid(GENERAL), at), Some(frame));
    // Not where they can't post, and not offline.
    let mut archived = chat_world(MEMBER);
    archived.projects.get_mut(&uid(WEB)).unwrap().archived_at = Some(t0());
    s.receive(Update::Snapshot(Box::new(archived)), t0());
    assert_eq!(s.typing(uid(WEB_CHANNEL), t0() + Duration::minutes(1)), None);
    s.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 1 }), t0());
    assert_eq!(s.typing(uid(GENERAL), t0() + Duration::minutes(2)), None);
}

#[test]
fn leaving_a_private_channel_or_losing_it_forgets_its_messages() {
    let mut s = live(MEMBER);
    open(&mut s, LEADS, page(LEADS, 1..=3));
    s.begin(Op::RemoveChannelMember { channel_id: uid(LEADS), user: uid(MEMBER) }, t0()).unwrap();
    assert!(!s.shown().unwrap().channels.contains_key(&uid(LEADS)));
    assert_eq!(s.thread(uid(LEADS)), None);
    assert_eq!(s.messages(uid(LEADS)), None);

    // Someone else can't be taken out by a member who didn't make it.
    let mut s = live(MEMBER);
    let out = Op::RemoveChannelMember { channel_id: uid(LEADS), user: uid(OWNER) };
    assert_eq!(s.begin(out, t0()), Err(Refusal::NotAllowed));
    let add = Op::AddChannelMember { channel_id: uid(LEADS), user: uid(VIEWER) };
    s.begin(add, t0()).unwrap();
    assert_eq!(chat::members(s.shown().unwrap(), uid(LEADS)), [uid(OWNER), uid(MEMBER), uid(VIEWER)]);
    let twice = Op::AddChannelMember { channel_id: uid(LEADS), user: uid(VIEWER) };
    assert_eq!(s.begin(twice, t0()), Err(Refusal::NotAllowed), "in it already");
}

#[test]
fn the_people_suggested_after_at_are_those_who_can_read_the_channel() {
    let snap = chat_world(OWNER);
    let names = |c: u128| -> Vec<String> {
        chat::mention_people(&snap, &snap.channels[&uid(c)]).iter().map(|p: &&PersonRecord| p.name.clone()).collect()
    };
    assert_eq!(names(GENERAL), ["Omar Member", "Vera Viewer"], "not guests, not oneself");
    assert_eq!(names(LEADS), ["Omar Member"]);
    assert_eq!(names(WEB_CHANNEL), ["Gus Guest", "Omar Member", "Vera Viewer"]);
    let mut snap = chat_world(OWNER);
    snap.people.get_mut(&uid(VIEWER)).unwrap().role = WorkspaceRole::Guest;
    let general = &snap.channels[&uid(GENERAL)];
    assert!(chat::readers(&snap, general).iter().all(|p| p.role != WorkspaceRole::Guest));
}

#[test]
fn at_offers_people_who_can_read_it_then_work_items_near_it_open_ones_first() {
    let mut snap = chat_world(OWNER);
    // Footer is done; the logo (done already) stays after open ones.
    snap.tasks.get_mut(&uid(12)).unwrap().lane_id = uid(DONE);
    let general = snap.channels[&uid(GENERAL)].clone();
    let pool = chat::mention_people(&snap, &general);
    let all = chat::suggestions(&snap, &pool, Some(uid(WEB)), "");
    assert_eq!(all[..2], [chat::Suggestion::Person(uid(MEMBER)), chat::Suggestion::Person(uid(VIEWER))]);
    let tasks: Vec<String> = all[2..]
        .iter()
        .map(|s| match s {
            chat::Suggestion::Task(id) => ob_client_ref(&snap, *id),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(tasks.len(), chat::SUGGEST_TASKS);
    assert!(tasks[..2].iter().all(|r| ["WEB-1", "WEB-3"].contains(&r.as_str())), "open ones first: {tasks:?}");
    assert!(tasks[2..].iter().all(|r| ["WEB-2", "WEB-4"].contains(&r.as_str())), "{tasks:?}");

    // By name or email, folding Arabic; by id or title.
    assert_eq!(chat::suggestions(&snap, &pool, None, "vera"), [chat::Suggestion::Person(uid(VIEWER))]);
    assert_eq!(chat::suggestions(&snap, &pool, None, "omar.member@"), [chat::Suggestion::Person(uid(MEMBER))]);
    assert_eq!(chat::suggestions(&snap, &pool, None, "web-3"), [chat::Suggestion::Task(uid(13))]);
    assert_eq!(chat::suggestions(&snap, &pool, None, "الصفحه"), [chat::Suggestion::Task(uid(13))]);
    assert_eq!(chat::suggestions(&snap, &pool, None, "sec-1"), [chat::Suggestion::Task(uid(21))]);
    // A guest is offered only what they can see.
    let guest = chat_world(GUEST);
    assert!(chat::suggestions(&guest, &[], None, "sec").is_empty());

    // Picking writes the name, or the id.
    let (text, named) = chat::insertion(&snap, chat::Suggestion::Person(uid(VIEWER))).unwrap();
    assert_eq!(text, "@Vera Viewer");
    assert_eq!(named.unwrap().stored, ob_shared::chat::person_mention(uid(VIEWER), "Vera Viewer"));
    assert_eq!(chat::insertion(&snap, chat::Suggestion::Task(uid(13))), Some(("@WEB-3".into(), None)));
}

fn ob_client_ref(snap: &ob_shared::records::Snapshot, task: uuid::Uuid) -> String {
    crate::query::task_ref(snap, &snap.tasks[&task])
}

#[test]
fn a_work_item_lists_the_notes_that_mention_it_and_refs_resolve_by_key() {
    let mut snap = chat_world(OWNER);
    snap.tasks.get_mut(&uid(11)).unwrap().notes = "Blocked by @WEB-3, not `@WEB-3`".into();
    snap.tasks.get_mut(&uid(12)).unwrap().notes = "see @WEB-30 and @WEB-3.".into();
    snap.tasks.get_mut(&uid(14)).unwrap().notes = "@WEB-3".into();
    snap.tasks.get_mut(&uid(14)).unwrap().archived_at = Some(t0());
    snap.tasks.get_mut(&uid(13)).unwrap().notes = "@WEB-3 myself".into();
    let target = snap.tasks[&uid(13)].clone();
    let ids: Vec<uuid::Uuid> = chat::mentioned_in_notes(&snap, &target).iter().map(|t| t.id).collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&uid(11)) && ids.contains(&uid(12)), "not archived ones, not itself");
    assert_eq!(chat::task_by_ref(&snap, "WEB", 3).map(|t| t.id), Some(uid(13)));
    assert_eq!(chat::task_by_ref(&snap, "WEB", 99), None);
    assert_eq!(chat::task_by_ref(&chat_world(GUEST), "SEC", 1), None, "a project the guest can't see");
}

#[test]
fn the_new_line_goes_above_the_first_message_by_someone_else_after_the_mark() {
    let shown = |m: MessageRecord| crate::chat::ShownMessage { record: m, sending: false };
    let ms: Vec<_> = vec![
        shown(message(GENERAL, 1, MEMBER, "old")),
        shown(message(GENERAL, 2, OWNER, "mine")),
        shown(message(GENERAL, 3, MEMBER, "new")),
    ];
    assert_eq!(chat::first_new(&ms, 1, uid(OWNER)), Some(ms[2].record.id), "not my own");
    assert_eq!(chat::first_new(&ms, 3, uid(OWNER)), None);
}

#[test]
fn the_command_bar_asks_the_server_for_messages_with_the_words_encoded() {
    use crate::calls::{Call, query_value};
    assert_eq!(query_value("release notes"), "release%20notes");
    assert_eq!(query_value("a&b=c#d"), "a%26b%3Dc%23d");
    assert_eq!(query_value("مرحبا"), "%D9%85%D8%B1%D8%AD%D8%A8%D8%A7");
    let req = Call::Search { q: "WEB-3 مرحبا".into() }.request_in(uid(9));
    assert_eq!(req.method, reqwest::Method::GET);
    assert_eq!(req.path, format!("/workspaces/{}/search?q=WEB-3%20%D9%85%D8%B1%D8%AD%D8%A8%D8%A7&limit=8", uid(9)));
}

#[test]
fn a_work_items_sheet_asks_the_server_which_messages_mention_it() {
    use crate::calls::Call;
    let req = Call::TaskMentions { task: uid(7) }.request_in(uid(9));
    assert_eq!(req.method, reqwest::Method::GET);
    assert_eq!(req.path, format!("/tasks/{}/mentions", uid(7)));
    assert!(req.body.is_none());
}

#[test]
fn every_message_event_is_counted_even_in_channels_not_open_so_mention_lists_can_be_read_again() {
    let mut s = live(OWNER);
    let start = s.message_events();
    s.receive(ev(11, "message.created", &message(LEADS, 1, MEMBER, "about @WEB-3")), t0());
    assert_eq!(s.message_events(), start + 1, "a channel that isn't open counts too");
    let mut edited = message(LEADS, 1, MEMBER, "about nothing");
    edited.edited_at = Some(t0() + Duration::hours(1));
    s.receive(ev(12, "message.updated", &edited), t0());
    let mut deleted = message(LEADS, 1, MEMBER, "");
    deleted.deleted_at = Some(t0() + Duration::hours(2));
    s.receive(ev(13, "message.deleted", &deleted), t0());
    assert_eq!(s.message_events(), start + 3);
    // A reload may have missed any number of them.
    s.receive(Update::Snapshot(Box::new(chat_world(OWNER))), t0());
    assert_eq!(s.message_events(), start + 4);
}

#[test]
fn notes_suggest_everyone_who_can_see_the_project_and_write_people_by_name() {
    use crate::chat::Suggestion;
    use crate::fixtures::{SECRET, VIEWER, WEB};
    let s = live(OWNER);
    let snap = s.shown().unwrap();
    let ids = |project: u128| -> Vec<uuid::Uuid> {
        chat::note_people(snap, uid(project)).iter().map(|p| p.id).collect::<Vec<_>>()
    };
    // The open project: every member, oneself too, and the guest who is on it.
    let web = ids(WEB);
    for who in [OWNER, MEMBER, GUEST, VIEWER] {
        assert!(web.contains(&uid(who)), "{who} can see WEB");
    }
    // The private one: only who can see it.
    assert_eq!(ids(SECRET), vec![uid(OWNER)]);

    // As in a message: a person goes in by name, standing for their mention; a work item by id.
    let named = ob_shared::chat::Named::person(uid(MEMBER), "Omar Member");
    assert_eq!(
        chat::insertion(snap, Suggestion::Person(uid(MEMBER))),
        Some(("@Omar Member".into(), Some(named.clone())))
    );
    assert_eq!(named.stored, ob_shared::chat::person_mention(uid(MEMBER), "Omar Member"));
    assert_eq!(chat::insertion(snap, Suggestion::Task(uid(11))), Some(("@WEB-1".into(), None)));
}
