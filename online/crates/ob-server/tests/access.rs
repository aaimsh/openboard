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

/// People, projects and channels written straight into the database, so a test can have many.
struct Seed {
    pool: sqlx::PgPool,
    ws: Uuid,
}

impl Seed {
    async fn new(pool: &sqlx::PgPool, slug: &str) -> Self {
        let ws = Uuid::new_v4();
        sqlx::query("INSERT INTO workspace (id, name, slug) VALUES ($1, $2, $2)")
            .bind(ws)
            .bind(slug)
            .execute(pool)
            .await
            .unwrap();
        Self { pool: pool.clone(), ws }
    }

    /// Someone new in this workspace, or `user` from another one.
    async fn person(&self, user: Option<Uuid>, role: &str, deactivated: bool) -> Uuid {
        let id = match user {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO app_user (id, email, email_norm, name, password_hash) VALUES ($1, $2, $2, 'Someone', '-')",
                )
                .bind(id)
                .bind(format!("{id}@example.com"))
                .execute(&self.pool)
                .await
                .unwrap();
                id
            }
        };
        sqlx::query(
            "INSERT INTO workspace_member (workspace_id, user_id, role, deactivated_at)
             VALUES ($1, $2, $3, CASE WHEN $4 THEN now() END)",
        )
        .bind(self.ws)
        .bind(id)
        .bind(role)
        .bind(deactivated)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn project(&self, key: &str, visibility: &str, archived: bool) -> Uuid {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO project (id, workspace_id, key, name, visibility, position, archived_at)
             VALUES ($1, $2, $3, $3, $4, $3, CASE WHEN $5 THEN now() END)",
        )
        .bind(id)
        .bind(self.ws)
        .bind(key)
        .bind(visibility)
        .bind(archived)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn project_member(&self, project: Uuid, user: Uuid, role: &str) {
        sqlx::query("INSERT INTO project_member (workspace_id, project_id, user_id, role) VALUES ($1, $2, $3, $4)")
            .bind(self.ws)
            .bind(project)
            .bind(user)
            .bind(role)
            .execute(&self.pool)
            .await
            .unwrap();
    }

    /// A private channel or a direct message, with these people in it.
    async fn channel(&self, kind: &str, people: &[Uuid]) {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO channel (id, workspace_id, kind, name, dm_key)
             VALUES ($1, $2, $3, CASE WHEN $3 = 'dm' THEN '' ELSE 'room ' || $1 END,
                     CASE WHEN $3 = 'dm' THEN $1::text END)",
        )
        .bind(id)
        .bind(self.ws)
        .bind(kind)
        .execute(&self.pool)
        .await
        .unwrap();
        for person in people {
            sqlx::query("INSERT INTO channel_member (workspace_id, channel_id, user_id) VALUES ($1, $2, $3)")
                .bind(self.ws)
                .bind(id)
                .bind(person)
                .execute(&self.pool)
                .await
                .unwrap();
        }
    }

    /// Whom `viewer` sees, as `ob_visible_people` answers.
    async fn people_seen(&self, viewer: Uuid) -> Vec<Uuid> {
        sqlx::query_scalar("SELECT coalesce(array_agg(p ORDER BY p), '{}') FROM ob_visible_people($1, $2) p")
            .bind(self.ws)
            .bind(viewer)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Whom `viewer` sees by the people rule, read from the rows with the Rust access rule:
    /// everyone, for the owner, admins and members; for a guest, the owner, the admins, themselves,
    /// the people who can see one of the guest's projects, and the people in the guest's private
    /// channels and direct messages. Nobody, for someone deactivated or not in the workspace.
    async fn people_by_the_rule(&self, viewer: Uuid) -> Vec<Uuid> {
        use ob_shared::access::{Person, ProjectFacts};
        use ob_shared::model::{ProjectRole, Visibility, WorkspaceRole};
        use std::collections::HashMap;
        let members: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT user_id, role, deactivated_at IS NOT NULL FROM workspace_member WHERE workspace_id = $1",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap();
        let projects: Vec<(Uuid, String, bool)> =
            sqlx::query_as("SELECT id, visibility, archived_at IS NOT NULL FROM project WHERE workspace_id = $1")
                .bind(self.ws)
                .fetch_all(&self.pool)
                .await
                .unwrap();
        let roles: HashMap<(Uuid, Uuid), String> = sqlx::query_as::<_, (Uuid, Uuid, String)>(
            "SELECT project_id, user_id, role FROM project_member WHERE workspace_id = $1",
        )
        .bind(self.ws)
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|(project, user, role)| ((project, user), role))
        .collect();
        let rooms: Vec<(Uuid, Uuid)> =
            sqlx::query_as("SELECT channel_id, user_id FROM channel_member WHERE workspace_id = $1")
                .bind(self.ws)
                .fetch_all(&self.pool)
                .await
                .unwrap();
        let Some(me) = members.iter().find(|m| m.0 == viewer) else { return vec![] };
        if me.2 {
            return vec![];
        }
        let level = |who: &(Uuid, String, bool), project: &(Uuid, String, bool), archived: bool| {
            project_level(
                Person {
                    role: WorkspaceRole::parse(&who.1).unwrap(),
                    deactivated: false,
                    project_role: roles.get(&(project.0, who.0)).map(|r| ProjectRole::parse(r).unwrap()),
                },
                ProjectFacts { visibility: Visibility::parse(&project.1).unwrap(), archived },
            )
        };
        let mut seen: Vec<Uuid> = members
            .iter()
            .filter(|other| {
                me.1 != "guest"
                    || other.1 == "owner"
                    || other.1 == "admin"
                    || other.0 == viewer
                    || projects
                        .iter()
                        .any(|p| level(me, p, p.2) != Level::None && level(other, p, false) != Level::None)
                    || rooms.iter().any(|(room, user)| {
                        *user == viewer && rooms.iter().any(|(theirs, them)| theirs == room && *them == other.0)
                    })
            })
            .map(|m| m.0)
            .collect();
        seen.sort();
        seen
    }
}

