//! M4: who is online and who is typing, over the live connection. These frames carry no seq and
//! are never replayed, and each one is checked against what its reader may see, like events.
mod common;

use std::time::Duration;

use common::{World, id};
use ob_sdk::Client;
use ob_sdk::ws::Connection;
use ob_shared::records::ChannelRecord;
use ob_shared::wire::{Live, ServerFrame};
use serde_json::json;
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);
/// Long enough for a frame that would come to have come.
const QUIET: Duration = Duration::from_millis(600);

/// Connects and resumes from the head; returns the connection and who it says is online.
async fn live(w: &World, client: &Client) -> (Connection, Vec<Uuid>) {
    let mut conn = client.connect(w.ws).await.unwrap();
    let head = match tokio::time::timeout(WAIT, conn.next()).await.unwrap().unwrap() {
        ServerFrame::Hello { head_seq, .. } => head_seq,
        other => panic!("expected hello, got {other:?}"),
    };
    conn.resume(head).await.unwrap();
    let online = match next_live(&mut conn).await {
        Live::Online { users } => users,
        other => panic!("expected who is online, got {other:?}"),
    };
    (conn, online)
}

async fn next_live(conn: &mut Connection) -> Live {
    loop {
        match tokio::time::timeout(WAIT, conn.next()).await.expect("a live frame in time") {
            Ok(ServerFrame::Live { kind, data }) => return Live::parse(&kind, &data),
            Ok(_) => continue,
            Err(ended) => panic!("connection ended: {ended:?}"),
        }
    }
}

/// The live frames that come within a short while.
async fn quiet_live(conn: &mut Connection) -> Vec<Live> {
    let mut seen = Vec::new();
    while let Ok(frame) = tokio::time::timeout(QUIET, conn.next()).await {
        if let Ok(ServerFrame::Live { kind, data }) = frame {
            seen.push(Live::parse(&kind, &data));
        }
    }
    seen
}

async fn typing(conn: &mut Connection, channel: Uuid) {
    conn.send(&Live::Typing { channel_id: channel, user_id: Uuid::nil() }.to_client_frame()).await.unwrap();
}

#[tokio::test]
async fn people_are_online_while_connected_and_guests_hear_only_of_people_they_can_see() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "viewer")]).await;

    let (mut owner_conn, online) = live(&w, &w.owner).await;
    assert_eq!(online, vec![w.owner_id], "the owner sees themselves online");
    let (mut guest_conn, online) = live(&w, &guest).await;
    let mut expected = vec![w.owner_id, guest_id];
    expected.sort();
    assert_eq!(online, expected);
    assert_eq!(next_live(&mut owner_conn).await, Live::Presence { user_id: guest_id, online: true });

    // The member is hidden from the guest: the owner hears of them, the guest doesn't.
    let (member_conn, online) = live(&w, &member).await;
    assert_eq!(online.len(), 3, "a member sees everyone online");
    assert_eq!(next_live(&mut owner_conn).await, Live::Presence { user_id: member_id, online: true });
    // A second connection of the same person says nothing; closing one of two neither.
    let (second, _) = live(&w, &member).await;
    second.close().await;
    member_conn.close().await;
    assert_eq!(next_live(&mut owner_conn).await, Live::Presence { user_id: member_id, online: false });
    assert!(quiet_live(&mut owner_conn).await.is_empty());
    assert!(quiet_live(&mut guest_conn).await.is_empty(), "nothing about the member reaches the guest");
}

#[tokio::test]
async fn typing_reaches_only_people_who_can_see_the_channel_and_only_from_people_who_can() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;
    let general: ChannelRecord = member
        .post(&format!("/workspaces/{}/channels", w.ws), &json!({ "kind": "public", "name": "general" }))
        .await
        .unwrap();
    let snap: ob_shared::records::Snapshot = w.owner.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    let web_channel = snap.channels.values().find(|c| c.project_id == Some(web)).unwrap().id;

    let (mut owner_conn, _) = live(&w, &w.owner).await;
    let (mut member_conn, _) = live(&w, &member).await;
    let (mut guest_conn, _) = live(&w, &guest).await;
    quiet_live(&mut owner_conn).await;
    quiet_live(&mut member_conn).await;

    // In #general: the owner hears it; the guest, who can't see #general, doesn't; nor the typist.
    typing(&mut member_conn, general.id).await;
    assert_eq!(next_live(&mut owner_conn).await, Live::Typing { channel_id: general.id, user_id: member_id });
    assert!(quiet_live(&mut guest_conn).await.is_empty());
    assert!(quiet_live(&mut member_conn).await.is_empty());

    // In the project's channel: the guest types, the owner hears; the member (not on the private
    // project) doesn't.
    typing(&mut guest_conn, web_channel).await;
    assert_eq!(next_live(&mut owner_conn).await, Live::Typing { channel_id: web_channel, user_id: guest_id });
    assert!(quiet_live(&mut member_conn).await.is_empty());

    // Typing in a channel the typist can't see goes nowhere.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    typing(&mut guest_conn, general.id).await;
    assert!(quiet_live(&mut owner_conn).await.is_empty());
    assert!(quiet_live(&mut member_conn).await.is_empty());

    // One note a second at most from a connection.
    tokio::time::sleep(Duration::from_millis(1100)).await;
    for _ in 0..5 {
        typing(&mut member_conn, general.id).await;
    }
    let heard = quiet_live(&mut owner_conn).await;
    assert_eq!(heard, vec![Live::Typing { channel_id: general.id, user_id: member_id }]);
}

