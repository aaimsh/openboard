//! M1.7: the snapshot a client starts from, and search over what a person can see.
mod common;

use common::{World, id};
use ob_sdk::Client;
use ob_shared::records::{ProjectBundle, Snapshot};
use ob_shared::replica::{Applied, add_bundle, apply};
use ob_shared::wire::EventEnvelope;
use serde_json::{Value, json};

async fn snapshot(w: &World, client: &Client) -> Snapshot {
    client.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap()
}

/// What a client does: apply the events after its snapshot, fetching a project's bundle when
/// access to it is granted and reloading when told to. Returns (bundles, reloads).
async fn catch_up(w: &World, client: &Client, snap: &mut Snapshot) -> (usize, usize) {
    let (mut bundles, mut reloads) = (0, 0);
    'pages: loop {
        let page: Value = client.get(&format!("/workspaces/{}/events?after={}", w.ws, snap.head_seq)).await.unwrap();
        let events: Vec<EventEnvelope> = serde_json::from_value(page["events"].clone()).unwrap();
        assert!(events.len() < 500, "one page is enough for this test");
        for ev in &events {
            match apply(snap, ev) {
                Applied::Done | Applied::Ignored => {}
                Applied::NeedsProject(project) => {
                    let bundle: ProjectBundle = client.get(&format!("/projects/{project}/snapshot")).await.unwrap();
                    add_bundle(snap, bundle);
                    bundles += 1;
                }
                Applied::NeedsResync => {
                    *snap = snapshot(w, client).await;
                    reloads += 1;
                    continue 'pages;
                }
                other => panic!("{other:?} for {ev:?}"),
            }
        }
        // Events the person may not see still move their cursor.
        snap.head_seq = page["head_seq"].as_i64().unwrap();
        return (bundles, reloads);
    }
}

