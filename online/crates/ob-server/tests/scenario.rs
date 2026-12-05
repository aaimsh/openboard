//! M1.9: end-to-end scenarios through the SDK, and the server's limits.
mod common;

use std::time::Duration;

use common::{World, id};
use ob_sdk::sync::{Step, Synced};
use ob_sdk::ws::Connection;
use ob_shared::records::Snapshot;
use reqwest::Method;
use serde_json::{Value, json};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

/// Applies frames until `done` holds for the replica.
async fn pump(synced: &mut Synced, conn: &mut Connection, done: impl Fn(&Snapshot) -> bool) {
    tokio::time::timeout(WAIT, async {
        while !done(&synced.snapshot) {
            match synced.step(conn).await.unwrap() {
                Step::Ended(ended) => panic!("connection ended: {ended:?}"),
                _ => continue,
            }
        }
    })
    .await
    .expect("the replica caught up in time");
}

fn has_task(s: &Snapshot, title: &str) -> bool {
    s.tasks.values().any(|t| t.title == title)
}

#[tokio::test]
async fn owner_invites_guest_restricted_to_one_project() {
    let w = World::new().await;
    let alpha = id(&w.private_project(&w.owner, "Alpha").await);
    let beta = id(&w.private_project(&w.owner, "Beta secret").await);
    let open = id(&w.project(&w.owner, "Open to members").await);
    let beta_lane = w.lane(&w.owner, beta, "todo").await;
    let open_lane = w.lane(&w.owner, open, "todo").await;
    let beta_task = w.task(&w.owner, beta_lane, beta, "Beta secret plan").await;
    let open_task = w.task(&w.owner, open_lane, open, "Open secret plan").await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(alpha, "editor")]).await;
    let head: i64 = sqlx::query_scalar("SELECT event_seq FROM workspace").fetch_one(w.server.pool()).await.unwrap();
    let mut guest_live = Synced::load(guest.clone(), w.ws).await.unwrap();
    let mut conn = guest_live.connect().await.unwrap();

    // Work goes on in every project after the guest joined.
    let alpha_lane = w.lane(&w.owner, alpha, "todo").await;
    w.task(&w.owner, beta_lane, beta, "Beta later").await;
    w.owner
        .patch::<_, Value>(&format!("/tasks/{}", id(&open_task)), &json!({ "title": "Open renamed" }))
        .await
        .unwrap();
    w.task(&w.owner, alpha_lane, alpha, "Alpha marker").await;
    pump(&mut guest_live, &mut conn, |s| has_task(s, "Alpha marker")).await;

    let hidden = [beta, open, id(&beta_task), id(&open_task)];
    let leaks = |what: &str, text: String| {
        for h in hidden {
            assert!(!text.contains(&h.to_string()), "{what} leaks {h}: {text}");
        }
        assert!(!text.contains("secret") && !text.contains("Open renamed"), "{what} leaks a name: {text}");
    };
    // By list.
    let projects: Vec<Value> = guest.get(&format!("/workspaces/{}/projects", w.ws)).await.unwrap();
    assert_eq!(projects.iter().map(id).collect::<Vec<_>>(), [alpha]);
    leaks("list", json!(projects).to_string());
    // By get: 404, the same as something that does not exist.
    for path in [
        format!("/projects/{beta}"),
        format!("/projects/{open}"),
        format!("/projects/{beta}/snapshot"),
        format!("/tasks/{}", id(&beta_task)),
        format!("/tasks/{}/history", id(&open_task)),
        format!("/projects/{}", Uuid::new_v4()),
    ] {
        let err = guest.get::<Value>(&path).await.unwrap_err();
        assert_eq!((err.status(), err.code()), (Some(404), Some("not_found")), "{path}");
    }
    let beta_key: Value = w.owner.get(&format!("/projects/{beta}")).await.unwrap();
    let by_ref = format!("/workspaces/{}/tasks/by-ref/{}-1", w.ws, beta_key["key"].as_str().unwrap());
    assert_eq!(guest.get::<Value>(&by_ref).await.unwrap_err().status(), Some(404));
    // By search.
    for q in ["secret", "beta", "plan", "renamed"] {
        let found: Value = guest.get(&format!("/workspaces/{}/search?q={q}", w.ws)).await.unwrap();
        leaks("search", found.to_string());
    }
    // By events, polled and live, and by the snapshot.
    let page: Value = guest.get(&format!("/workspaces/{}/events?after={head}", w.ws)).await.unwrap();
    leaks("events", page.to_string());
    leaks("live replica", serde_json::to_string(&guest_live.snapshot).unwrap());
    let snapshot: Value = guest.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    leaks("snapshot", snapshot.to_string());
    // The guest sees the owner and admins, and not a member outside Alpha.
    let people: Vec<Value> = guest.get(&format!("/workspaces/{}/members", w.ws)).await.unwrap();
    let ids: Vec<Uuid> = people.iter().map(id).collect();
    assert!(ids.contains(&w.owner_id) && ids.contains(&guest_id) && !ids.contains(&member_id), "{ids:?}");
    // And works in Alpha, but cannot make projects.
    w.task(&guest, alpha_lane, alpha, "Guest's own").await;
    let err = guest
        .post::<_, Value>(&format!("/workspaces/{}/projects", w.ws), &json!({ "name": "Mine" }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(403));
    // The member, by contrast, sees the open project and not the private ones.
    let projects: Vec<Value> = member.get(&format!("/workspaces/{}/projects", w.ws)).await.unwrap();
    assert_eq!(projects.iter().map(id).collect::<Vec<_>>(), [open]);
}