// --- Pages: one editor at a time, and the text they type, live ---

async fn page(w: &World, client: &Client, body: serde_json::Value) -> ob_shared::records::DocRecord {
    client.post(&format!("/workspaces/{}/docs", w.ws), &body).await.unwrap()
}

async fn edit(conn: &mut Connection, doc: Uuid, editing: bool) {
    conn.send(&Live::DocEdit { doc_id: doc, editing }.to_client_frame()).await.unwrap();
}

async fn type_text(conn: &mut Connection, doc: Uuid, content: &str) {
    let frame = Live::DocFrame { doc_id: doc, user_id: Uuid::nil(), content: content.into(), until: None };
    conn.send(&frame.to_client_frame()).await.unwrap();
}

/// Who holds a page's lease, from a `doc.lease` frame.
fn holder(live: &Live) -> Option<Uuid> {
    match live {
        Live::DocLease { user_id, until, .. } => {
            assert_eq!(user_id.is_some(), until.is_some(), "a holder comes with a time");
            *user_id
        }
        other => panic!("expected a lease, got {other:?}"),
    }
}

/// The text in a `doc.frame` frame, and whose it is.
fn typed(live: &Live) -> (Uuid, &str) {
    match live {
        Live::DocFrame { user_id, content, until, .. } => {
            let until = until.expect("a frame says how long its lease lasts");
            assert!(until > chrono::Utc::now() + chrono::Duration::seconds(20), "renewed by the frame");
            (*user_id, content.as_str())
        }
        other => panic!("expected typed text, got {other:?}"),
    }
}

#[tokio::test]
async fn one_person_edits_a_page_at_a_time_and_the_others_watch_their_text() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let doc = page(&w, &w.owner, json!({ "title": "Handbook" })).await.id;
    let (mut owner_conn, _) = live(&w, &w.owner).await;
    let (mut member_conn, _) = live(&w, &member).await;
    quiet_live(&mut owner_conn).await;

    // The owner asks and gets it; the member hears who.
    edit(&mut owner_conn, doc, true).await;
    assert_eq!(holder(&next_live(&mut owner_conn).await), Some(w.owner_id));
    assert_eq!(holder(&next_live(&mut member_conn).await), Some(w.owner_id));
    // The member asks too and is told who holds it; the owner hears nothing.
    edit(&mut member_conn, doc, true).await;
    assert_eq!(holder(&next_live(&mut member_conn).await), Some(w.owner_id));
    assert!(quiet_live(&mut owner_conn).await.is_empty());

    // What the owner types reaches the member, not the owner.
    type_text(&mut owner_conn, doc, "# Handbook\nكيف نعمل").await;
    assert_eq!(typed(&next_live(&mut member_conn).await), (w.owner_id, "# Handbook\nكيف نعمل"));
    assert!(quiet_live(&mut owner_conn).await.is_empty());
    // The member's typing doesn't count while the owner holds the lease: it goes nowhere and the
    // member is told who holds it.
    type_text(&mut member_conn, doc, "mine").await;
    assert_eq!(holder(&next_live(&mut member_conn).await), Some(w.owner_id));
    assert!(quiet_live(&mut owner_conn).await.is_empty());

    // The owner stops: the member hears it, and the member's typing takes the free lease.
    edit(&mut owner_conn, doc, false).await;
    assert_eq!(holder(&next_live(&mut member_conn).await), None);
    type_text(&mut member_conn, doc, "mine").await;
    assert_eq!(holder(&next_live(&mut member_conn).await), Some(member_id));
    assert_eq!(holder(&next_live(&mut owner_conn).await), Some(member_id));
    assert_eq!(typed(&next_live(&mut owner_conn).await), (member_id, "mine"));
    // A page's whole text fits in one frame, far past the old 64 KiB frame limit.
    let long = "ب".repeat(ob_shared::docs::MAX_DOC_BYTES / 2);
    type_text(&mut member_conn, doc, &long).await;
    assert_eq!(typed(&next_live(&mut owner_conn).await).1, long);
    // More than a page holds is dropped.
    type_text(&mut member_conn, doc, &"a".repeat(ob_shared::docs::MAX_DOC_BYTES + 1)).await;
    assert!(quiet_live(&mut owner_conn).await.is_empty());
}

