//! M4: chat. Channels (public, private, one per project), direct messages, messages with edits
//! and deletes, read marks, unread counts and mentions, and who may see or find any of it.
mod common;

use common::{World, id};
use ob_sdk::Client;
use ob_shared::access::{all_channel_combinations, channel_visible};
use ob_shared::chat::person_mention;
use ob_shared::records::{ChannelBundle, ChannelRecord, MessageRecord, ProjectBundle, ReadState, Snapshot};
use ob_shared::replica::{Applied, add_bundle, add_channel_bundle, apply};
use ob_shared::wire::EventEnvelope;
use serde_json::{Value, json};
use uuid::Uuid;

async fn snapshot(w: &World, client: &Client) -> Snapshot {
    client.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap()
}

async fn channel(w: &World, client: &Client, kind: &str, name: &str, members: &[Uuid]) -> ChannelRecord {
    client
        .post(&format!("/workspaces/{}/channels", w.ws), &json!({ "kind": kind, "name": name, "members": members }))
        .await
        .unwrap()
}

async fn dm(w: &World, client: &Client, with: Uuid) -> ChannelRecord {
    client.post(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": with })).await.unwrap()
}

async fn post(client: &Client, channel: Uuid, body: &str) -> MessageRecord {
    client.post(&format!("/channels/{channel}/messages"), &json!({ "body": body })).await.unwrap()
}

async fn messages(client: &Client, channel: Uuid) -> Vec<MessageRecord> {
    client.get(&format!("/channels/{channel}/messages")).await.unwrap()
}

fn project_channel(snap: &Snapshot, project: Uuid) -> &ChannelRecord {
    snap.channels.values().find(|c| c.project_id == Some(project)).expect("the project's channel")
}

fn names(snap: &Snapshot) -> Vec<String> {
    let mut names: Vec<String> = snap
        .channels
        .values()
        .map(|c| if c.kind.as_str() == "dm" { format!("dm:{}", c.id) } else { c.name.clone() })
        .collect();
    names.sort();
    names
}

async fn search(w: &World, client: &Client, q: &str) -> Value {
    client.get(&format!("/workspaces/{}/search?q={}", w.ws, q.replace(' ', "%20"))).await.unwrap()
}

async fn events_after(w: &World, client: &Client, after: i64) -> Vec<EventEnvelope> {
    let page: Value = client.get(&format!("/workspaces/{}/events?after={after}", w.ws)).await.unwrap();
    serde_json::from_value(page["events"].clone()).unwrap()
}

#[tokio::test]
async fn sql_and_rust_channel_visibility_agree_on_every_combination() {
    let w = World::new().await;
    let combos = all_channel_combinations();
    assert_eq!(combos.len(), 4 * 2 * 4 * 2 * 4);
    for (role, deactivated, facts) in combos {
        let sql: bool = sqlx::query_scalar("SELECT ob_channel_visible($1, $2, $3, $4, $5)")
            .bind(role.as_str())
            .bind(deactivated)
            .bind(facts.kind.as_str())
            .bind(facts.member)
            .bind(facts.project_level.as_str())
            .fetch_one(w.server.pool())
            .await
            .unwrap();
        assert_eq!(sql, channel_visible(role, deactivated, facts), "{role:?} {deactivated} {facts:?}");
    }
}

#[tokio::test]
async fn every_project_has_one_channel_named_after_its_key() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Personal Website").await);
    let snap = snapshot(&w, &w.owner).await;
    let c = project_channel(&snap, web);
    assert_eq!((c.kind.as_str(), c.name.as_str(), c.topic.as_str()), ("project", "pw", "Personal Website"));
    let key = snap.projects[&web].key.clone();
    assert_eq!(c.name, key.to_lowercase());

    // It follows the project's key and name.
    w.owner.patch::<_, Value>(&format!("/projects/{web}"), &json!({ "key": "WEB", "name": "Website" })).await.unwrap();
    let snap = snapshot(&w, &w.owner).await;
    let c = project_channel(&snap, web);
    assert_eq!((c.name.as_str(), c.topic.as_str()), ("web", "Website"));

    // A second one can't be made, and it can't be renamed apart from its project.
    let second = sqlx::query(
        "INSERT INTO channel (id, workspace_id, kind, name, project_id) VALUES (gen_random_uuid(), $1, 'project', 'x', $2)",
    )
    .bind(w.ws)
    .bind(web)
    .execute(w.server.pool())
    .await;
    assert!(second.is_err(), "one channel per project");
    let err = w.owner.patch::<_, Value>(&format!("/channels/{}", c.id), &json!({ "name": "other" })).await.unwrap_err();
    assert_eq!(err.status(), Some(422), "{err:?}");

    // It goes with the project.
    let channel_id = c.id;
    w.owner.delete(&format!("/projects/{web}")).await.unwrap();
    assert!(snapshot(&w, &w.owner).await.channels.is_empty());
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM channel WHERE id = $1")
        .bind(channel_id)
        .fetch_one(w.server.pool())
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn members_create_public_and_private_channels_and_guests_cannot() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (other, _) = w.join("Omar Other", "member", &[]).await;
    let (guest, _) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;

    let general = channel(&w, &member, "public", "  General ", &[]).await;
    assert_eq!((general.kind.as_str(), general.name.as_str()), ("public", "general"));
    let private = channel(&w, &member, "private", "Leadership", &[w.owner_id]).await;

    // Public: every member and admin, not guests. Private: only its people, even for the owner.
    assert!(snapshot(&w, &other).await.channels.contains_key(&general.id));
    assert!(!snapshot(&w, &guest).await.channels.contains_key(&general.id));
    let owner_snap = snapshot(&w, &w.owner).await;
    assert!(owner_snap.channels.contains_key(&private.id));
    let mut people: Vec<Uuid> =
        owner_snap.channel_members.iter().filter(|m| m.channel_id == private.id).map(|m| m.user_id).collect();
    people.sort();
    let mut expected = vec![w.owner_id, member_id];
    expected.sort();
    assert_eq!(people, expected, "the maker is in it");
    for client in [&other, &guest] {
        assert!(!snapshot(&w, client).await.channels.contains_key(&private.id));
        let err = client.get::<Value>(&format!("/channels/{}", private.id)).await.unwrap_err();
        assert_eq!(err.status(), Some(404), "hidden is not found");
        let err = client.get::<Value>(&format!("/channels/{}/messages", private.id)).await.unwrap_err();
        assert_eq!(err.status(), Some(404));
    }

    // Guests can't make channels; names can't be empty; only these two kinds are made by hand.
    let path = format!("/workspaces/{}/channels", w.ws);
    let err = guest.post::<_, Value>(&path, &json!({ "kind": "public", "name": "mine" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    let err = member.post::<_, Value>(&path, &json!({ "kind": "public", "name": " # " })).await.unwrap_err();
    assert_eq!(err.status(), Some(422));
    for kind in ["project", "dm"] {
        let err = member.post::<_, Value>(&path, &json!({ "kind": kind, "name": "x" })).await.unwrap_err();
        assert_eq!(err.status(), Some(422), "{kind}");
    }

    // The maker, the owner and admins rename it and set its topic; others can't.
    let renamed: ChannelRecord = member
        .patch(&format!("/channels/{}", general.id), &json!({ "name": "Company News", "topic": "أخبار الشركة" }))
        .await
        .unwrap();
    assert_eq!((renamed.name.as_str(), renamed.topic.as_str()), ("company-news", "أخبار الشركة"));
    let err =
        other.patch::<_, Value>(&format!("/channels/{}", general.id), &json!({ "topic": "x" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    w.owner.patch::<_, Value>(&format!("/channels/{}", general.id), &json!({ "topic": "News" })).await.unwrap();
}

#[tokio::test]
async fn a_guest_sees_and_finds_only_their_projects_channels_and_their_own_conversations() {
    let w = World::new().await;
    // Private, so the guest sees only the owner, admins and the people on it.
    let web = id(&w.private_project(&w.owner, "Website").await);
    let home = id(&w.private_project(&w.owner, "Home").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "viewer")]).await;
    let (_, other_guest) = w.join("Nora Guest", "guest", &[(home, "editor")]).await;
    let general = channel(&w, &member, "public", "general", &[]).await;
    let leads = channel(&w, &member, "private", "leads", &[w.owner_id]).await;
    let theirs = dm(&w, &member, w.owner_id).await;
    let start = snapshot(&w, &guest).await.head_seq;

    let secret = "budget numbers zebra";
    for c in [general.id, leads.id, theirs.id] {
        post(&w.owner, c, secret).await;
    }
    let snap = snapshot(&w, &w.owner).await;
    post(&w.owner, project_channel(&snap, home).id, secret).await;
    let web_channel = project_channel(&snap, web).id;
    post(&w.owner, web_channel, "launch zebra on Monday").await;

    // What the guest has: the channel of the project they're on, nothing else.
    let guest_snap = snapshot(&w, &guest).await;
    assert_eq!(guest_snap.channels.keys().copied().collect::<Vec<_>>(), vec![web_channel]);
    // They can't open, read, post in or join the others.
    for c in [general.id, leads.id, theirs.id, project_channel(&snap, home).id] {
        for path in [format!("/channels/{c}"), format!("/channels/{c}/messages")] {
            assert_eq!(guest.get::<Value>(&path).await.unwrap_err().status(), Some(404), "{path}");
        }
        let err =
            guest.post::<_, Value>(&format!("/channels/{c}/messages"), &json!({ "body": "hi" })).await.unwrap_err();
        assert_eq!(err.status(), Some(404));
        let err = guest.put::<_, Value>(&format!("/channels/{c}/members/{guest_id}"), &json!({})).await.unwrap_err();
        assert_eq!(err.status(), Some(404));
    }
    // Search finds only what they can see.
    let found = search(&w, &guest, "zebra").await;
    let bodies: Vec<&str> = found["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap()).collect();
    assert_eq!(bodies, ["launch zebra on Monday"]);
    assert_eq!(search(&w, &w.owner, "zebra").await["messages"].as_array().unwrap().len(), 5);
    // No event from the other channels reaches them.
    for ev in events_after(&w, &guest, start).await {
        assert!(ev.scope != "channel" || ev.scope_id == Some(web_channel), "{ev:?}");
        assert!(!ev.data.to_string().contains(secret), "{ev:?}");
    }

    // A guest starts a DM only with people they can see: the owner yes, an unrelated member no.
    let err = guest
        .post::<_, Value>(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": member_id }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(404), "a person they can't see is not found");
    let err = guest
        .post::<_, Value>(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": other_guest }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(404));
    let made_here = Uuid::new_v4();
    let with_owner: ChannelRecord = guest
        .post(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": w.owner_id, "id": made_here }))
        .await
        .unwrap();
    assert_eq!(with_owner.id, made_here, "made with the client's id");
    assert_eq!(dm(&w, &w.owner, guest_id).await.id, with_owner.id, "one conversation per pair");
    let again: ChannelRecord = w
        .owner
        .post(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": guest_id, "id": Uuid::new_v4() }))
        .await
        .unwrap();
    assert_eq!(again.id, with_owner.id, "an existing one is kept, whatever id is offered");
    assert!(snapshot(&w, &w.owner).await.channels.contains_key(&with_owner.id));
    // A member can message the guest; the guest then sees that member.
    assert!(!snapshot(&w, &guest).await.people.contains_key(&member_id));
    let with_member = dm(&w, &member, guest_id).await;
    let guest_snap = snapshot(&w, &guest).await;
    assert!(guest_snap.channels.contains_key(&with_member.id));
    assert!(guest_snap.people.contains_key(&member_id), "people they share a conversation with");
    // Not with oneself, nor with someone deactivated.
    let err = member
        .post::<_, Value>(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": member_id }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(422));
}

#[tokio::test]
async fn messages_count_up_in_their_channel_and_only_their_author_edits_or_deletes_them() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let general = channel(&w, &w.owner, "public", "general", &[]).await;
    let first = post(&member, general.id, "Hello **team**").await;
    let second = post(&w.owner, general.id, "مرحبا بالجميع").await;
    assert_eq!((first.seq, second.seq), (1, 2));
    assert_eq!(first.author_id, member_id);

    // A retry with the same id gives the same message.
    let id = Uuid::new_v4();
    let a: MessageRecord =
        member.post(&format!("/channels/{}/messages", general.id), &json!({ "id": id, "body": "once" })).await.unwrap();
    let b: MessageRecord =
        member.post(&format!("/channels/{}/messages", general.id), &json!({ "id": id, "body": "once" })).await.unwrap();
    assert_eq!((a.id, a.seq), (b.id, b.seq));
    assert_eq!(messages(&w.owner, general.id).await.len(), 3);
    let err = member
        .post::<_, Value>(&format!("/channels/{}/messages", general.id), &json!({ "body": "   " }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(422));

    // Edits: the author only.
    let edited: MessageRecord =
        member.patch(&format!("/messages/{}", first.id), &json!({ "body": "Hello **everyone**" })).await.unwrap();
    assert_eq!(edited.body, "Hello **everyone**");
    assert!(edited.edited_at.is_some());
    let err = w.owner.patch::<_, Value>(&format!("/messages/{}", first.id), &json!({ "body": "x" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    // Deletes: the author only; the message keeps its place and loses its text.
    let err = w.owner.delete(&format!("/messages/{}", first.id)).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    member.delete(&format!("/messages/{}", first.id)).await.unwrap();
    let list = messages(&w.owner, general.id).await;
    assert_eq!(list.iter().map(|m| m.seq).collect::<Vec<_>>(), vec![1, 2, 3]);
    assert!(list[0].deleted_at.is_some() && list[0].body.is_empty());
    let err =
        member.patch::<_, Value>(&format!("/messages/{}", first.id), &json!({ "body": "back" })).await.unwrap_err();
    assert_eq!(err.status(), Some(409), "a deleted message can't be edited");

    // Pages go back from the newest.
    for n in 0..5 {
        post(&w.owner, general.id, &format!("message {n}")).await;
    }
    let page: Vec<MessageRecord> = w.owner.get(&format!("/channels/{}/messages?limit=3", general.id)).await.unwrap();
    assert_eq!(page.iter().map(|m| m.seq).collect::<Vec<_>>(), vec![6, 7, 8]);
    let older: Vec<MessageRecord> =
        w.owner.get(&format!("/channels/{}/messages?before=6&limit=3", general.id)).await.unwrap();
    assert_eq!(older.iter().map(|m| m.seq).collect::<Vec<_>>(), vec![3, 4, 5]);
}

#[tokio::test]
async fn unread_counts_and_mentions_follow_posts_reads_edits_and_deletes() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let general = channel(&w, &w.owner, "public", "general", &[]).await;
    let read = |snap: &Snapshot| snap.reads[&general.id].clone();

    post(&w.owner, general.id, "one").await;
    let mention =
        post(&w.owner, general.id, &format!("{} look at this", person_mention(member_id, "Mia Member"))).await;
    assert_eq!(mention.mentions, vec![member_id]);
    let three = post(&w.owner, general.id, "three").await;
    let r = read(&snapshot(&w, &member).await);
    assert_eq!((r.last_read_seq, r.unread, r.mentions.clone()), (0, 3, vec![2]));
    // One's own messages are never unread.
    assert_eq!(read(&snapshot(&w, &w.owner).await).unread, 0);

    // Reading moves the mark, never back, and never past the newest message.
    let after: ReadState = member.post(&format!("/channels/{}/read", general.id), &json!({ "seq": 2 })).await.unwrap();
    assert_eq!((after.last_read_seq, after.unread, after.mentions.len()), (2, 1, 0));
    let before = snapshot(&w, &member).await.head_seq;
    let same: ReadState = member.post(&format!("/channels/{}/read", general.id), &json!({ "seq": 1 })).await.unwrap();
    assert_eq!(same.last_read_seq, 2);
    assert!(events_after(&w, &member, before).await.is_empty(), "a mark that didn't move says nothing");
    let all: ReadState = member.post(&format!("/channels/{}/read", general.id), &json!({ "seq": 99 })).await.unwrap();
    assert_eq!((all.last_read_seq, all.unread), (3, 0));
    assert_eq!(read(&snapshot(&w, &member).await), all);

    // An edit that adds a mention counts it; a delete of an unread message uncounts it.
    let four = post(&w.owner, general.id, "four").await;
    w.owner
        .patch::<_, Value>(
            &format!("/messages/{}", four.id),
            &json!({ "body": format!("four, {}", person_mention(member_id, "Mia")) }),
        )
        .await
        .unwrap();
    let r = read(&snapshot(&w, &member).await);
    assert_eq!((r.unread, r.mentions.clone()), (1, vec![4]));
    w.owner.delete(&format!("/messages/{}", four.id)).await.unwrap();
    let r = read(&snapshot(&w, &member).await);
    assert_eq!((r.unread, r.mentions.len()), (0, 0));
    // A delete of a read message changes nothing.
    w.owner.delete(&format!("/messages/{}", three.id)).await.unwrap();
    assert_eq!(read(&snapshot(&w, &member).await).unread, 0);

    // Posting reads the channel up to one's own message.
    post(&w.owner, general.id, "five").await;
    post(&w.owner, general.id, &format!("{} six", person_mention(member_id, "Mia"))).await;
    post(&member, general.id, "seven").await;
    let r = read(&snapshot(&w, &member).await);
    assert_eq!((r.last_read_seq, r.unread, r.mentions.len()), (7, 0, 0));
}

#[tokio::test]
async fn an_archived_projects_channel_is_read_only_and_its_viewers_may_post() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let (guest, _) = w.join("Gus Guest", "guest", &[(web, "viewer")]).await;
    let c = project_channel(&snapshot(&w, &w.owner).await, web).id;
    post(&guest, c, "a viewer can talk").await;
    w.owner.post::<_, Value>(&format!("/projects/{web}/archive"), &json!({})).await.unwrap();
    let err = w.owner.post::<_, Value>(&format!("/channels/{c}/messages"), &json!({ "body": "x" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    assert_eq!(messages(&guest, c).await.len(), 1, "still readable");
}

#[tokio::test]
async fn people_are_let_into_private_channels_and_leave_them() {
    let w = World::new().await;
    // Private, so the guest sees only the owner, admins and the people on it.
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (other, other_id) = w.join("Omar Other", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;
    let leads = channel(&w, &member, "private", "leads", &[]).await;
    let start = snapshot(&w, &other).await.head_seq;

    // A member of the channel lets someone in; they get word and can fetch it.
    member.put::<_, Value>(&format!("/channels/{}/members/{other_id}", leads.id), &json!({})).await.unwrap();
    let got = events_after(&w, &other, start).await;
    assert!(got.iter().any(|e| e.kind == "access.channel_granted"), "{got:?}");
    let bundle: ChannelBundle = other.get(&format!("/channels/{}", leads.id)).await.unwrap();
    assert_eq!(bundle.members.len(), 2);

    // A guest let in sees the channel and, from then on, its people.
    assert!(!snapshot(&w, &guest).await.people.contains_key(&member_id));
    member.put::<_, Value>(&format!("/channels/{}/members/{guest_id}", leads.id), &json!({})).await.unwrap();
    let guest_snap = snapshot(&w, &guest).await;
    assert!(guest_snap.channels.contains_key(&leads.id));
    assert!(guest_snap.people.contains_key(&member_id) && guest_snap.people.contains_key(&other_id));
    // A guest can't let others in.
    let err =
        guest.put::<_, Value>(&format!("/channels/{}/members/{}", leads.id, w.owner_id), &json!({})).await.unwrap_err();
    assert_eq!(err.status(), Some(403));

    // Anyone leaves; only the maker takes others out.
    let err = other.delete(&format!("/channels/{}/members/{guest_id}", leads.id)).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    other.delete(&format!("/channels/{}/members/{other_id}", leads.id)).await.unwrap();
    assert!(!snapshot(&w, &other).await.channels.contains_key(&leads.id));
    member.delete(&format!("/channels/{}/members/{guest_id}", leads.id)).await.unwrap();
    let guest_snap = snapshot(&w, &guest).await;
    assert!(!guest_snap.channels.contains_key(&leads.id));
    assert!(!guest_snap.people.contains_key(&member_id), "the shared channel was all they had");
    // Public and project channels have no member list to change.
    let general = channel(&w, &member, "public", "general", &[]).await;
    let err =
        member.put::<_, Value>(&format!("/channels/{}/members/{other_id}", general.id), &json!({})).await.unwrap_err();
    assert_eq!(err.status(), Some(422));
}

/// What a client does with chat events: apply them, fetching a project's or a channel's bundle
/// when let in, and reloading when told to.
async fn catch_up(w: &World, client: &Client, snap: &mut Snapshot) {
    'pages: loop {
        let page: Value = client.get(&format!("/workspaces/{}/events?after={}", w.ws, snap.head_seq)).await.unwrap();
        let events: Vec<EventEnvelope> = serde_json::from_value(page["events"].clone()).unwrap();
        for ev in &events {
            match apply(snap, ev) {
                Applied::Done | Applied::Ignored => {}
                Applied::NeedsProject(project) => {
                    let bundle: ProjectBundle = client.get(&format!("/projects/{project}/snapshot")).await.unwrap();
                    add_bundle(snap, bundle);
                }
                Applied::NeedsChannel(channel) => {
                    let bundle: ChannelBundle = client.get(&format!("/channels/{channel}")).await.unwrap();
                    add_channel_bundle(snap, bundle);
                }
                Applied::NeedsResync => {
                    *snap = snapshot(w, client).await;
                    continue 'pages;
                }
                other => panic!("{other:?} for {ev:?}"),
            }
        }
        snap.head_seq = page["head_seq"].as_i64().unwrap();
        return;
    }
}

#[tokio::test]
async fn snapshot_plus_chat_events_equals_later_snapshot() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let app = id(&w.private_project(&w.owner, "App").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;
    let viewers = [("owner", w.owner.clone()), ("member", member.clone()), ("guest", guest.clone())];
    let mut before = Vec::new();
    for (_, client) in &viewers {
        before.push(snapshot(&w, client).await);
    }

    let general = channel(&w, &member, "public", "general", &[]).await;
    let leads = channel(&w, &member, "private", "leads", &[w.owner_id]).await;
    let web_channel = project_channel(&snapshot(&w, &w.owner).await, web).id;
    let app_channel = project_channel(&snapshot(&w, &w.owner).await, app).id;
    post(&w.owner, general.id, &format!("{} hello", person_mention(member_id, "Mia"))).await;
    let gone = post(&member, general.id, "to be deleted").await;
    post(&guest, web_channel, &format!("{} سؤال", person_mention(w.owner_id, "Owner"))).await;
    post(&w.owner, web_channel, &format!("{} جواب", person_mention(guest_id, "Gus"))).await;
    let edited = post(&w.owner, leads.id, "draft").await;
    w.owner.patch::<_, Value>(&format!("/messages/{}", edited.id), &json!({ "body": "final" })).await.unwrap();
    member.delete(&format!("/messages/{}", gone.id)).await.unwrap();
    member.post::<_, Value>(&format!("/channels/{}/read", general.id), &json!({ "seq": 2 })).await.unwrap();
    let with_guest = dm(&w, &member, guest_id).await;
    post(&guest, with_guest.id, "hi Mia").await;
    member.put::<_, Value>(&format!("/channels/{}/members/{guest_id}", leads.id), &json!({})).await.unwrap();
    post(&member, leads.id, &format!("welcome {}", person_mention(guest_id, "Gus"))).await;
    // The guest gains App and its channel; the project's key and name change.
    post(&w.owner, app_channel, "before the guest").await;
    w.owner
        .put::<_, Value>(&format!("/projects/{app}/members/{guest_id}"), &json!({ "role": "viewer" }))
        .await
        .unwrap();
    w.owner.patch::<_, Value>(&format!("/projects/{app}"), &json!({ "key": "APP2", "name": "The App" })).await.unwrap();
    w.owner.patch::<_, Value>(&format!("/channels/{}", general.id), &json!({ "topic": "News" })).await.unwrap();
    let newer = id(&w.project(&w.owner, "Newer").await);
    post(&w.owner, project_channel(&snapshot(&w, &w.owner).await, newer).id, "new project").await;

    for ((who, client), mut snap) in viewers.iter().zip(before) {
        catch_up(&w, client, &mut snap).await;
        let after = snapshot(&w, client).await;
        assert_eq!(names(&snap), names(&after), "{who}: channels");
        assert_eq!(snap.channels, after.channels, "{who}: channels");
        assert_eq!(snap.channel_members, after.channel_members, "{who}: channel members");
        assert_eq!(snap.reads, after.reads, "{who}: reads");
        assert_eq!(snap, after, "{who}");
    }
}

#[tokio::test]
async fn an_edit_or_a_deletion_leaves_no_old_text_in_the_log_clients_catch_up_from() {
    let w = World::new().await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let general = channel(&w, &w.owner, "public", "general", &[]).await;
    let mut caught_up = snapshot(&w, &member).await;
    let start = caught_up.head_seq;
    let slip = post(&w.owner, general.id, "the door code is 4321").await;
    let draft = post(&w.owner, general.id, "first draft").await;
    w.owner.patch::<_, Value>(&format!("/messages/{}", draft.id), &json!({ "body": "final words" })).await.unwrap();
    w.owner.delete(&format!("/messages/{}", slip.id)).await.unwrap();

    let log = events_after(&w, &member, start).await;
    let text = serde_json::to_string(&log).unwrap();
    assert!(!text.contains("4321") && !text.contains("first draft"), "{text}");
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM event WHERE data::text LIKE '%4321%' OR data::text LIKE '%first draft%'",
    )
    .fetch_one(&w.server.state.pool)
    .await
    .unwrap();
    assert_eq!(stored, 0, "not in the database either");
    // Each event about a message carries it as it is now.
    let now = messages(&member, general.id).await;
    for ev in log.iter().filter(|e| e.kind.starts_with("message.")) {
        let m: MessageRecord = serde_json::from_value(ev.data.clone()).unwrap();
        assert_eq!(Some(&m), now.iter().find(|x| x.id == m.id), "{}", ev.kind);
    }
    // A client catching up counts what the server counts: one unread, the deleted one apart.
    catch_up(&w, &member, &mut caught_up).await;
    assert_eq!(caught_up, snapshot(&w, &member).await);
    let read = &caught_up.reads[&general.id];
    assert_eq!((read.unread, read.deleted.clone()), (1, vec![slip.seq]));
}

#[tokio::test]
async fn what_was_said_before_someone_could_see_a_channel_is_not_unread_for_them() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let general = channel(&w, &w.owner, "public", "general", &[]).await;
    let leads = channel(&w, &w.owner, "private", "leads", &[]).await;
    let web_channel = project_channel(&snapshot(&w, &w.owner).await, web).id;
    for c in [general.id, leads.id, web_channel] {
        post(&w.owner, c, "said before").await;
        post(&w.owner, c, "said before, again").await;
    }
    let unread = |snap: &Snapshot, c: Uuid| (snap.reads[&c].last_read_seq, snap.reads[&c].unread);

    // Joining: the public channels' history is read.
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    assert_eq!(unread(&snapshot(&w, &member).await, general.id), (2, 0));
    // Let into a private channel, or onto a project: the same.
    w.owner.put::<_, Value>(&format!("/channels/{}/members/{member_id}", leads.id), &json!({})).await.unwrap();
    w.owner
        .put::<_, Value>(&format!("/projects/{web}/members/{member_id}"), &json!({ "role": "viewer" }))
        .await
        .unwrap();
    let snap = snapshot(&w, &member).await;
    assert_eq!((unread(&snap, leads.id), unread(&snap, web_channel)), ((2, 0), (2, 0)));
    // What comes after counts.
    post(&w.owner, general.id, "news").await;
    assert_eq!(unread(&snapshot(&w, &member).await, general.id), (2, 1));

    // A guest who becomes a member gets the public channels without their history.
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "viewer")]).await;
    assert!(!snapshot(&w, &guest).await.channels.contains_key(&general.id));
    post(&w.owner, general.id, "while they were a guest").await;
    w.owner
        .patch::<_, Value>(&format!("/workspaces/{}/members/{guest_id}", w.ws), &json!({ "role": "member" }))
        .await
        .unwrap();
    assert_eq!(unread(&snapshot(&w, &guest).await, general.id), (4, 0));

    // Deactivated and back: what was said meanwhile is read.
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/members/{member_id}/deactivate", w.ws), &json!({}))
        .await
        .unwrap();
    post(&w.owner, general.id, "while they were away").await;
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/members/{member_id}/reactivate", w.ws), &json!({}))
        .await
        .unwrap();
    let member = w.sign_in("mia.member@example.com").await;
    assert_eq!(unread(&snapshot(&w, &member).await, general.id), (5, 0));
}

#[tokio::test]
async fn messages_posted_at_once_get_one_seq_each_and_a_dm_opened_by_both_at_once_is_one() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let general = channel(&w, &w.owner, "public", "general", &[]).await;
    let mut posts = Vec::new();
    for n in 0..20 {
        let client = if n % 2 == 0 { w.owner.clone() } else { member.clone() };
        let channel = general.id;
        posts.push(tokio::spawn(async move { post(&client, channel, &format!("at once {n}")).await }));
    }
    let mut seqs: Vec<i64> = Vec::new();
    for p in posts {
        seqs.push(p.await.unwrap().seq);
    }
    seqs.sort();
    assert_eq!(seqs, (1..=20).collect::<Vec<_>>());
    // Each message event came once, in seq order within the channel.
    let created: Vec<i64> = events_after(&w, &w.owner, 0)
        .await
        .into_iter()
        .filter(|e| e.kind == "message.created")
        .map(|e| e.data["seq"].as_i64().unwrap())
        .collect();
    assert_eq!(created, (1..=20).collect::<Vec<_>>());

    let path = format!("/workspaces/{}/dms", w.ws);
    let (to_member, to_owner) = (json!({ "user_id": member_id }), json!({ "user_id": w.owner_id }));
    let (a, b) = tokio::join!(
        w.owner.post::<_, ChannelRecord>(&path, &to_member),
        member.post::<_, ChannelRecord>(&path, &to_owner),
    );
    assert_eq!(a.unwrap().id, b.unwrap().id);
    let dms = snapshot(&w, &member).await.channels.values().filter(|c| c.kind.as_str() == "dm").count();
    assert_eq!(dms, 1);
}

#[tokio::test]
async fn private_channels_take_only_people_their_maker_can_see_and_mentions_only_of_people_here() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (guest, _) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (_, gone) = w.join("Tom Gone", "member", &[]).await;
    w.owner.post::<_, Value>(&format!("/workspaces/{}/members/{gone}/deactivate", w.ws), &json!({})).await.unwrap();
    let path = format!("/workspaces/{}/channels", w.ws);
    let err = member
        .post::<_, Value>(&path, &json!({ "kind": "private", "name": "x", "members": [Uuid::new_v4()] }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(404), "nobody by that id");
    let err = member
        .post::<_, Value>(&path, &json!({ "kind": "private", "name": "x", "members": [gone] }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(422), "deactivated");
    let err = member
        .post::<_, Value>(&path, &json!({ "kind": "public", "name": "x", "members": [w.owner_id] }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(422), "public channels have no list");
    let err =
        guest.post::<_, Value>(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": gone })).await.unwrap_err();
    assert_eq!(err.status(), Some(404), "the guest can't see them");
    let err =
        w.owner.post::<_, Value>(&format!("/workspaces/{}/dms", w.ws), &json!({ "user_id": gone })).await.unwrap_err();
    assert_eq!(err.status(), Some(422), "deactivated");

    // A mention of someone outside the workspace is text, not a mention.
    let general = channel(&w, &member, "public", "general", &[]).await;
    let stranger = Uuid::new_v4();
    let m = post(
        &member,
        general.id,
        &format!("{} and {}", person_mention(w.owner_id, "Olivia"), person_mention(stranger, "Nobody")),
    )
    .await;
    assert_eq!(m.mentions, vec![w.owner_id]);
    assert_eq!(snapshot(&w, &w.owner).await.reads[&general.id].mentions, vec![m.seq]);
    // A mention in code is code.
    let code = post(&member, general.id, &format!("`{}`", person_mention(w.owner_id, "Olivia"))).await;
    assert!(code.mentions.is_empty());
    // A second delete changes nothing and says nothing.
    let start = snapshot(&w, &member).await.head_seq;
    member.delete(&format!("/messages/{}", code.id)).await.unwrap();
    member.delete(&format!("/messages/{}", code.id)).await.unwrap();
    let deletes = events_after(&w, &member, start).await.into_iter().filter(|e| e.kind == "message.deleted").count();
    assert_eq!(deletes, 1);
    let _ = member_id;
}

#[tokio::test]
async fn search_finds_messages_as_people_read_them_and_never_deleted_ones() {
    let w = World::new().await;
    let (_, member_id) = w.join("Lina Haddad", "member", &[]).await;
    let general = channel(&w, &w.owner, "public", "general", &[]).await;
    post(&w.owner, general.id, &format!("{} please review the مُسَوَّدَة", person_mention(member_id, "Lina Haddad"))).await;
    let gone = post(&w.owner, general.id, "review 100% of it").await;
    post(&w.owner, general.id, "snake_case review").await;
    let bodies = |v: &Value| -> Vec<String> {
        v["messages"].as_array().unwrap().iter().map(|m| m["body"].as_str().unwrap().to_string()).collect()
    };
    // Names, not markup; Arabic without its marks.
    assert_eq!(bodies(&search(&w, &w.owner, "lina مسوده").await).len(), 1);
    assert!(bodies(&search(&w, &w.owner, "user").await).is_empty(), "the markup is not text");
    // LIKE's characters are only characters.
    assert_eq!(bodies(&search(&w, &w.owner, "100%").await), ["review 100% of it"]);
    assert_eq!(bodies(&search(&w, &w.owner, "e_c").await), ["snake_case review"]);
    assert!(bodies(&search(&w, &w.owner, "%").await).len() == 1);
    // Newest first; a deleted message is not found.
    assert_eq!(bodies(&search(&w, &w.owner, "review").await).len(), 3);
    w.owner.delete(&format!("/messages/{}", gone.id)).await.unwrap();
    assert_eq!(bodies(&search(&w, &w.owner, "review").await)[0], "snake_case review");
    assert_eq!(bodies(&search(&w, &w.owner, "review").await).len(), 2);
}

#[tokio::test]
async fn a_work_items_mentions_are_the_messages_that_mention_it_in_channels_the_reader_can_see() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let other = id(&w.private_project(&w.owner, "Other").await);
    let lane = w.lane(&w.owner, web, "todo").await;
    let task = id(&w.task(&w.owner, lane, web, "Login page").await);
    let (member, member_id) = w.join("Mia Member", "member", &[(web, "editor")]).await;
    let (guest, _) = w.join("Gus Guest", "guest", &[(web, "viewer")]).await;
    let general = channel(&w, &w.owner, "public", "general", &[]).await;
    let leads = channel(&w, &w.owner, "private", "leads", &[member_id]).await;
    let snap = snapshot(&w, &w.owner).await;
    let (web_channel, other_channel) = (project_channel(&snap, web).id, project_channel(&snap, other).id);
    let r = format!("@{}-1", snap.projects[&web].key);

    let in_general = post(&w.owner, general.id, &format!("see {r} please")).await;
    let in_leads = post(&w.owner, leads.id, &format!("{r} is late")).await;
    let in_project = post(&member, web_channel, &format!("working on {r}")).await;
    let in_other = post(&w.owner, other_channel, &format!("{r} blocks us")).await;
    // Not mentions of it: another number, code, an address.
    post(&w.owner, general.id, &format!("not these: {r}0, `{r}`, a{r}")).await;
    let gone = post(&w.owner, general.id, &format!("{r} again")).await;
    w.owner.delete(&format!("/messages/{}", gone.id)).await.unwrap();

    let path = format!("/tasks/{task}/mentions");
    let ids = |list: Vec<MessageRecord>| list.into_iter().map(|m| m.id).collect::<Vec<_>>();
    // Newest first, only where each person can read.
    assert_eq!(ids(w.owner.get(&path).await.unwrap()), vec![in_other.id, in_project.id, in_leads.id, in_general.id]);
    assert_eq!(ids(member.get(&path).await.unwrap()), vec![in_project.id, in_leads.id, in_general.id]);
    assert_eq!(ids(guest.get(&path).await.unwrap()), vec![in_project.id]);

    // A work item one can't see is not found.
    let (outsider, _) = w.join("Ola Outsider", "guest", &[(other, "viewer")]).await;
    let err = outsider.get::<Value>(&path).await.unwrap_err();
    assert_eq!(err.status(), Some(404), "{err:?}");
}
