//! M1.6: the event log and the live connection.
mod common;

use std::collections::HashSet;
use std::time::Duration;

use common::{World, id};
use ob_sdk::ws::{Connection, Ended};
use ob_server::state::Config;
use ob_server::testing::TestServer;
use ob_shared::wire::{EventEnvelope, ServerFrame};
use serde_json::{Value, json};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

async fn head(w: &World) -> i64 {
    sqlx::query_scalar("SELECT event_seq FROM workspace WHERE id = $1")
        .bind(w.ws)
        .fetch_one(w.server.pool())
        .await
        .unwrap()
}

async fn event_count(w: &World) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM event WHERE workspace_id = $1")
        .bind(w.ws)
        .fetch_one(w.server.pool())
        .await
        .unwrap()
}

/// Connects, reads `hello`, and resumes from `after` (or from the head).
async fn live(w: &World, client: &ob_sdk::Client, after: Option<i64>) -> (Connection, i64) {
    let mut conn = client.connect(w.ws).await.unwrap();
    let head_seq = match tokio::time::timeout(WAIT, conn.next()).await.unwrap().unwrap() {
        ServerFrame::Hello { head_seq, .. } => head_seq,
        other => panic!("expected hello, got {other:?}"),
    };
    conn.resume(after.unwrap_or(head_seq)).await.unwrap();
    (conn, head_seq)
}

/// Reads events until one satisfies `last`; returns them all, `last` included.
async fn events_until(conn: &mut Connection, last: impl Fn(&EventEnvelope) -> bool) -> Vec<EventEnvelope> {
    let mut seen = Vec::new();
    loop {
        match tokio::time::timeout(WAIT, conn.next()).await.expect("an event in time") {
            Ok(ServerFrame::Ev(ev)) => {
                let done = last(&ev);
                seen.push(ev);
                if done {
                    return seen;
                }
            }
            Ok(_) => {}
            Err(ended) => panic!("connection ended: {ended:?}"),
        }
    }
}

async fn polled(client: &ob_sdk::Client, ws: Uuid, after: i64) -> Vec<EventEnvelope> {
    let page: Value = client.get(&format!("/workspaces/{ws}/events?after={after}")).await.unwrap();
    serde_json::from_value(page["events"].clone()).unwrap()
}

fn mentions(ev: &EventEnvelope, id: Uuid) -> bool {
    ev.scope_id == Some(id) || ev.data.to_string().contains(&id.to_string())
}

fn is_task(ev: &EventEnvelope, title: &str) -> bool {
    ev.kind == "task.created" && ev.data["title"] == title
}

#[tokio::test]
async fn rolled_back_mutations_leave_no_events() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, p, "todo").await;
    let task = w.task(&w.owner, todo, p, "First").await;
    let (before_head, before_count) = (head(&w).await, event_count(&w).await);
    // Each of these fails inside its transaction, after some rows may have been touched.
    let refused = [
        w.owner.post::<_, Value>(&format!("/projects/{p}/tasks"), &json!({ "lane_id": todo, "title": " " })).await,
        w.owner.patch::<_, Value>(&format!("/tasks/{}", id(&task)), &json!({ "notes": "x", "notes_version": 7 })).await,
        w.owner.post::<_, Value>(&format!("/tasks/{}/move", id(&task)), &json!({ "lane_id": Uuid::new_v4() })).await,
        w.owner.post::<_, Value>(&format!("/projects/{p}/lanes"), &json!({ "name": "B2", "status": "backlog" })).await,
    ];
    for result in refused {
        assert!(result.is_err(), "{result:?}");
    }
    assert_eq!((head(&w).await, event_count(&w).await), (before_head, before_count));
    w.task(&w.owner, todo, p, "Second").await;
    assert_eq!(head(&w).await, before_head + 1);
    assert_eq!(event_count(&w).await, before_count + 1);
}