#[tokio::test]
async fn two_clients_converge_after_disconnect() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let todo = w.lane(&w.owner, p, "todo").await;
    let doing = w.lane(&w.owner, p, "doing").await;
    let first = w.task(&w.owner, todo, p, "First").await;

    let mut owner = Synced::load(w.owner.clone(), w.ws).await.unwrap();
    let mut mia = Synced::load(member.clone(), w.ws).await.unwrap();
    let owner_conn = owner.connect().await.unwrap();
    let mut mia_conn = mia.connect().await.unwrap();
    // The owner's connection drops; both keep working.
    owner_conn.close().await;
    w.task(&member, todo, p, "Mia's").await;
    w.owner.post::<_, Value>(&format!("/tasks/{}/move", id(&first)), &json!({ "lane_id": doing })).await.unwrap();
    member
        .patch::<_, Value>(&format!("/tasks/{}", id(&first)), &json!({ "notes": "تفاصيل", "notes_version": 0 }))
        .await
        .unwrap();
    w.owner.post::<_, Value>(&format!("/projects/{p}/labels"), &json!({ "name": "Bug" })).await.unwrap();
    w.task(&w.owner, todo, p, "Marker").await;

    let mut owner_conn = owner.connect().await.unwrap();
    pump(&mut owner, &mut owner_conn, |s| has_task(s, "Marker")).await;
    pump(&mut mia, &mut mia_conn, |s| has_task(s, "Marker")).await;
    let fresh_owner: Snapshot = w.owner.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    let fresh_mia: Snapshot = member.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    assert_eq!(owner.snapshot.tasks, fresh_owner.tasks);
    assert_eq!(owner.snapshot.labels, fresh_owner.labels);
    assert_eq!(mia.snapshot.tasks, owner.snapshot.tasks, "both see the same work");
    assert_eq!(mia.snapshot.lanes, owner.snapshot.lanes);
    assert_eq!(mia.snapshot.tasks, fresh_mia.tasks);
    assert_eq!(owner.snapshot.tasks[&id(&first)].notes, "تفاصيل");

    // An import makes every client reload, and they still agree.
    let file = include_str!("../../../../samples/sample-data.json");
    w.owner
        .send_raw(Method::POST, &format!("/workspaces/{}/import?mode=merge", w.ws), Some(file.as_bytes().to_vec()))
        .await
        .unwrap();
    pump(&mut mia, &mut mia_conn, |s| s.projects.len() > 1).await;
    pump(&mut owner, &mut owner_conn, |s| s.projects.len() > 1).await;
    assert_eq!(mia.snapshot.tasks, owner.snapshot.tasks);
}

#[tokio::test]
async fn oversized_bodies_are_rejected() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, p, "todo").await;
    let big = "x".repeat(3 * 1024 * 1024);
    let body = serde_json::to_vec(&json!({ "lane_id": todo, "title": "Big", "notes": big })).unwrap();
    let err = w.owner.send_raw(Method::POST, &format!("/projects/{p}/tasks"), Some(body)).await.unwrap_err();
    assert_eq!(err.status(), Some(413));
    // Under the limit is fine.
    let ok = json!({ "lane_id": todo, "title": "Fits", "notes": "x".repeat(1024 * 1024) });
    w.owner.post::<_, Value>(&format!("/projects/{p}/tasks"), &ok).await.unwrap();
    // Imports have a larger limit, and a limit all the same.
    let huge = vec![b' '; 21 * 1024 * 1024];
    let err = w.owner.send_raw(Method::POST, &format!("/workspaces/{}/import", w.ws), Some(huge)).await.unwrap_err();
    assert_eq!(err.status(), Some(413));
    // Nothing was written by the refused requests.
    let tasks: Vec<Value> = w.owner.get(&format!("/projects/{p}/tasks")).await.unwrap();
    assert_eq!(tasks.len(), 1);
}

#[tokio::test]
async fn client_too_old_gets_426() {
    let w = World::new().await;
    for version in ["0.0.9", "garbage"] {
        let old = w.owner.with_version(version);
        let err = old.get::<Value>(&format!("/workspaces/{}/projects", w.ws)).await.unwrap_err();
        assert_eq!((err.status(), err.code()), (Some(426), Some("client_too_old")), "{version}");
        assert!(err.to_string().contains("Update the app"), "{err}");
        let err = old.connect(w.ws).await.err().expect("the live connection is refused too");
        assert_eq!(err.status(), Some(426), "{version}");
    }
    // The current client, and tools that send no version (curl, a browser), are served.
    assert!(w.owner.get::<Value>(&format!("/workspaces/{}/projects", w.ws)).await.is_ok());
    let plain = reqwest::Client::new().get(format!("{}/api/v1/meta", w.server.base)).send().await.unwrap();
    assert_eq!(plain.status(), 200);
}
