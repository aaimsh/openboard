//! Applying events to a snapshot. A pure function: the client's store and the server's tests use
//! the same code, and `snapshot + later events == later snapshot`.
use uuid::Uuid;

use crate::records::{
    AccessChange, ChannelAccess, ChannelBundle, ChannelChange, ChannelMemberRecord, ChannelRecord, Deleted, DocRecord,
    InviteRecord, LabelRecord, LaneRecord, MemberChange, MessageRecord, ModuleRecord, PinRecord, ProjectMemberRecord,
    ProjectRecord, ReadState, Snapshot, TaskRecord, WorkspaceRecord,
};
use crate::wire::{EventEnvelope, EventKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    Done,
    /// Already applied, or not this build's business.
    Ignored,
    /// Access to a project was granted: fetch its bundle.
    NeedsProject(Uuid),
    /// This person was let into a private channel or a direct message: fetch its bundle.
    NeedsChannel(Uuid),
    /// Too much changed at once (an import), or what this person may see changed in a way
    /// events don't carry (their own role, the people they may see): reload the snapshot.
    NeedsResync,
    /// The data did not have the expected shape: reload the snapshot.
    Malformed(String),
}

fn data<T: serde::de::DeserializeOwned>(ev: &EventEnvelope) -> Result<T, Applied> {
    serde_json::from_value(ev.data.clone()).map_err(|e| Applied::Malformed(format!("{}: {e}", ev.kind)))
}

pub fn apply(snap: &mut Snapshot, ev: &EventEnvelope) -> Applied {
    if ev.seq <= snap.head_seq {
        return Applied::Ignored;
    }
    let result = apply_kind(snap, ev).unwrap_or_else(|e| e);
    snap.head_seq = ev.seq;
    result
}