#[tokio::test]
async fn seq_is_gapless_and_in_commit_order_under_concurrency() {
    let w = World::new().await;
    let a = id(&w.project(&w.owner, "Alpha").await);
    let b = id(&w.project(&w.owner, "Beta").await);
    let lanes = [(a, w.lane(&w.owner, a, "todo").await), (b, w.lane(&w.owner, b, "todo").await)];
    let mut jobs = Vec::new();
    for i in 0..40 {
        let (project, lane) = lanes[i % 2];
        let owner = w.owner.clone();
        jobs.push(tokio::spawn(async move {
            owner
                .post::<_, Value>(
                    &format!("/projects/{project}/tasks"),
                    &json!({ "lane_id": lane, "title": format!("T{i}") }),
                )
                .await
                .unwrap()
        }));
    }
    for job in jobs {
        job.await.unwrap();
    }
    let seqs: Vec<i64> = sqlx::query_scalar("SELECT seq FROM event WHERE workspace_id = $1 ORDER BY seq")
        .bind(w.ws)
        .fetch_all(w.server.pool())
        .await
        .unwrap();
    let head = head(&w).await;
    assert_eq!(seqs, (1..=head).collect::<Vec<_>>(), "no gaps, no repeats");
    // Task numbers are taken under the project's lock in the same transaction, so in commit order
    // they rise with seq.
    let all = polled(&w.owner, w.ws, 0).await;
    for project in [a, b] {
        let numbers: Vec<i64> = all
            .iter()
            .filter(|e| e.kind == "task.created" && e.scope_id == Some(project))
            .map(|e| e.data["number"].as_i64().unwrap())
            .collect();
        assert_eq!(numbers.len(), 20);
        assert!(numbers.windows(2).all(|n| n[0] < n[1]), "{numbers:?}");
    }
}

#[tokio::test]
async fn resume_replays_missed_events() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, p, "todo").await;
    let (conn, cursor) = live(&w, &w.owner, None).await;
    conn.close().await;
    for title in ["One", "Two", "Three"] {
        w.task(&w.owner, todo, p, title).await;
    }
    let (mut conn, hello_head) = live(&w, &w.owner, Some(cursor)).await;
    assert_eq!(hello_head, cursor + 3);
    let seen = events_until(&mut conn, |e| is_task(e, "Three")).await;
    let titles: Vec<_> = seen.iter().map(|e| e.data["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["One", "Two", "Three"]);
    assert_eq!(seen.iter().map(|e| e.seq).collect::<Vec<_>>(), [cursor + 1, cursor + 2, cursor + 3]);
    // And live events keep coming on the same connection.
    w.task(&w.owner, todo, p, "Four").await;
    let live_events = events_until(&mut conn, |e| is_task(e, "Four")).await;
    assert_eq!(live_events.len(), 1);
    assert_eq!(live_events[0].seq, cursor + 4);
}

#[tokio::test]
async fn resume_from_pruned_seq_demands_resync() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, p, "todo").await;
    w.task(&w.owner, todo, p, "Old").await;
    let old_head = head(&w).await;
    sqlx::query("UPDATE event SET at = now() - interval '8 days' WHERE workspace_id = $1")
        .bind(w.ws)
        .execute(w.server.pool())
        .await
        .unwrap();
    w.task(&w.owner, todo, p, "New").await;
    let pruned = ob_server::realtime::deliver::prune(w.server.pool(), chrono::Duration::days(7)).await.unwrap();
    assert_eq!(pruned as i64, old_head);
    let head = head(&w).await;

    let (mut conn, _) = live(&w, &w.owner, Some(0)).await;
    match tokio::time::timeout(WAIT, conn.next()).await.unwrap() {
        Ok(ServerFrame::Resync { head_seq }) => assert_eq!(head_seq, head),
        other => panic!("expected resync, got {other:?}"),
    }
    // After reloading, the client resumes from the snapshot's seq and gets what follows.
    conn.resume(old_head).await.unwrap();
    let seen = events_until(&mut conn, |e| is_task(e, "New")).await;
    assert_eq!(seen.len(), 1);
    // The same rule without a socket.
    let err = w.owner.get::<Value>(&format!("/workspaces/{}/events?after=0", w.ws)).await.unwrap_err();
    assert_eq!((err.status(), err.code()), (Some(410), Some("resync")));
    let err = w.owner.get::<Value>(&format!("/workspaces/{}/events?after={}", w.ws, head + 5)).await.unwrap_err();
    assert_eq!(err.code(), Some("resync"), "a cursor past the head is from another server");
}