#[tokio::test]
async fn a_connection_hears_who_is_editing_when_it_comes_in() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let handbook = page(&w, &w.owner, json!({ "title": "Handbook" })).await.id;
    let plan = page(&w, &w.owner, json!({ "project_id": web, "title": "Launch plan" })).await.id;
    let (mut owner_conn, _) = live(&w, &w.owner).await;
    edit(&mut owner_conn, handbook, true).await;
    edit(&mut owner_conn, plan, true).await;
    next_live(&mut owner_conn).await;
    next_live(&mut owner_conn).await;
    // The member comes in afterwards: told of the workspace page, not of the private project's.
    let (mut member_conn, _) = live(&w, &member).await;
    let heard = quiet_live(&mut member_conn).await;
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(
        matches!(&heard[0], Live::DocLease { doc_id, user_id: Some(u), until: Some(_) } if *doc_id == handbook && *u == w.owner_id)
    );
}

#[tokio::test]
async fn page_leases_and_text_reach_only_people_who_can_see_the_page() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "viewer")]).await;
    let handbook = page(&w, &w.owner, json!({ "title": "Handbook" })).await.id;
    let plan = page(&w, &w.owner, json!({ "project_id": web, "title": "Launch plan" })).await.id;
    let (mut owner_conn, _) = live(&w, &w.owner).await;
    let (mut member_conn, _) = live(&w, &member).await;
    let (mut guest_conn, _) = live(&w, &guest).await;
    quiet_live(&mut owner_conn).await;
    quiet_live(&mut member_conn).await;

    // A workspace page: the member hears, the guest doesn't.
    type_text(&mut owner_conn, handbook, "rules").await;
    assert_eq!(holder(&next_live(&mut owner_conn).await), Some(w.owner_id));
    assert_eq!(holder(&next_live(&mut member_conn).await), Some(w.owner_id));
    assert_eq!(typed(&next_live(&mut member_conn).await).1, "rules");
    assert!(quiet_live(&mut guest_conn).await.is_empty());
    // A private project's page: the guest (a viewer there) hears, the member doesn't.
    type_text(&mut owner_conn, plan, "dates").await;
    assert_eq!(holder(&next_live(&mut owner_conn).await), Some(w.owner_id));
    assert_eq!(holder(&next_live(&mut guest_conn).await), Some(w.owner_id));
    assert_eq!(typed(&next_live(&mut guest_conn).await).1, "dates");
    assert!(quiet_live(&mut member_conn).await.is_empty());
    // Someone who may only read is told who edits, and takes nothing.
    edit(&mut owner_conn, plan, false).await;
    assert_eq!(holder(&next_live(&mut guest_conn).await), None);
    edit(&mut guest_conn, plan, true).await;
    assert_eq!(holder(&next_live(&mut guest_conn).await), None);
    type_text(&mut guest_conn, plan, "guest text").await;
    assert_eq!(holder(&next_live(&mut guest_conn).await), None);
    assert!(quiet_live(&mut owner_conn).await.is_empty());
    // Someone who can't see the page hears nothing back at all.
    type_text(&mut member_conn, plan, "x").await;
    assert!(quiet_live(&mut member_conn).await.is_empty());
    assert!(quiet_live(&mut owner_conn).await.is_empty());
    assert_eq!(guest_id, guest_id);
}