fn apply_kind(snap: &mut Snapshot, ev: &EventEnvelope) -> Result<Applied, Applied> {
    use EventKind as K;
    match ev.event_kind() {
        K::WorkspaceUpdated => snap.workspace = data::<WorkspaceRecord>(ev)?,
        K::MemberJoined | K::MemberUpdated => {
            let m: MemberChange = data(ev)?;
            // A new role of one's own changes what one may see everywhere (people, invites).
            let my_role_changed =
                m.user_id == snap.me && snap.people.get(&m.user_id).is_some_and(|p| p.role != m.person.role);
            snap.people.insert(m.user_id, m.person);
            if my_role_changed {
                return Ok(Applied::NeedsResync);
            }
        }
        K::AccessPeopleChanged => {
            let a: crate::records::UserRef = data(ev)?;
            return Ok(if a.user_id == snap.me { Applied::NeedsResync } else { Applied::Ignored });
        }
        K::InviteCreated | K::InviteUpdated => {
            let i: InviteRecord = data(ev)?;
            snap.invites.insert(i.id, i);
        }
        K::AccessProjectGranted => {
            let a: AccessChange = data(ev)?;
            if a.user_id == snap.me {
                return Ok(Applied::NeedsProject(a.project_id));
            }
            return Ok(Applied::Ignored);
        }
        K::AccessProjectRevoked => {
            let a: AccessChange = data(ev)?;
            if a.user_id == snap.me {
                remove_project(snap, a.project_id);
            }
        }
        K::ProjectCreated | K::ProjectUpdated => {
            let p: ProjectRecord = data(ev)?;
            snap.projects.insert(p.id, p);
        }
        K::ProjectDeleted => remove_project(snap, data::<Deleted>(ev)?.id),
        K::ProjectMemberSet => {
            let m: ProjectMemberRecord = data(ev)?;
            snap.project_members.retain(|x| !(x.project_id == m.project_id && x.user_id == m.user_id));
            snap.project_members.push(m);
            snap.project_members.sort();
        }
        K::ProjectMemberRemoved => {
            let m: AccessChange = data(ev)?;
            snap.project_members.retain(|x| !(x.project_id == m.project_id && x.user_id == m.user_id));
        }
        K::LaneCreated | K::LaneUpdated => {
            let l: LaneRecord = data(ev)?;
            snap.lanes.insert(l.id, l);
        }
        K::LaneDeleted => {
            snap.lanes.remove(&data::<Deleted>(ev)?.id);
        }
        K::LabelCreated | K::LabelUpdated => {
            let l: LabelRecord = data(ev)?;
            snap.labels.insert(l.id, l);
        }
        K::LabelDeleted => {
            let id = data::<Deleted>(ev)?.id;
            snap.labels.remove(&id);
            for t in snap.tasks.values_mut() {
                t.label_ids.retain(|l| *l != id);
            }
        }
        K::ModuleCreated | K::ModuleUpdated => {
            let m: ModuleRecord = data(ev)?;
            snap.modules.insert(m.id, m);
        }
        K::ModuleDeleted => {
            let id = data::<Deleted>(ev)?.id;
            snap.modules.remove(&id);
            snap.pins.retain(|_, p| p.item_id != id);
            for t in snap.tasks.values_mut() {
                if t.module_id == Some(id) {
                    t.module_id = None;
                }
            }
        }
        K::TaskCreated | K::TaskUpdated => {
            let t: TaskRecord = data(ev)?;
            snap.tasks.insert(t.id, t);
        }
        K::TaskDeleted => {
            let id = data::<Deleted>(ev)?.id;
            snap.tasks.remove(&id);
            snap.pins.retain(|_, p| p.item_id != id);
        }
        K::PinCreated => {
            let p: PinRecord = data(ev)?;
            snap.pins.insert(p.id, p);
        }
        K::PinDeleted => {
            snap.pins.remove(&data::<Deleted>(ev)?.id);
        }
        K::ImportDone => return Ok(Applied::NeedsResync),
        K::ChannelCreated => {
            let c: ChannelChange = data(ev)?;
            let id = c.channel.id;
            snap.channel_members.retain(|m| m.channel_id != id);
            snap.channel_members
                .extend(c.members.into_iter().map(|user_id| ChannelMemberRecord { channel_id: id, user_id }));
            snap.channel_members.sort();
            snap.reads.entry(id).or_insert_with(|| ReadState::new(id));
            snap.channels.insert(id, c.channel);
        }
        // Events about a channel this replica doesn't have yet are covered by its bundle, which
        // is on its way (or access went again).
        K::ChannelUpdated => {
            let c: ChannelRecord = data(ev)?;
            if !snap.channels.contains_key(&c.id) {
                return Ok(Applied::Ignored);
            }
            snap.channels.insert(c.id, c);
        }
        K::ChannelMemberAdded => {
            let m: ChannelMemberRecord = data(ev)?;
            if !snap.channels.contains_key(&m.channel_id) {
                return Ok(Applied::Ignored);
            }
            if !snap.channel_members.contains(&m) {
                snap.channel_members.push(m);
                snap.channel_members.sort();
            }
        }
        K::ChannelMemberRemoved => {
            let m: ChannelMemberRecord = data(ev)?;
            snap.channel_members.retain(|x| *x != m);
        }
        K::AccessChannelGranted => {
            let a: ChannelAccess = data(ev)?;
            return Ok(if a.user_id == snap.me { Applied::NeedsChannel(a.channel_id) } else { Applied::Ignored });
        }
        K::AccessChannelRevoked => {
            let a: ChannelAccess = data(ev)?;
            if a.user_id != snap.me {
                return Ok(Applied::Ignored);
            }
            remove_channel(snap, a.channel_id);
        }
        K::MessageCreated => {
            let m: MessageRecord = data(ev)?;
            let me = snap.me;
            let Some(read) = snap.reads.get_mut(&m.channel_id) else { return Ok(Applied::Ignored) };
            if m.seq <= read.newest_seq {
                // Counted already, by a bundle fetched after it.
                return Ok(Applied::Ignored);
            }
            read.newest_seq = m.seq;
            if m.author_id == me {
                // Posting reads the channel up to one's own message, the newest (the server does
                // the same).
                read.last_read_seq = m.seq;
                read.unread = 0;
                read.mentions.clear();
                read.deleted.clear();
            } else if m.seq > read.last_read_seq {
                if m.deleted_at.is_none() {
                    read.unread += 1;
                    if m.mentions.contains(&me) {
                        read.mentions.push(m.seq);
                    }
                } else {
                    // Deleted since: the server rewrote this event (see `rewrite_message_events`).
                    // It is not counted, and its deletion, which follows, is not taken off.
                    read.deleted.push(m.seq);
                    read.deleted.sort();
                }
            }
        }
        K::MessageUpdated => {
            let m: MessageRecord = data(ev)?;
            let me = snap.me;
            let Some(read) = snap.reads.get_mut(&m.channel_id) else { return Ok(Applied::Ignored) };
            if counted(read, &m, me) {
                // An edit can add or take away a mention of this person.
                let mentions_me = m.mentions.contains(&me);
                let listed = read.mentions.contains(&m.seq);
                if mentions_me && !listed {
                    read.mentions.push(m.seq);
                    read.mentions.sort();
                } else if !mentions_me && listed {
                    read.mentions.retain(|s| *s != m.seq);
                }
            }
        }
        K::MessageDeleted => {
            let m: MessageRecord = data(ev)?;
            let me = snap.me;
            let Some(read) = snap.reads.get_mut(&m.channel_id) else { return Ok(Applied::Ignored) };
            if counted(read, &m, me) {
                read.unread = (read.unread - 1).max(0);
                read.mentions.retain(|s| *s != m.seq);
                read.deleted.push(m.seq);
                read.deleted.sort();
            }
        }
        K::ChannelRead => {
            let r: ReadState = data(ev)?;
            if !snap.channels.contains_key(&r.channel_id) {
                return Ok(Applied::Ignored);
            }
            snap.reads.insert(r.channel_id, r);
        }
        K::DocCreated | K::DocUpdated | K::DocContent => {
            let d: DocRecord = data(ev)?;
            snap.docs.insert(d.id, d);
        }
        K::DocDeleted => {
            let id = data::<Deleted>(ev)?.id;
            snap.docs.remove(&id);
            snap.leases.remove(&id);
        }
        // Comments are not in the snapshot.
        K::CommentCreated | K::CommentUpdated | K::CommentDeleted | K::Unknown => return Ok(Applied::Ignored),
    }
    Ok(Applied::Done)
}

