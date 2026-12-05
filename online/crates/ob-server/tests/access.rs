//! M1.4: members, invites and access.
mod common;

use common::{PASSWORD, World, id};
use ob_server::testing::test_database;
use ob_shared::access::{Level, all_combinations, project_level};
use serde_json::{Value, json};
use uuid::Uuid;

#[tokio::test]
async fn sql_and_rust_access_agree_on_every_combination() {
    let pool = test_database().await;
    let combos = all_combinations();
    assert_eq!(combos.len(), 4 * 2 * 4 * 2 * 2);
    for (person, project) in combos {
        let sql: String = sqlx::query_scalar("SELECT ob_project_level($1, $2, $3, $4, $5)")
            .bind(person.role.as_str())
            .bind(person.deactivated)
            .bind(person.project_role.map(|r| r.as_str()))
            .bind(project.visibility.as_str())
            .bind(project.archived)
            .fetch_one(&pool)
            .await
            .unwrap();
        let rust = project_level(person, project);
        assert_eq!(sql, rust.as_str(), "{person:?} {project:?}");
        let rank: i32 = sqlx::query_scalar("SELECT ob_level_rank($1)").bind(&sql).fetch_one(&pool).await.unwrap();
        assert_eq!(rank, rust as i32);
    }
    assert_eq!([Level::None as i32, Level::View as i32, Level::Edit as i32, Level::Manage as i32], [0, 1, 2, 3]);
}

#[tokio::test]
async fn guest_invite_needs_a_project() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let path = format!("/workspaces/{}/invites", w.ws);
    let err = w.owner.post::<_, Value>(&path, &json!({ "role": "guest" })).await.unwrap_err();
    assert_eq!((err.status(), err.code()), (Some(422), Some("invalid")));
    let manager = json!({ "role": "guest", "projects": [{ "project_id": p, "role": "manager" }] });
    assert_eq!(
        w.owner.post::<_, Value>(&path, &manager).await.unwrap_err().status(),
        Some(422),
        "a guest can't manage"
    );
    let ok = json!({ "role": "guest", "projects": [{ "project_id": p, "role": "viewer" }] });
    assert!(w.owner.post::<_, Value>(&path, &ok).await.is_ok());
    let missing = json!({ "role": "guest", "projects": [{ "project_id": Uuid::new_v4(), "role": "viewer" }] });
    assert_eq!(w.owner.post::<_, Value>(&path, &missing).await.unwrap_err().status(), Some(422));
    // Members can't invite.
    let (member, _) = w.join("Mia", "member", &[]).await;
    assert_eq!(member.post::<_, Value>(&path, &ok).await.unwrap_err().status(), Some(403));
}

#[tokio::test]
async fn accepting_an_invite_creates_member_and_project_rows_atomically() {
    let w = World::new().await;
    let a = id(&w.private_project(&w.owner, "Alpha").await);
    let b = id(&w.private_project(&w.owner, "Beta").await);
    let (guest, guest_id) = w.join("Gus Guest", "guest", &[(a, "editor"), (b, "viewer")]).await;
    let rows: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT project_id, role FROM project_member WHERE user_id = $1 ORDER BY role")
            .bind(guest_id)
            .fetch_all(w.server.pool())
            .await
            .unwrap();
    assert_eq!(rows, vec![(a, "editor".to_string()), (b, "viewer".to_string())]);
    let projects: Vec<Value> = guest.get(&format!("/workspaces/{}/projects", w.ws)).await.unwrap();
    assert_eq!(projects.len(), 2);

    // An invite that fails half way (a bad project row slipped in) leaves nothing behind.
    let invite: Value = w
        .owner
        .post(
            &format!("/workspaces/{}/invites", w.ws),
            &json!({ "role": "guest", "projects": [{ "project_id": a, "role": "viewer" }] }),
        )
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO invite_project (workspace_id, invite_id, project_id, role) VALUES ($1, $2, $3, 'manager')",
    )
    .bind(w.ws)
    .bind(id(&invite))
    .bind(b)
    .execute(w.server.pool())
    .await
    .unwrap();
    let users_before: i64 =
        sqlx::query_scalar("SELECT count(*) FROM app_user").fetch_one(w.server.pool()).await.unwrap();
    let err = w
        .anon()
        .post::<_, Value>(
            &format!("/invites/{}/accept", invite["token"].as_str().unwrap()),
            &json!({ "name": "Half", "email": "half@example.com", "password": PASSWORD }),
        )
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(422));
    let users_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM app_user").fetch_one(w.server.pool()).await.unwrap();
    let uses: i32 = sqlx::query_scalar("SELECT uses FROM invite WHERE id = $1")
        .bind(id(&invite))
        .fetch_one(w.server.pool())
        .await
        .unwrap();
    assert_eq!((users_before, users_after, uses), (users_before, users_before, 0));

    // A used-up invite can't be used again.
    let once: Value =
        w.owner.post(&format!("/workspaces/{}/invites", w.ws), &json!({ "role": "member" })).await.unwrap();
    let accept = |email: &'static str| {
        let anon = w.anon();
        let token = once["token"].as_str().unwrap().to_string();
        async move {
            anon.post::<_, Value>(
                &format!("/invites/{token}/accept"),
                &json!({ "name": "X", "email": email, "password": PASSWORD }),
            )
            .await
        }
    };
    assert!(accept("x1@example.com").await.is_ok());
    assert_eq!(accept("x2@example.com").await.unwrap_err().status(), Some(410));
}