struct Guarded {
    w: World,
    hidden: Uuid,
    shared: Uuid,
    guest: ob_sdk::Client,
    guest_id: Uuid,
}

async fn guarded() -> Guarded {
    let w = World::new().await;
    let hidden = id(&w.private_project(&w.owner, "Hidden").await);
    let shared = id(&w.private_project(&w.owner, "Shared").await);
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(shared, "viewer")]).await;
    Guarded { w, hidden, shared, guest, guest_id }
}

#[tokio::test]
async fn guest_never_receives_hidden_project_events() {
    let g = guarded().await;
    let w = &g.w;
    let (mut conn, start) = live(w, &g.guest, Some(0)).await;
    let hidden_lane = w.lane(&w.owner, g.hidden, "todo").await;
    let shared_lane = w.lane(&w.owner, g.shared, "todo").await;
    let secret = w.task(&w.owner, hidden_lane, g.hidden, "Secret").await;
    w.owner.patch::<_, Value>(&format!("/tasks/{}", id(&secret)), &json!({ "title": "Still secret" })).await.unwrap();
    w.owner.patch::<_, Value>(&format!("/projects/{}", g.hidden), &json!({ "name": "Renamed" })).await.unwrap();
    w.owner.post::<_, Value>(&format!("/projects/{}/labels", g.hidden), &json!({ "name": "x" })).await.unwrap();
    // A member who can't see Shared is someone the guest can't see either.
    let (_, mia) = w.join("Mia", "member", &[]).await;
    w.task(&w.owner, shared_lane, g.shared, "Visible").await;

    let seen = events_until(&mut conn, |e| is_task(e, "Visible")).await;
    let polled = polled(&g.guest, w.ws, start).await;
    for ev in seen.iter().chain(&polled) {
        assert!(!mentions(ev, g.hidden), "hidden project leaked: {ev:?}");
        assert!(!mentions(ev, id(&secret)), "hidden task leaked: {ev:?}");
        assert!(!mentions(ev, mia), "an unseen person leaked: {ev:?}");
    }
    assert!(seen.iter().any(|e| is_task(e, "Visible")));
    assert!(polled.iter().any(|e| is_task(e, "Visible")));
    // The owner saw all of it.
    let all = polled_all(w).await;
    assert!(all.iter().any(|e| mentions(e, g.hidden)) && all.iter().any(|e| mentions(e, mia)));
}

async fn polled_all(w: &World) -> Vec<EventEnvelope> {
    polled(&w.owner, w.ws, 0).await
}

#[tokio::test]
async fn granting_access_emits_access_event_first() {
    let g = guarded().await;
    let w = &g.w;
    let (mut conn, _) = live(w, &g.guest, None).await;
    w.owner
        .put::<_, Value>(&format!("/projects/{}/members/{}", g.hidden, g.guest_id), &json!({ "role": "viewer" }))
        .await
        .unwrap();
    let seen = events_until(&mut conn, |e| e.kind == "project.member_set").await;
    assert_eq!(seen[0].kind, "access.project_granted", "{seen:?}");
    assert_eq!(seen[0].data["project_id"], json!(g.hidden));
    // From now on the guest receives the project's events.
    let lane = w.lane(&w.owner, g.hidden, "todo").await;
    w.task(&w.owner, lane, g.hidden, "Now visible").await;
    events_until(&mut conn, |e| is_task(e, "Now visible")).await;
}

#[tokio::test]
async fn revoking_access_stops_delivery() {
    let g = guarded().await;
    let w = &g.w;
    let path = format!("/projects/{}/members/{}", g.hidden, g.guest_id);
    w.owner.put::<_, Value>(&path, &json!({ "role": "viewer" })).await.unwrap();
    let (mut conn, _) = live(w, &g.guest, None).await;
    let hidden_lane = w.lane(&w.owner, g.hidden, "todo").await;
    w.task(&w.owner, hidden_lane, g.hidden, "Seen").await;
    events_until(&mut conn, |e| is_task(e, "Seen")).await;

    w.owner.delete(&path).await.unwrap();
    let revoked = events_until(&mut conn, |e| e.kind == "access.project_revoked").await;
    assert_eq!(revoked.last().unwrap().data["project_id"], json!(g.hidden));
    w.task(&w.owner, hidden_lane, g.hidden, "After").await;
    let shared_lane = w.lane(&w.owner, g.shared, "todo").await;
    w.task(&w.owner, shared_lane, g.shared, "Marker").await;
    let after = events_until(&mut conn, |e| is_task(e, "Marker")).await;
    assert!(after.iter().all(|e| !mentions(e, g.hidden)), "{after:?}");
}