#[tokio::test]
async fn a_lease_ends_when_its_connection_closes_or_its_holder_can_no_longer_edit() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia Member", "member", &[(web, "editor")]).await;
    let doc = page(&w, &w.owner, json!({ "project_id": web, "title": "Launch plan" })).await.id;
    let (mut owner_conn, _) = live(&w, &w.owner).await;
    let (mut member_conn, _) = live(&w, &member).await;
    quiet_live(&mut owner_conn).await;

    edit(&mut member_conn, doc, true).await;
    assert_eq!(holder(&next_live(&mut owner_conn).await), Some(member_id));
    member_conn.close().await;
    // Their going offline, and the free page.
    let heard = [next_live(&mut owner_conn).await, next_live(&mut owner_conn).await];
    assert!(heard.contains(&Live::Presence { user_id: member_id, online: false }), "{heard:?}");
    assert!(heard.contains(&Live::DocLease { doc_id: doc, user_id: None, until: None }), "{heard:?}");

    // Taken off the project while editing: their next frame lets go of the lease, and they hear
    // nothing more about the page.
    let (mut member_conn, _) = live(&w, &member).await;
    quiet_live(&mut owner_conn).await;
    edit(&mut member_conn, doc, true).await;
    assert_eq!(holder(&next_live(&mut member_conn).await), Some(member_id));
    assert_eq!(holder(&next_live(&mut owner_conn).await), Some(member_id));
    w.owner.delete(&format!("/projects/{web}/members/{member_id}")).await.unwrap();
    quiet_live(&mut member_conn).await;
    type_text(&mut member_conn, doc, "still here?").await;
    assert_eq!(holder(&next_live(&mut owner_conn).await), None);
    assert!(quiet_live(&mut owner_conn).await.is_empty(), "their text went nowhere");
    assert!(quiet_live(&mut member_conn).await.is_empty());
    // And the owner can take it at once.
    edit(&mut owner_conn, doc, true).await;
    assert_eq!(holder(&next_live(&mut owner_conn).await), Some(w.owner_id));
}

#[tokio::test]
async fn the_saved_text_arrives_before_the_end_of_the_lease() {
    let w = World::new().await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let doc = page(&w, &w.owner, json!({ "title": "Handbook" })).await;
    let (mut owner_conn, _) = live(&w, &w.owner).await;
    let (mut member_conn, _) = live(&w, &member).await;
    quiet_live(&mut owner_conn).await;
    edit(&mut owner_conn, doc.id, true).await;
    next_live(&mut owner_conn).await;
    assert_eq!(holder(&next_live(&mut member_conn).await), Some(w.owner_id));

    for round in 0..5 {
        let text = format!("saved {round}");
        let base = if round == 0 { doc.version } else { doc.version + round };
        let saved: ob_shared::records::DocRecord = w
            .owner
            .put(&format!("/docs/{}/content", doc.id), &json!({ "base_version": base, "content": text }))
            .await
            .unwrap();
        assert_eq!(saved.content, text);
        edit(&mut owner_conn, doc.id, false).await;
        // On the member's connection the save's event comes first, then the free page.
        let mut saw_save = false;
        loop {
            match tokio::time::timeout(WAIT, member_conn.next()).await.unwrap().unwrap() {
                ServerFrame::Ev(ev) if ev.kind == "doc.content" => {
                    assert_eq!(ev.data["content"], text);
                    saw_save = true;
                }
                ServerFrame::Live { kind, data } => {
                    assert_eq!(holder(&Live::parse(&kind, &data)), None);
                    break;
                }
                _ => {}
            }
        }
        assert!(saw_save, "round {round}: the lease ended before the saved text arrived");
        edit(&mut owner_conn, doc.id, true).await;
        next_live(&mut owner_conn).await;
        assert_eq!(holder(&next_live(&mut member_conn).await), Some(w.owner_id));
    }
}

#[tokio::test]
async fn archiving_a_page_being_edited_frees_it_after_the_archive_arrives() {
    let w = World::new().await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let doc = page(&w, &w.owner, json!({ "title": "Handbook" })).await.id;
    let (mut owner_conn, _) = live(&w, &w.owner).await;
    let (mut member_conn, _) = live(&w, &member).await;
    quiet_live(&mut owner_conn).await;
    for round in 0..10 {
        edit(&mut owner_conn, doc, true).await;
        assert_eq!(holder(&next_live(&mut owner_conn).await), Some(w.owner_id));
        assert_eq!(holder(&next_live(&mut member_conn).await), Some(w.owner_id));
        member.post::<_, serde_json::Value>(&format!("/docs/{doc}/archive"), &json!({})).await.unwrap();
        let mut archived = false;
        loop {
            match tokio::time::timeout(WAIT, member_conn.next()).await.unwrap().unwrap() {
                ServerFrame::Ev(ev) if ev.kind == "doc.updated" => archived = !ev.data["archived_at"].is_null(),
                ServerFrame::Live { kind, data } => {
                    assert_eq!(holder(&Live::parse(&kind, &data)), None);
                    break;
                }
                _ => {}
            }
        }
        assert!(archived, "round {round}: the page was freed before its archiving arrived");
        // The owner's connection hears it too (it didn't ask), and the page can't be taken now.
        assert_eq!(holder(&next_live(&mut owner_conn).await), None);
        edit(&mut owner_conn, doc, true).await;
        assert_eq!(holder(&next_live(&mut owner_conn).await), None, "an archived page is read-only");
        member.post::<_, serde_json::Value>(&format!("/docs/{doc}/restore"), &json!({})).await.unwrap();
    }
}