#[tokio::test]
async fn whom_each_person_sees_follows_the_people_rule() {
    let pool = test_database().await;
    let w = Seed::new(&pool, "team").await;
    let owner = w.person(None, "owner", false).await;
    let admin = w.person(None, "admin", false).await;
    let gone_admin = w.person(None, "admin", true).await;
    let ann = w.person(None, "member", false).await;
    let bob = w.person(None, "member", false).await;
    let cy = w.person(None, "member", false).await;
    let dee = w.person(None, "member", false).await;
    let gone = w.person(None, "member", true).await;
    let gus = w.person(None, "guest", false).await;
    let gail = w.person(None, "guest", false).await;
    let gil = w.person(None, "guest", false).await;
    let gwen = w.person(None, "guest", false).await;
    let gone_guest = w.person(None, "guest", true).await;
    // A guest taken off every project, in no channel.
    let gia = w.person(None, "guest", false).await;
    let open = w.project("OPEN", "open", false).await;
    let secret = w.project("SEC", "private", false).await;
    let old = w.project("OLD", "private", true).await;
    let old_open = w.project("OLDO", "open", true).await;
    let empty = w.project("NONE", "private", false).await;
    w.project_member(open, gus, "viewer").await;
    w.project_member(secret, gail, "editor").await;
    w.project_member(secret, ann, "editor").await;
    w.project_member(secret, bob, "viewer").await;
    w.project_member(old, gil, "viewer").await;
    w.project_member(old, cy, "manager").await;
    w.project_member(old, gone, "editor").await;
    w.project_member(old_open, gwen, "viewer").await;
    w.project_member(empty, admin, "manager").await;
    w.project_member(open, gone_guest, "viewer").await;
    w.channel("private", &[gil, dee]).await;
    w.channel("dm", &[gwen, gone]).await;
    w.channel("private", &[ann, bob]).await;
    w.channel("private", &[gone_guest, bob]).await;
    // Someone else's workspace, with some of the same people in it.
    let other = Seed::new(&pool, "elsewhere").await;
    let stranger = other.person(None, "owner", false).await;
    other.person(Some(gus), "member", false).await;
    let away = other.project("AWAY", "private", false).await;
    other.project_member(away, gus, "viewer").await;
    other.person(Some(dee), "guest", false).await;
    other.project_member(away, dee, "viewer").await;

    let everyone = [owner, admin, gone_admin, ann, bob, cy, dee, gone, gus, gail, gil, gwen, gone_guest, gia, stranger];
    for viewer in everyone {
        assert_eq!(w.people_seen(viewer).await, w.people_by_the_rule(viewer).await, "{viewer}");
        assert_eq!(other.people_seen(viewer).await, other.people_by_the_rule(viewer).await, "{viewer} elsewhere");
    }
    // What the rule says, by name, for the guests.
    let names = |ids: Vec<Uuid>| -> Vec<&str> {
        let all = [
            (owner, "owner"),
            (admin, "admin"),
            (gone_admin, "gone admin"),
            (ann, "ann"),
            (bob, "bob"),
            (cy, "cy"),
            (dee, "dee"),
            (gone, "gone"),
            (gus, "gus"),
            (gail, "gail"),
            (gil, "gil"),
            (gwen, "gwen"),
            (gone_guest, "gone guest"),
            (gia, "gia"),
        ];
        let mut named: Vec<&str> = ids.iter().map(|id| all.iter().find(|(a, _)| a == id).unwrap().1).collect();
        named.sort();
        named
    };
    let staff = ["admin", "gone admin", "owner"];
    let with = |more: &[&'static str]| -> Vec<&'static str> {
        let mut all: Vec<&str> = staff.iter().chain(more).copied().collect();
        all.sort();
        all
    };
    // An open project: its members see it, and so does a viewer on it, deactivated or not.
    assert_eq!(names(w.people_seen(gus).await), with(&["ann", "bob", "cy", "dee", "gone", "gone guest", "gus"]));
    assert_eq!(names(w.people_seen(gail).await), with(&["ann", "bob", "gail"]));
    // An archived project still shows who is in it; a private channel shows who is in it.
    assert_eq!(names(w.people_seen(gil).await), with(&["cy", "dee", "gil", "gone"]));
    assert_eq!(names(w.people_seen(gwen).await), with(&["ann", "bob", "cy", "dee", "gone", "gwen"]));
    assert_eq!(names(w.people_seen(gia).await), with(&["gia"]));
    assert!(w.people_seen(gone_guest).await.is_empty());
    assert_eq!(w.people_seen(ann).await.len(), 14);
}

/// Whom each guest sees is worked out before and after every change of access, inside its
/// transaction, so it has to stay quick on a big workspace: here 180 people, 30 of them guests,
/// and 150 projects. Checking a guest's projects again for each person took about 2 s here.
#[tokio::test]
async fn whom_each_guest_sees_is_quick_to_work_out_on_a_big_workspace() {
    use std::time::{Duration, Instant};
    let pool = test_database().await;
    let w = Seed::new(&pool, "big").await;
    w.person(None, "owner", false).await;
    for _ in 0..2 {
        w.person(None, "admin", false).await;
    }
    let mut members = Vec::new();
    for _ in 0..147 {
        members.push(w.person(None, "member", false).await);
    }
    let mut guests = Vec::new();
    for _ in 0..30 {
        guests.push(w.person(None, "guest", false).await);
    }
    let mut private = Vec::new();
    for i in 0..150 {
        let visibility = if i % 3 == 0 { "private" } else { "open" };
        let project = w.project(&format!("P{i}"), visibility, i % 10 == 9).await;
        if visibility == "private" {
            for k in 0..3 {
                w.project_member(project, members[(i * 7 + k) % members.len()], "editor").await;
            }
            private.push(project);
        }
    }
    for (g, guest) in guests.iter().enumerate() {
        w.project_member(private[(2 * g) % private.len()], *guest, "viewer").await;
        w.project_member(private[(2 * g + 1) % private.len()], *guest, "editor").await;
        if g < 20 {
            w.channel("private", &[*guest, members[g], members[g + 1]]).await;
        } else {
            w.channel("dm", &[*guest, members[g]]).await;
        }
    }

    let mut conn = pool.acquire().await.unwrap();
    let views = ob_server::access::people_views(&mut conn, w.ws, &[]).await.unwrap();
    assert_eq!(views.len(), guests.len());
    let mut fastest = Duration::MAX;
    for _ in 0..3 {
        let started = Instant::now();
        ob_server::access::people_views(&mut conn, w.ws, &[]).await.unwrap();
        fastest = fastest.min(started.elapsed());
    }
    assert!(fastest < Duration::from_millis(250), "whom each guest sees took {fastest:?}");
    // One person's view, as taken for each person connected when someone comes online: a guest's,
    // and a member's, which reads no projects at all.
    for (viewer, seen) in [(guests[0], members[0]), (members[0], guests[0])] {
        let mut fastest = Duration::MAX;
        for _ in 0..3 {
            let started = Instant::now();
            let sees: bool = sqlx::query_scalar("SELECT $3 IN (SELECT ob_visible_people($1, $2))")
                .bind(w.ws)
                .bind(viewer)
                .bind(seen)
                .fetch_one(&mut *conn)
                .await
                .unwrap();
            assert!(sees);
            fastest = fastest.min(started.elapsed());
        }
        assert!(fastest < Duration::from_millis(30), "one view took {fastest:?}");
    }
}
