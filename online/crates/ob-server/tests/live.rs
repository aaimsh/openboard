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