#[tokio::test]
async fn snapshot_plus_later_events_equals_later_snapshot() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let app = id(&w.private_project(&w.owner, "App").await);
    let gone = id(&w.project(&w.owner, "Old").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(web, "editor")]).await;
    let viewers = [("owner", w.owner.clone()), ("member", member.clone()), ("guest", guest.clone())];
    let mut before = Vec::new();
    for (_, client) in &viewers {
        before.push(snapshot(&w, client).await);
    }

    // A day's work across every kind of change.
    let todo = w.lane(&w.owner, web, "todo").await;
    let doing = w.lane(&w.owner, web, "doing").await;
    let a = w.task(&w.owner, todo, web, "تصميم الصفحة").await;
    let b = w.task(&member, todo, web, "Fix the header").await;
    let c = w.task(&guest, doing, web, "Guest's item").await;
    let label: Value = w.owner.post(&format!("/projects/{web}/labels"), &json!({ "name": "Bug" })).await.unwrap();
    let module: Value = w.owner.post(&format!("/projects/{web}/modules"), &json!({ "name": "Launch" })).await.unwrap();
    w.owner
        .patch::<_, Value>(
            &format!("/tasks/{}", id(&a)),
            &json!({ "label_ids": [id(&label)], "module_id": id(&module), "priority": "high", "assignee_id": member_id }),
        )
        .await
        .unwrap();
    member
        .patch::<_, Value>(&format!("/tasks/{}", id(&b)), &json!({ "notes": "مرحبا", "notes_version": 0 }))
        .await
        .unwrap();
    w.owner.post::<_, Value>(&format!("/tasks/{}/move", id(&b)), &json!({ "lane_id": doing })).await.unwrap();
    w.owner.post::<_, Value>(&format!("/tasks/{}/status", id(&c)), &json!({ "status": "done" })).await.unwrap();
    for client in [&w.owner, &member, &guest] {
        client
            .post::<_, Value>(&format!("/workspaces/{}/pins", w.ws), &json!({ "kind": "task", "item_id": id(&a) }))
            .await
            .unwrap();
    }
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/pins", w.ws), &json!({ "kind": "module", "item_id": id(&module) }))
        .await
        .unwrap();
    w.owner.delete(&format!("/modules/{}", id(&module))).await.unwrap();
    let review: Value =
        w.owner.post(&format!("/projects/{web}/lanes"), &json!({ "name": "Review", "status": "doing" })).await.unwrap();
    w.owner.patch::<_, Value>(&format!("/lanes/{}", id(&review)), &json!({ "status": "done" })).await.unwrap();
    w.owner.delete(&format!("/lanes/{}?move_to={todo}", id(&review))).await.unwrap();
    w.owner.delete(&format!("/labels/{}", id(&label))).await.unwrap();
    w.owner.post::<_, Value>(&format!("/tasks/{}/archive", id(&c)), &json!({})).await.unwrap();
    w.owner.delete(&format!("/tasks/{}", id(&b))).await.unwrap();
    w.owner.patch::<_, Value>(&format!("/projects/{web}"), &json!({ "name": "Site" })).await.unwrap();
    // Access moves: the guest gains App, the member loses Website when it goes private, Old goes.
    let app_todo = w.lane(&w.owner, app, "todo").await;
    w.task(&w.owner, app_todo, app, "Before the guest").await;
    w.owner
        .put::<_, Value>(&format!("/projects/{app}/members/{guest_id}"), &json!({ "role": "viewer" }))
        .await
        .unwrap();
    w.task(&w.owner, app_todo, app, "After the guest").await;
    w.owner.patch::<_, Value>(&format!("/projects/{web}"), &json!({ "visibility": "private" })).await.unwrap();
    w.owner.delete(&format!("/projects/{gone}")).await.unwrap();
    w.owner.patch::<_, Value>(&format!("/workspaces/{}", w.ws), &json!({ "name": "الفريق" })).await.unwrap();
    w.owner
        .patch::<_, Value>(&format!("/workspaces/{}/members/{member_id}", w.ws), &json!({ "role": "admin" }))
        .await
        .unwrap();

    for ((who, client), mut snap) in viewers.iter().zip(before) {
        let start = snap.clone();
        let (bundles, reloads) = catch_up(&w, client, &mut snap).await;
        // The guest gains App; the member, made admin at the end, gains the two private projects.
        let gained = match *who {
            "guest" => 1,
            "member" => 2,
            _ => 0,
        };
        assert_eq!(bundles, gained, "{who}: projects gained");
        // The member reloads for their new role; the guest when Website goes private and the
        // member, who saw it as open, drops out of the people the guest may see.
        assert_eq!(reloads, usize::from(*who != "owner"), "{who}: reloads");
        let after = snapshot(&w, client).await;
        assert_eq!(snap.projects, after.projects, "{who}: projects");
        assert_eq!(snap.lanes, after.lanes, "{who}: lanes");
        assert_eq!(snap.labels, after.labels, "{who}: labels");
        assert_eq!(snap.modules, after.modules, "{who}: modules");
        assert_eq!(snap.tasks, after.tasks, "{who}: tasks");
        assert_eq!(snap.pins, after.pins, "{who}: pins");
        assert_eq!(snap.project_members, after.project_members, "{who}: project members");
        assert_eq!(snap.people, after.people, "{who}: people");
        assert_eq!(snap, after, "{who}");
        assert_ne!(start.tasks, after.tasks, "{who}: the work changed what they see");
    }
}

fn titles(results: &Value) -> Vec<String> {
    results["tasks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap().to_string()).collect()
}

async fn search(w: &World, client: &Client, q: &str) -> Value {
    let q = q.replace(' ', "%20");
    client.get(&format!("/workspaces/{}/search?q={q}", w.ws)).await.unwrap()
}

#[tokio::test]
async fn arabic_search_ignores_tashkeel_and_alef_forms() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "الموقع").await);
    let todo = w.lane(&w.owner, p, "todo").await;
    for title in ["إطلاق الموقع", "مُراجَعة التصميم", "تحديث الصفحة الرئيسية", "Fix the header"]
    {
        w.task(&w.owner, todo, p, title).await;
    }
    let cases = [
        ("اطلاق", "إطلاق الموقع"),                      // hamza under alef, typed without it
        ("أطلاق", "إطلاق الموقع"),                      // another alef form
        ("مراجعة", "مُراجَعة التصميم"),                 // the title has tashkeel, the query not
        ("مُراجَعَةُ", "مُراجَعة التصميم"),                 // and the other way round
        ("مراجعه", "مُراجَعة التصميم"),                 // taa marbuta typed as haa
        ("تصـــميم", "مُراجَعة التصميم"),               // tatweel
        ("الرئيسيه الصفحه", "تحديث الصفحة الرئيسية"), // every word, any order
    ];
    for (q, expected) in cases {
        assert_eq!(titles(&search(&w, &w.owner, q).await), [expected], "query {q}");
    }
    // Projects match the same way.
    let found = search(&w, &w.owner, "الموقع").await;
    assert_eq!(found["projects"][0]["id"], json!(p));
}