#[tokio::test]
async fn slow_consumer_is_disconnected() {
    let config = Config { ws_queue: 4, ws_send_timeout: Duration::from_millis(300), ..Config::default() };
    let w = World::with(TestServer::start_with(config).await).await;
    let p = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, p, "todo").await;
    let task = id(&w.task(&w.owner, todo, p, "Big").await);
    // A reader that never reads.
    let (mut conn, _) = live(&w, &w.owner, None).await;
    let big = "ب".repeat(100_000);
    let mut version = 0;
    let mut sent = 0;
    for i in 0..60 {
        let notes = format!("{big}{i}");
        let t: Value = w
            .owner
            .patch(&format!("/tasks/{task}"), &json!({ "notes": notes, "notes_version": version }))
            .await
            .unwrap();
        version = t["notes_version"].as_i64().unwrap();
        sent += 1;
    }
    // Now drain: the server must have given up on this connection.
    let mut received = 0;
    let ended = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            match conn.next().await {
                Ok(ServerFrame::Ev(_)) => received += 1,
                Ok(_) => {}
                Err(ended) => return ended,
            }
        }
    })
    .await
    .expect("the server closes a slow connection");
    assert!(matches!(ended, Ended::Dropped | Ended::Closed { code: 4008, .. }), "{ended:?}");
    assert!(received < sent, "it was cut off before catching up ({received} of {sent})");
    // A new connection resumes from its cursor and gets everything.
    let (mut again, _) = live(&w, &w.owner, Some(0)).await;
    let all = events_until(&mut again, |e| {
        e.kind == "task.updated" && e.data["notes"].as_str().is_some_and(|n| n.ends_with("59"))
    })
    .await;
    let seqs: HashSet<i64> = all.iter().map(|e| e.seq).collect();
    assert_eq!(seqs.len(), all.len());
}

#[tokio::test]
async fn deactivated_person_is_signed_out_of_live_connection() {
    let w = World::new().await;
    let (mia, mia_id) = w.join("Mia", "member", &[]).await;
    let (mut conn, _) = live(&w, &mia, None).await;
    w.owner.post::<_, Value>(&format!("/workspaces/{}/members/{mia_id}/deactivate", w.ws), &json!({})).await.unwrap();
    let ended = tokio::time::timeout(WAIT, async {
        loop {
            if let Err(ended) = conn.next().await {
                return ended;
            }
        }
    })
    .await
    .expect("the connection ends");
    assert!(matches!(ended, Ended::Closed { code: 4401, .. }), "{ended:?}");
    assert!(mia.connect(w.ws).await.is_err(), "and cannot connect again");
}

/// A change's answer says which event it wrote, so a client keeps showing its change until that
/// event has reached it (no flicker back to the old state).
#[tokio::test]
async fn a_change_answers_with_the_seq_of_its_event() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let lane = w.lane(&w.owner, web, "todo").await;
    let task = id(&w.task(&w.owner, lane, web, "Header").await);
    let body = serde_json::to_vec(&json!({ "title": "Header v2" })).unwrap();
    let (_, _, seq) = w.owner.send_change(reqwest::Method::PATCH, &format!("/tasks/{task}"), Some(body)).await.unwrap();
    assert_eq!(seq, Some(head(&w).await));
    // Nothing changed: no event, no seq.
    let body = serde_json::to_vec(&json!({ "title": "Header v2" })).unwrap();
    let (_, _, seq) = w.owner.send_change(reqwest::Method::PATCH, &format!("/tasks/{task}"), Some(body)).await.unwrap();
    assert_eq!(seq, None);
    let (_, _, seq) = w.owner.send_change(reqwest::Method::GET, &format!("/tasks/{task}"), None).await.unwrap();
    assert_eq!(seq, None, "reads write no events");
}