#[tokio::test]
async fn guest_gets_404_for_hidden_projects() {
    let w = World::new().await;
    let shared = id(&w.private_project(&w.owner, "Shared").await);
    let hidden = id(&w.private_project(&w.owner, "Hidden").await);
    let open = id(&w.project(&w.owner, "Open").await);
    let todo = w.lane(&w.owner, hidden, "todo").await;
    let task = id(&w.task(&w.owner, todo, hidden, "Secret plan").await);
    let open_task = id(&w.task(&w.owner, w.lane(&w.owner, open, "todo").await, open, "Open plan").await);
    let (guest, _) = w.join("Gus", "guest", &[(shared, "editor")]).await;

    let listed: Vec<Value> = guest.get(&format!("/workspaces/{}/projects", w.ws)).await.unwrap();
    assert_eq!(listed.iter().map(id).collect::<Vec<_>>(), vec![shared]);
    for path in [
        format!("/projects/{hidden}"),
        format!("/projects/{open}"),
        format!("/projects/{hidden}/snapshot"),
        format!("/projects/{hidden}/tasks"),
        format!("/tasks/{task}"),
        format!("/tasks/{open_task}"),
        format!("/tasks/{task}/history"),
        format!("/workspaces/{}/tasks/by-ref/HID-1", w.ws),
        format!("/projects/{}", Uuid::new_v4()),
    ] {
        let err = guest.get::<Value>(&path).await.unwrap_err();
        assert_eq!(err.status(), Some(404), "{path}");
    }
    // Writes to hidden things answer 404 too, not 403.
    let err = guest.patch::<_, Value>(&format!("/tasks/{task}"), &json!({ "title": "Mine" })).await.unwrap_err();
    assert_eq!(err.status(), Some(404));
    let err = guest.post::<_, Value>(&format!("/projects/{hidden}/tasks"), &json!({ "title": "x" })).await.unwrap_err();
    assert_eq!(err.status(), Some(404));
    // And guests can't create projects.
    let err = guest
        .post::<_, Value>(&format!("/workspaces/{}/projects", w.ws), &json!({ "name": "Mine" }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(403));
}

#[tokio::test]
async fn viewer_gets_403_on_writes() {
    let w = World::new().await;
    let p = id(&w.private_project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, p, "todo").await;
    let task = id(&w.task(&w.owner, todo, p, "Fix header").await);
    let (viewer, _) = w.join("Vic", "guest", &[(p, "viewer")]).await;
    assert!(viewer.get::<Value>(&format!("/tasks/{task}")).await.is_ok());
    let writes: Vec<(&str, String, Value)> = vec![
        ("PATCH", format!("/tasks/{task}"), json!({ "title": "Mine" })),
        ("POST", format!("/projects/{p}/tasks"), json!({ "title": "New" })),
        ("POST", format!("/tasks/{task}/move"), json!({ "lane_id": todo })),
        ("POST", format!("/tasks/{task}/archive"), json!({})),
        ("POST", format!("/projects/{p}/lanes"), json!({ "name": "Review", "status": "doing" })),
        ("POST", format!("/projects/{p}/labels"), json!({ "name": "Bug" })),
        ("PATCH", format!("/projects/{p}"), json!({ "name": "Renamed" })),
        ("DELETE", format!("/tasks/{task}"), Value::Null),
    ];
    for (method, path, body) in writes {
        let body = if body.is_null() { None } else { Some(serde_json::to_vec(&body).unwrap()) };
        let err = viewer.send_raw(method.parse().unwrap(), &path, body).await.unwrap_err();
        assert_eq!(err.status(), Some(403), "{method} {path}");
    }
    // An editor can write but not manage.
    let (editor, _) = w.join("Eve", "member", &[(p, "editor")]).await;
    assert!(editor.patch::<_, Value>(&format!("/tasks/{task}"), &json!({ "title": "Edited" })).await.is_ok());
    let err = editor.patch::<_, Value>(&format!("/projects/{p}"), &json!({ "name": "Renamed" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    // An archived project caps edit at view.
    w.owner.post::<_, Value>(&format!("/projects/{p}/archive"), &json!({})).await.unwrap();
    let err = editor.patch::<_, Value>(&format!("/tasks/{task}"), &json!({ "title": "Again" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
}

#[tokio::test]
async fn deactivating_revokes_tokens_and_unassigns_open_tasks() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let (member, member_id) = w.join("Mia", "member", &[]).await;
    let todo = w.lane(&w.owner, p, "todo").await;
    let done = w.lane(&w.owner, p, "done").await;
    let open = id(&w.task(&w.owner, todo, p, "Open").await);
    let finished = id(&w.task(&w.owner, done, p, "Finished").await);
    for t in [open, finished] {
        w.owner.patch::<_, Value>(&format!("/tasks/{t}"), &json!({ "assignee_id": member_id })).await.unwrap();
    }
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/members/{member_id}/deactivate", w.ws), &json!({}))
        .await
        .unwrap();

    assert_eq!(member.get::<Value>("/me").await.unwrap_err().status(), Some(401));
    let live: i64 = sqlx::query_scalar("SELECT count(*) FROM auth_token WHERE user_id = $1 AND revoked_at IS NULL")
        .bind(member_id)
        .fetch_one(w.server.pool())
        .await
        .unwrap();
    assert_eq!(live, 0);
    let open: Value = w.owner.get(&format!("/tasks/{open}")).await.unwrap();
    let finished: Value = w.owner.get(&format!("/tasks/{finished}")).await.unwrap();
    assert_eq!(open["assignee_id"], Value::Null);
    assert_eq!(finished["assignee_id"], json!(member_id), "done work keeps who did it");
    let login =
        w.anon().post::<_, Value>("/auth/login", &json!({ "email": "mia@example.com", "password": PASSWORD })).await;
    assert_eq!(login.unwrap_err().status(), Some(403));
    // They stay listed, shown as deactivated.
    let people: Vec<Value> = w.owner.get(&format!("/workspaces/{}/members", w.ws)).await.unwrap();
    assert_eq!(people.iter().find(|p| id(p) == member_id).unwrap()["deactivated"], true);
    // Reactivated, they can sign in again.
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/members/{member_id}/reactivate", w.ws), &json!({}))
        .await
        .unwrap();
    assert!(
        w.anon()
            .post::<_, Value>("/auth/login", &json!({ "email": "mia@example.com", "password": PASSWORD }))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn admins_cannot_touch_the_owner() {
    let w = World::new().await;
    let (admin, admin_id) = w.join("Ada Admin", "admin", &[]).await;
    let owner = w.owner_id;
    let base = format!("/workspaces/{}/members/{owner}", w.ws);
    let err = admin.patch::<_, Value>(&base, &json!({ "role": "member" })).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    for action in ["deactivate", "password-reset"] {
        let err = admin.post::<_, Value>(&format!("{base}/{action}"), &json!({})).await.unwrap_err();
        assert_eq!(err.status(), Some(403), "{action}");
    }
    // Nobody becomes owner by a role change, and the owner can't be deactivated even by themselves.
    let err = w
        .owner
        .patch::<_, Value>(&format!("/workspaces/{}/members/{admin_id}", w.ws), &json!({ "role": "owner" }))
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(422));
    let err = w.owner.post::<_, Value>(&format!("{base}/deactivate"), &json!({})).await.unwrap_err();
    assert_eq!(err.status(), Some(403));
    // Transfer works, and the old owner becomes an admin.
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/transfer-ownership", w.ws), &json!({ "user_id": admin_id }))
        .await
        .unwrap();
    let people: Vec<Value> = admin.get(&format!("/workspaces/{}/members", w.ws)).await.unwrap();
    let role = |u: Uuid| people.iter().find(|p| id(p) == u).unwrap()["role"].clone();
    assert_eq!((role(admin_id), role(owner)), (json!("owner"), json!("admin")));
}

#[tokio::test]
async fn guests_see_only_the_people_they_share_a_project_with() {
    let w = World::new().await;
    let a = id(&w.private_project(&w.owner, "Alpha").await);
    let b = id(&w.private_project(&w.owner, "Beta").await);
    let (_, ann) = w.join("Ann", "member", &[(a, "editor")]).await;
    let (_, bob) = w.join("Bob", "member", &[(b, "editor")]).await;
    let (_, _admin) = w.join("Ada", "admin", &[]).await;
    let (guest, gus) = w.join("Gus", "guest", &[(a, "viewer")]).await;
    let people: Vec<Value> = guest.get(&format!("/workspaces/{}/members", w.ws)).await.unwrap();
    let names: Vec<&str> = people.iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert!(
        names.contains(&"Ann") && names.contains(&"Ada") && names.contains(&"Olivia Owner") && names.contains(&"Gus")
    );
    assert!(!names.contains(&"Bob"), "{names:?}");
    let _ = (ann, bob, gus);
}