#[tokio::test]
async fn search_never_returns_hidden_projects() {
    let w = World::new().await;
    let hidden = id(&w.private_project(&w.owner, "Zephyr secret").await);
    let shared = id(&w.private_project(&w.owner, "Shared").await);
    let (guest, _) = w.join("Gus Guest", "guest", &[(shared, "viewer")]).await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let lane = w.lane(&w.owner, hidden, "todo").await;
    let task = w.task(&w.owner, lane, hidden, "Zephyr launch plan").await;
    w.owner
        .post::<_, Value>(&format!("/projects/{hidden}/modules"), &json!({ "name": "Zephyr module" }))
        .await
        .unwrap();
    let shared_lane = w.lane(&w.owner, shared, "todo").await;
    w.task(&w.owner, shared_lane, shared, "Zephyr in the open").await;
    let hidden_record: Value = w.owner.get(&format!("/projects/{hidden}")).await.unwrap();
    let reference = format!("{}-{}", hidden_record["key"].as_str().unwrap(), task["number"]);

    let owner = search(&w, &w.owner, "zephyr").await;
    assert_eq!(titles(&owner).len(), 2);
    assert_eq!(owner["projects"].as_array().unwrap().len(), 1);
    assert_eq!(owner["modules"].as_array().unwrap().len(), 1);
    for client in [&guest, &member] {
        for q in ["zephyr", "secret", "launch plan", "module", reference.as_str()] {
            let found = search(&w, client, q).await;
            let text = found.to_string();
            assert!(!text.contains(&hidden.to_string()), "{q}: {text}");
            assert!(!text.contains(&id(&task).to_string()), "{q}: {text}");
            assert!(!text.contains("Zephyr secret") && !text.contains("Zephyr module"), "{q}: {text}");
        }
    }
    assert_eq!(titles(&search(&w, &guest, "zephyr").await), ["Zephyr in the open"]);
    assert!(titles(&search(&w, &member, "zephyr").await).is_empty(), "Shared is private to the guest and owner");
    // The task itself answers 404, not 403, to both.
    for client in [&guest, &member] {
        let err = client.get::<Value>(&format!("/tasks/{}", id(&task))).await.unwrap_err();
        assert_eq!(err.status(), Some(404));
    }
}

#[tokio::test]
async fn workspace_name_and_audit_are_for_owner_and_admins() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let path = format!("/workspaces/{}", w.ws);
    let err = member.patch::<_, Value>(&path, &json!({ "name": "Mine" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    let err = w.owner.patch::<_, Value>(&path, &json!({ "name": "  " })).await.unwrap_err();
    assert_eq!(err.status(), Some(422));
    let renamed: Value = w.owner.patch(&path, &json!({ "name": "الفريق" })).await.unwrap();
    assert_eq!(renamed["name"], "الفريق");
    let seen: Value = member.get(&path).await.unwrap();
    assert_eq!(seen["name"], "الفريق", "everyone reads it");

    let audit = format!("/workspaces/{}/audit", w.ws);
    assert_eq!(member.get::<Value>(&audit).await.unwrap_err().status(), Some(403));
    w.owner.patch::<_, Value>(&format!("{path}/members/{member_id}"), &json!({ "role": "admin" })).await.unwrap();
    let entries: Vec<Value> = member.get(&audit).await.unwrap();
    let actions: Vec<&str> = entries.iter().map(|e| e["action"].as_str().unwrap()).collect();
    assert_eq!(actions[0], "member.role", "newest first: {actions:?}");
    assert!(actions.contains(&"workspace.renamed") && actions.contains(&"invite.accepted"), "{actions:?}");
    let older: Vec<Value> = member.get(&format!("{audit}?before={}&limit=1", entries[0]["id"])).await.unwrap();
    assert_eq!(older[0]["id"], entries[1]["id"]);
}