/// Counted as unread in `read` until now: by someone else, after the read mark, known, and not
/// deleted already. (A deleted message's event carries its deletion; it counted until then.)
fn counted(read: &ReadState, m: &MessageRecord, me: Uuid) -> bool {
    m.author_id != me && m.seq > read.last_read_seq && m.seq <= read.newest_seq && !read.deleted.contains(&m.seq)
}

fn remove_channel(snap: &mut Snapshot, id: Uuid) {
    snap.channels.remove(&id);
    snap.channel_members.retain(|m| m.channel_id != id);
    snap.reads.remove(&id);
}

/// Takes a project away with everything in it: lanes, labels, modules, work items, pins, its
/// channel and its pages.
pub fn remove_project(snap: &mut Snapshot, id: Uuid) {
    snap.projects.remove(&id);
    snap.project_members.retain(|m| m.project_id != id);
    snap.lanes.retain(|_, x| x.project_id != id);
    snap.labels.retain(|_, x| x.project_id != id);
    snap.modules.retain(|_, x| x.project_id != id);
    snap.tasks.retain(|_, x| x.project_id != id);
    snap.pins.retain(|_, x| x.project_id != id);
    for invite in snap.invites.values_mut() {
        invite.projects.retain(|p| p.project_id != id);
    }
    let channels: Vec<Uuid> = snap.channels.values().filter(|c| c.project_id == Some(id)).map(|c| c.id).collect();
    for channel in channels {
        remove_channel(snap, channel);
    }
    let docs: Vec<Uuid> = snap.docs.values().filter(|d| d.project_id == Some(id)).map(|d| d.id).collect();
    for doc in docs {
        snap.docs.remove(&doc);
        snap.leases.remove(&doc);
    }
}

/// Adds a project bundle fetched after access was granted.
pub fn add_bundle(snap: &mut Snapshot, bundle: crate::records::ProjectBundle) {
    let id = bundle.project.id;
    remove_project(snap, id);
    snap.projects.insert(id, bundle.project);
    snap.project_members.extend(bundle.project_members);
    snap.project_members.sort();
    snap.lanes.extend(bundle.lanes.into_iter().map(|x| (x.id, x)));
    snap.labels.extend(bundle.labels.into_iter().map(|x| (x.id, x)));
    snap.modules.extend(bundle.modules.into_iter().map(|x| (x.id, x)));
    snap.tasks.extend(bundle.tasks.into_iter().map(|x| (x.id, x)));
    if let Some(channel) = bundle.channel {
        let read = bundle.read.unwrap_or_else(|| ReadState::new(channel.id));
        snap.reads.insert(channel.id, read);
        snap.channels.insert(channel.id, channel);
    }
    snap.docs.extend(bundle.docs.into_iter().map(|d| (d.id, d)));
    snap.leases.extend(bundle.leases.into_iter().map(|l| (l.doc_id, l)));
}

/// Adds a private channel or direct message fetched after this person was let in.
pub fn add_channel_bundle(snap: &mut Snapshot, bundle: ChannelBundle) {
    let id = bundle.channel.id;
    remove_channel(snap, id);
    snap.channels.insert(id, bundle.channel);
    snap.channel_members.extend(bundle.members);
    snap.channel_members.sort();
    snap.reads.insert(id, bundle.read);
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::{DateTime, Utc};
    use serde_json::json;

    use super::*;
    use crate::model::ChannelKind;
    use crate::records::DocLease;

    fn at() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    const ME: Uuid = Uuid::from_u128(1);
    const OTHER: Uuid = Uuid::from_u128(2);
    const CH: Uuid = Uuid::from_u128(10);

    fn snapshot() -> Snapshot {
        Snapshot {
            workspace: WorkspaceRecord { id: Uuid::from_u128(99), name: "Acme".into(), slug: "acme".into() },
            head_seq: 0,
            me: ME,
            people: BTreeMap::new(),
            projects: BTreeMap::new(),
            project_members: Vec::new(),
            lanes: BTreeMap::new(),
            labels: BTreeMap::new(),
            modules: BTreeMap::new(),
            tasks: BTreeMap::new(),
            pins: BTreeMap::new(),
            invites: BTreeMap::new(),
            channels: BTreeMap::new(),
            channel_members: Vec::new(),
            reads: BTreeMap::new(),
            docs: BTreeMap::new(),
            leases: BTreeMap::new(),
        }
    }

    struct Log {
        seq: i64,
    }

    impl Log {
        fn ev(&mut self, kind: EventKind, data: serde_json::Value) -> EventEnvelope {
            self.seq += 1;
            EventEnvelope {
                seq: self.seq,
                at: at(),
                actor: None,
                scope: "channel".into(),
                scope_id: Some(CH),
                kind: kind.as_str().into(),
                data,
            }
        }
    }

    fn message(seq: i64, author: Uuid, mentions: &[Uuid]) -> MessageRecord {
        MessageRecord {
            id: Uuid::from_u128(1000 + seq as u128),
            channel_id: CH,
            seq,
            author_id: author,
            body: "hello".into(),
            mentions: mentions.to_vec(),
            created_at: at(),
            edited_at: None,
            deleted_at: None,
        }
    }

    fn channel(kind: ChannelKind) -> ChannelRecord {
        ChannelRecord {
            id: CH,
            kind,
            name: "general".into(),
            topic: String::new(),
            project_id: None,
            created_by: Some(OTHER),
            created_at: at(),
        }
    }

    #[test]
    fn messages_by_others_after_the_read_mark_are_unread_and_mentions_are_counted_apart() {
        let mut snap = snapshot();
        let mut log = Log { seq: 0 };
        let created = json!(ChannelChange { channel: channel(ChannelKind::Public), members: vec![] });
        assert_eq!(apply(&mut snap, &log.ev(EventKind::ChannelCreated, created)), Applied::Done);
        for (seq, mentions) in [(1, vec![]), (2, vec![ME]), (3, vec![OTHER])] {
            apply(&mut snap, &log.ev(EventKind::MessageCreated, json!(message(seq, OTHER, &mentions))));
        }
        let read = &snap.reads[&CH];
        assert_eq!((read.unread, read.mentions.clone()), (3, vec![2]));

        // An edit takes the mention away, another adds one.
        let mut edited = message(2, OTHER, &[]);
        edited.edited_at = Some(at());
        apply(&mut snap, &log.ev(EventKind::MessageUpdated, json!(edited)));
        apply(&mut snap, &log.ev(EventKind::MessageUpdated, json!(message(3, OTHER, &[ME]))));
        assert_eq!(snap.reads[&CH].mentions, vec![3]);

        // A deleted unread message stops counting.
        let mut deleted = message(3, OTHER, &[]);
        deleted.deleted_at = Some(at());
        apply(&mut snap, &log.ev(EventKind::MessageDeleted, json!(deleted)));
        assert_eq!((snap.reads[&CH].unread, snap.reads[&CH].mentions.len()), (2, 0));

        // Reading moves the mark; the server's counts come with it.
        let read = ReadState { last_read_seq: 3, newest_seq: 3, ..ReadState::new(CH) };
        apply(&mut snap, &log.ev(EventKind::ChannelRead, json!(read)));
        assert_eq!(snap.reads[&CH].unread, 0);
        // An edit of a read message changes nothing.
        apply(&mut snap, &log.ev(EventKind::MessageUpdated, json!(message(1, OTHER, &[ME]))));
        assert!(snap.reads[&CH].mentions.is_empty());
    }

    #[test]
    fn posting_reads_the_channel_up_to_ones_own_message() {
        let mut snap = snapshot();
        let mut log = Log { seq: 0 };
        apply(
            &mut snap,
            &log.ev(
                EventKind::ChannelCreated,
                json!(ChannelChange { channel: channel(ChannelKind::Public), members: vec![] }),
            ),
        );
        apply(&mut snap, &log.ev(EventKind::MessageCreated, json!(message(1, OTHER, &[ME]))));
        apply(&mut snap, &log.ev(EventKind::MessageCreated, json!(message(2, ME, &[]))));
        let read = &snap.reads[&CH];
        assert_eq!((read.last_read_seq, read.unread, read.mentions.len()), (2, 0, 0));
        // One's own messages never count.
        apply(
            &mut snap,
            &log.ev(EventKind::MessageDeleted, json!(MessageRecord { deleted_at: Some(at()), ..message(2, ME, &[]) })),
        );
        assert_eq!(snap.reads[&CH].unread, 0);
    }

    #[test]
    fn a_created_event_rewritten_after_its_deletion_counts_nothing_and_neither_does_the_deletion() {
        // The server rewrites a message's earlier events when it is deleted, so a client that
        // catches up gets "created" already deleted, then "deleted".
        let mut snap = snapshot();
        let mut log = Log { seq: 0 };
        let created = json!(ChannelChange { channel: channel(ChannelKind::Public), members: vec![] });
        apply(&mut snap, &log.ev(EventKind::ChannelCreated, created));
        let mut gone = message(1, OTHER, &[]);
        gone.body.clear();
        gone.deleted_at = Some(at());
        for ev in [
            log.ev(EventKind::MessageCreated, json!(gone)),
            log.ev(EventKind::MessageCreated, json!(message(2, OTHER, &[ME]))),
            log.ev(EventKind::MessageDeleted, json!(gone)),
        ] {
            apply(&mut snap, &ev);
        }
        let expected =
            ReadState { newest_seq: 2, unread: 1, mentions: vec![2], deleted: vec![1], ..ReadState::new(CH) };
        assert_eq!(snap.reads[&CH], expected, "what the server counts: one unread, the deleted one apart");
    }

    #[test]
    fn events_that_a_later_bundle_already_counted_are_not_counted_again() {
        // The person is let in at event 1; their bundle is fetched after events 2..=6, so it
        // counts them; then events 2..=6 arrive (again) and must change nothing.
        let mut log = Log { seq: 1 };
        let mut deleted = message(3, OTHER, &[ME]);
        deleted.deleted_at = Some(at());
        let events = vec![
            log.ev(EventKind::MessageCreated, json!(message(1, OTHER, &[ME]))),
            log.ev(EventKind::MessageCreated, json!(message(2, OTHER, &[]))),
            log.ev(EventKind::MessageCreated, json!(message(3, OTHER, &[ME]))),
            log.ev(EventKind::MessageDeleted, json!(deleted)),
            log.ev(EventKind::MessageUpdated, json!(message(2, OTHER, &[ME]))),
        ];
        let bundled =
            ReadState { newest_seq: 3, unread: 2, mentions: vec![1, 2], deleted: vec![3], ..ReadState::new(CH) };
        let mut snap = snapshot();
        add_channel_bundle(
            &mut snap,
            ChannelBundle {
                head_seq: 6,
                channel: channel(ChannelKind::Private),
                members: vec![],
                read: bundled.clone(),
            },
        );
        for ev in &events {
            apply(&mut snap, ev);
        }
        assert_eq!(snap.reads[&CH], bundled);

        // A read mark that comes again puts back what it said then; what followed it comes again too.
        let mut snap = snapshot();
        let bundle = ChannelBundle {
            head_seq: 6,
            channel: channel(ChannelKind::Private),
            members: vec![],
            read: bundled.clone(),
        };
        add_channel_bundle(&mut snap, bundle);
        let read_then = ReadState { last_read_seq: 1, newest_seq: 1, ..ReadState::new(CH) };
        let mut log = Log { seq: 2 };
        let again = vec![
            log.ev(EventKind::ChannelRead, json!(read_then)),
            log.ev(EventKind::MessageCreated, json!(message(2, OTHER, &[]))),
            log.ev(EventKind::MessageCreated, json!(message(3, OTHER, &[ME]))),
            log.ev(EventKind::MessageDeleted, json!(deleted)),
            log.ev(EventKind::MessageUpdated, json!(message(2, OTHER, &[ME]))),
        ];
        for ev in &again {
            apply(&mut snap, ev);
        }
        let expected = ReadState {
            last_read_seq: 1,
            newest_seq: 3,
            unread: 1,
            mentions: vec![2],
            deleted: vec![3],
            ..ReadState::new(CH)
        };
        assert_eq!(snap.reads[&CH], expected);

        // Events for a channel this replica doesn't have yet change nothing.
        let mut snap = snapshot();
        for ev in &events {
            assert_eq!(apply(&mut snap, ev), Applied::Ignored);
        }
        assert!(snap.reads.is_empty() && snap.channels.is_empty());
    }

    #[test]
    fn being_let_out_of_a_channel_removes_it_and_a_projects_channel_goes_with_the_project() {
        let mut snap = snapshot();
        let mut log = Log { seq: 0 };
        let created = ChannelChange { channel: channel(ChannelKind::Private), members: vec![ME, OTHER] };
        apply(&mut snap, &log.ev(EventKind::ChannelCreated, json!(created)));
        assert_eq!(snap.channel_members.len(), 2);
        let other_out = ChannelAccess { user_id: OTHER, channel_id: CH };
        assert_eq!(apply(&mut snap, &log.ev(EventKind::AccessChannelRevoked, json!(other_out))), Applied::Ignored);
        let me_out = ChannelAccess { user_id: ME, channel_id: CH };
        apply(&mut snap, &log.ev(EventKind::AccessChannelRevoked, json!(me_out)));
        assert!(snap.channels.is_empty() && snap.channel_members.is_empty() && snap.reads.is_empty());
        let me_in = ChannelAccess { user_id: ME, channel_id: CH };
        assert_eq!(apply(&mut snap, &log.ev(EventKind::AccessChannelGranted, json!(me_in))), Applied::NeedsChannel(CH));

        let project = Uuid::from_u128(50);
        let mut project_channel = channel(ChannelKind::Project);
        project_channel.project_id = Some(project);
        apply(
            &mut snap,
            &log.ev(EventKind::ChannelCreated, json!(ChannelChange { channel: project_channel, members: vec![] })),
        );
        apply(
            &mut snap,
            &log.ev(EventKind::AccessProjectRevoked, json!(AccessChange { user_id: ME, project_id: project })),
        );
        assert!(snap.channels.is_empty() && snap.reads.is_empty());
    }

    fn page(id: u128, project: Option<Uuid>) -> DocRecord {
        DocRecord {
            id: Uuid::from_u128(id),
            project_id: project,
            parent_id: None,
            title: "Release checklist".into(),
            content: "# Release".into(),
            version: 1,
            position: "a".into(),
            archived_at: None,
            created_by: Some(OTHER),
            created_at: at(),
            updated_by: Some(OTHER),
            updated_at: at(),
        }
    }

    #[test]
    fn pages_follow_their_events_and_go_with_their_project() {
        let mut snap = snapshot();
        let mut log = Log { seq: 0 };
        let project = Uuid::from_u128(50);
        let (ours, theirs) = (page(60, None), page(61, Some(project)));
        assert_eq!(apply(&mut snap, &log.ev(EventKind::DocCreated, json!(ours))), Applied::Done);
        apply(&mut snap, &log.ev(EventKind::DocCreated, json!(theirs)));
        let saved = DocRecord { content: "# Release\n\n- [ ] Bump".into(), version: 2, ..theirs.clone() };
        apply(&mut snap, &log.ev(EventKind::DocContent, json!(saved)));
        assert_eq!(snap.docs[&theirs.id], saved);
        let renamed = DocRecord { title: "Checklist".into(), ..saved.clone() };
        apply(&mut snap, &log.ev(EventKind::DocUpdated, json!(renamed)));
        assert_eq!(snap.docs[&theirs.id].title, "Checklist");
        snap.leases.insert(ours.id, DocLease { doc_id: ours.id, user_id: OTHER, until: at() });
        apply(&mut snap, &log.ev(EventKind::DocDeleted, json!(Deleted { id: ours.id })));
        assert!(!snap.docs.contains_key(&ours.id) && snap.leases.is_empty(), "gone, with its lease");
        // Losing the project takes its pages.
        snap.leases.insert(theirs.id, DocLease { doc_id: theirs.id, user_id: OTHER, until: at() });
        apply(
            &mut snap,
            &log.ev(EventKind::AccessProjectRevoked, json!(AccessChange { user_id: ME, project_id: project })),
        );
        assert!(snap.docs.is_empty() && snap.leases.is_empty());
    }
}
