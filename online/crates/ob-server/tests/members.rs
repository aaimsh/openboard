//! M3: members and access. What the Members, Invites, Audit log and project access screens rely
//! on: invites kept in the owner's and admins' snapshots, an audit row for every change of access
//! that says what changed, and a guest's copy of the people list that follows their projects.
mod common;

use common::{PASSWORD, World, id};
use ob_sdk::Client;
use ob_shared::model::{ProjectRole, WorkspaceRole};
use ob_shared::records::{InviteProjectRecord, InviteRecord, ProjectBundle, Snapshot};
use ob_shared::replica::{Applied, add_bundle, apply};
use ob_shared::wire::EventEnvelope;
use serde_json::{Value, json};
use uuid::Uuid;

async fn snapshot(w: &World, client: &Client) -> Snapshot {
    client.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap()
}

/// What a client does with the events after its snapshot: applies them, fetches a project's
/// bundle when access to it is granted, and reloads when told to. Returns how many reloads.
async fn catch_up(w: &World, client: &Client, snap: &mut Snapshot) -> usize {
    let mut reloads = 0;
    loop {
        let page: Value = client.get(&format!("/workspaces/{}/events?after={}", w.ws, snap.head_seq)).await.unwrap();
        let events: Vec<EventEnvelope> = serde_json::from_value(page["events"].clone()).unwrap();
        let mut reloaded = false;
        for ev in &events {
            match apply(snap, ev) {
                Applied::Done | Applied::Ignored => {}
                Applied::NeedsProject(project) => {
                    let bundle: ProjectBundle = client.get(&format!("/projects/{project}/snapshot")).await.unwrap();
                    add_bundle(snap, bundle);
                }
                Applied::NeedsChannel(channel) => panic!("no channels here, got {channel} for {ev:?}"),
                Applied::NeedsResync => {
                    *snap = snapshot(w, client).await;
                    reloads += 1;
                    reloaded = true;
                    break;
                }
                Applied::Malformed(e) => panic!("malformed event {ev:?}: {e}"),
            }
        }
        if !reloaded {
            // Events the person may not see still move their cursor.
            snap.head_seq = page["head_seq"].as_i64().unwrap();
            return reloads;
        }
    }
}

/// The audit log, newest first, as the owner reads it.
async fn audit(w: &World) -> Vec<Value> {
    w.owner.get(&format!("/workspaces/{}/audit", w.ws)).await.unwrap()
}

async fn invite(w: &World, by: &Client, role: &str, projects: &[(Uuid, &str)], max_uses: i32) -> Value {
    let projects: Vec<Value> = projects.iter().map(|(p, r)| json!({ "project_id": p, "role": r })).collect();
    by.post(
        &format!("/workspaces/{}/invites", w.ws),
        &json!({ "role": role, "projects": projects, "max_uses": max_uses }),
    )
    .await
    .unwrap()
}

async fn accept(w: &World, token: &str, name: &str) -> (Client, Uuid) {
    let email = format!("{}@example.com", name.to_lowercase().replace(' ', "."));
    let signed: Value = w
        .anon()
        .post(&format!("/invites/{token}/accept"), &json!({ "name": name, "email": email, "password": PASSWORD }))
        .await
        .unwrap();
    (w.anon().with_token(signed["token"].as_str().unwrap()), id(&signed["user"]))
}

async fn set_member(w: &World, project: Uuid, user: Uuid, role: &str) {
    w.owner.put::<_, Value>(&format!("/projects/{project}/members/{user}"), &json!({ "role": role })).await.unwrap();
}

async fn set_role(w: &World, user: Uuid, role: &str) {
    w.owner.patch::<_, Value>(&format!("/workspaces/{}/members/{user}", w.ws), &json!({ "role": role })).await.unwrap();
}

async fn set_visibility(w: &World, project: Uuid, visibility: &str) {
    w.owner.patch::<_, Value>(&format!("/projects/{project}"), &json!({ "visibility": visibility })).await.unwrap();
}

#[tokio::test]
async fn renaming_yourself_reaches_everyone_as_a_person_record() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let mut seen = snapshot(&w, &w.owner).await;
    member.patch::<_, Value>("/me", &json!({ "name": "ميا", "color": "#0ca678" })).await.unwrap();
    assert_eq!(catch_up(&w, &w.owner, &mut seen).await, 0, "no reload needed");
    let person = &seen.people[&member_id];
    assert_eq!((person.name.as_str(), person.color.as_str()), ("ميا", "#0ca678"));
    assert_eq!(person.role, WorkspaceRole::Member, "still a member");
    assert_eq!(seen, snapshot(&w, &w.owner).await);
}

#[tokio::test]
async fn owner_and_admins_keep_the_invites_and_their_uses() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let (admin, admin_id) = w.join("Ada Admin", "admin", &[]).await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let viewers = [("owner", w.owner.clone()), ("admin", admin.clone()), ("member", member.clone())];
    let mut before = Vec::new();
    for (_, client) in &viewers {
        before.push(snapshot(&w, client).await);
    }
    assert!(before[2].invites.is_empty(), "members don't get invites");
    assert_eq!(before[0].invites.len(), 2, "the two used to join");

    let guest_invite = invite(&w, &admin, "guest", &[(web, "viewer")], 2).await;
    let member_invite = invite(&w, &w.owner, "member", &[], 1).await;
    accept(&w, guest_invite["token"].as_str().unwrap(), "Gus Guest").await;
    w.owner.delete(&format!("/workspaces/{}/invites/{}", w.ws, id(&member_invite))).await.unwrap();
    // Made an admin last: their app reloads and gains the invites.
    set_role(&w, member_id, "admin").await;

    for ((who, client), mut snap) in viewers.iter().zip(before) {
        let reloads = catch_up(&w, client, &mut snap).await;
        assert_eq!(reloads, usize::from(*who == "member"), "{who}: reloads");
        let after = snapshot(&w, client).await;
        assert_eq!(snap.invites, after.invites, "{who}: invites");
        assert_eq!(snap, after, "{who}");
    }
    let list: Vec<InviteRecord> = admin.get(&format!("/workspaces/{}/invites", w.ws)).await.unwrap();
    let guest = list.iter().find(|i| i.id == id(&guest_invite)).expect("listed");
    assert_eq!(guest.role, WorkspaceRole::Guest);
    assert_eq!(guest.projects, vec![InviteProjectRecord { project_id: web, role: ProjectRole::Viewer }]);
    assert_eq!((guest.uses, guest.max_uses, guest.created_by), (1, 2, admin_id));
    assert!(guest.revoked_at.is_none());
    let revoked = list.iter().find(|i| i.id == id(&member_invite)).expect("listed");
    assert!(revoked.revoked_at.is_some() && revoked.projects.is_empty());
    assert!(list.windows(2).all(|p| p[0].created_at >= p[1].created_at), "newest first");
    let mut by_id = list.clone();
    by_id.sort_by_key(|i| i.id);
    let snap = snapshot(&w, &admin).await;
    assert_eq!(by_id, snap.invites.values().cloned().collect::<Vec<_>>(), "the list is the snapshot's");

    let (guest, _) = w.join("Gail Guest", "guest", &[(web, "editor")]).await;
    for client in [&guest] {
        let err = client.get::<Value>(&format!("/workspaces/{}/invites", w.ws)).await.unwrap_err();
        assert_eq!(err.status(), Some(403));
        assert!(snapshot(&w, client).await.invites.is_empty());
    }
}

#[tokio::test]
async fn a_deleted_project_leaves_the_invites_that_named_it() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let home = id(&w.project(&w.owner, "Home").await);
    let made = invite(&w, &w.owner, "guest", &[(web, "editor"), (home, "viewer")], 1).await;
    let mut snap = snapshot(&w, &w.owner).await;
    w.owner.delete(&format!("/projects/{web}")).await.unwrap();
    catch_up(&w, &w.owner, &mut snap).await;
    assert_eq!(
        snap.invites[&id(&made)].projects,
        vec![InviteProjectRecord { project_id: home, role: ProjectRole::Viewer }]
    );
    assert_eq!(snap, snapshot(&w, &w.owner).await);
}

#[tokio::test]
async fn access_changes_are_in_the_audit_log() {
    let w = World::new().await;
    let web = w.project(&w.owner, "Website").await;
    let (web, key) = (id(&web), web["key"].as_str().unwrap().to_string());
    let (_, mia) = w.join("Mia Member", "member", &[]).await;
    let start = audit(&w).await.len();

    set_visibility(&w, web, "private").await;
    set_visibility(&w, web, "private").await;
    set_member(&w, web, mia, "editor").await;
    set_member(&w, web, mia, "viewer").await;
    set_member(&w, web, mia, "viewer").await;
    w.owner.delete(&format!("/projects/{web}/members/{mia}")).await.unwrap();
    w.owner.patch::<_, Value>(&format!("/projects/{web}"), &json!({ "name": "Site" })).await.unwrap();
    w.owner.delete(&format!("/projects/{web}")).await.unwrap();

    let rows = audit(&w).await;
    let new: Vec<(String, String, Value)> = rows[..rows.len() - start]
        .iter()
        .rev()
        .map(|r| (r["action"].as_str().unwrap().into(), r["target"].as_str().unwrap().into(), r["data"].clone()))
        .collect();
    let web_s = web.to_string();
    assert_eq!(
        new,
        vec![
            ("project.visibility".into(), web_s.clone(), json!({ "visibility": "private", "name": "Website" })),
            (
                "project.member_set".into(),
                web_s.clone(),
                json!({ "user_id": mia, "role": "editor", "from": null, "name": "Website" })
            ),
            (
                "project.member_set".into(),
                web_s.clone(),
                json!({ "user_id": mia, "role": "viewer", "from": "editor", "name": "Website" })
            ),
            ("project.member_removed".into(), web_s.clone(), json!({ "user_id": mia, "name": "Website" })),
            ("project.deleted".into(), web_s, json!({ "name": "Site", "key": key })),
        ],
        "one row per change, none when nothing changed, none for a rename"
    );
}

#[tokio::test]
async fn member_audits_record_the_old_role_and_the_unassigned_work() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let (_, mia) = w.join("Mia Member", "member", &[]).await;
    let todo = w.lane(&w.owner, web, "todo").await;
    let done = w.lane(&w.owner, web, "done").await;
    for (lane, title) in [(todo, "One"), (todo, "Two"), (done, "Shipped")] {
        let t = w.task(&w.owner, lane, web, title).await;
        w.owner.patch::<_, Value>(&format!("/tasks/{}", id(&t)), &json!({ "assignee_id": mia })).await.unwrap();
    }
    set_role(&w, mia, "admin").await;
    set_role(&w, mia, "member").await;
    let members = format!("/workspaces/{}/members/{mia}", w.ws);
    w.owner.post::<_, Value>(&format!("{members}/deactivate"), &json!({})).await.unwrap();
    w.owner.post::<_, Value>(&format!("{members}/reactivate"), &json!({})).await.unwrap();
    w.owner.post::<_, Value>(&format!("{members}/password-reset"), &json!({})).await.unwrap();

    let rows = audit(&w).await;
    let mine: Vec<(&str, &Value)> = rows
        .iter()
        .rev()
        .filter(|r| r["target"] == mia.to_string())
        .map(|r| (r["action"].as_str().unwrap(), &r["data"]))
        .collect();
    assert_eq!(
        mine,
        vec![
            ("member.role", &json!({ "role": "admin", "from": "member" })),
            ("member.role", &json!({ "role": "member", "from": "admin" })),
            ("member.deactivated", &json!({ "unassigned": 2 })),
            ("member.reactivated", &json!({})),
            ("password_reset.created", &json!({})),
        ]
    );
}

#[tokio::test]
async fn invite_audits_name_the_projects_and_the_inviter() {
    let w = World::new().await;
    let web = w.project(&w.owner, "Website").await;
    let (web, key) = (id(&web), web["key"].as_str().unwrap().to_string());
    let made = invite(&w, &w.owner, "guest", &[(web, "editor")], 1).await;
    let (_, gus) = accept(&w, made["token"].as_str().unwrap(), "Gus Guest").await;
    let rows = audit(&w).await;
    let accepted = &rows[0];
    assert_eq!(accepted["action"], "invite.accepted");
    assert_eq!(accepted["actor_id"], gus.to_string());
    assert_eq!(accepted["target"], made["id"]);
    assert_eq!(accepted["data"], json!({ "role": "guest", "invited_by": w.owner_id }));
    let created = &rows[1];
    assert_eq!(created["action"], "invite.created");
    assert_eq!(created["target"], made["id"]);
    assert_eq!(
        created["data"],
        json!({ "role": "guest", "projects": [{ "project_id": web, "role": "editor", "key": key }] })
    );
}

/// The Join screen, before anyone accepts: who invited you (and their avatar's colour), to which
/// workspace, as what, and to which projects in which role, in the sidebar's order. A link that
/// was used shows nothing.
#[tokio::test]
async fn the_join_screen_learns_who_invited_and_to_which_projects() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let docs = id(&w.private_project(&w.owner, "Docs").await);
    let made = invite(&w, &w.owner, "guest", &[(docs, "viewer"), (web, "editor")], 1).await;
    let token = made["token"].as_str().unwrap();
    let me: Value = w.owner.get("/me").await.unwrap();
    let shown: Value = w.anon().get(&format!("/invites/{token}")).await.unwrap();
    assert_eq!(
        shown,
        json!({
            "workspace_name": "Team",
            "role": "guest",
            "invited_by": "Olivia Owner",
            "invited_by_color": me["user"]["color"],
            "projects": [{ "name": "Website", "role": "editor" }, { "name": "Docs", "role": "viewer" }],
        })
    );
    // A member invite may name no projects.
    let plain = invite(&w, &w.owner, "member", &[], 1).await;
    let shown: Value = w.anon().get(&format!("/invites/{}", plain["token"].as_str().unwrap())).await.unwrap();
    assert_eq!(shown["projects"], json!([]));

    accept(&w, token, "Gus Guest").await;
    let used = w.anon().get::<Value>(&format!("/invites/{token}")).await.unwrap_err();
    assert_eq!(used.status(), Some(410));
}

fn names(s: &Snapshot) -> Vec<String> {
    let mut v: Vec<String> = s.people.values().map(|p| p.name.clone()).collect();
    v.sort();
    v
}

/// Catches `snap` up and checks it against a fresh snapshot. Returns the names it shows.
async fn people_after(w: &World, client: &Client, snap: &mut Snapshot, what: &str) -> Vec<String> {
    catch_up(w, client, snap).await;
    let after = snapshot(w, client).await;
    assert_eq!(names(snap), names(&after), "after: {what}");
    assert_eq!(*snap, after, "after: {what}");
    names(snap)
}

/// After each change, a guest's copy of the people list is the server's: the people on their
/// projects, the owner and the admins, and nobody else.
#[tokio::test]
async fn a_guests_people_follow_their_projects() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let home = id(&w.private_project(&w.owner, "Home").await);
    let (_, lina) = w.join("Lina Member", "member", &[(web, "manager")]).await;
    let (_, jonas) = w.join("Jonas Member", "member", &[(home, "manager")]).await;
    w.join("Tom Member", "member", &[]).await;
    let (_, omar) = w.join("Omar Admin", "admin", &[]).await;
    w.join("Rami Guest", "guest", &[(web, "editor")]).await;
    let (noura, noura_id) = w.join("Noura Guest", "guest", &[(home, "viewer")]).await;
    let mut snap = snapshot(&w, &noura).await;
    assert_eq!(names(&snap), ["Jonas Member", "Noura Guest", "Olivia Owner", "Omar Admin"]);

    set_member(&w, home, lina, "editor").await;
    assert_eq!(
        people_after(&w, &noura, &mut snap, "Lina is added to Home").await,
        ["Jonas Member", "Lina Member", "Noura Guest", "Olivia Owner", "Omar Admin"]
    );
    set_member(&w, web, noura_id, "viewer").await;
    assert_eq!(
        people_after(&w, &noura, &mut snap, "Noura is added to Website").await,
        ["Jonas Member", "Lina Member", "Noura Guest", "Olivia Owner", "Omar Admin", "Rami Guest"]
    );
    set_visibility(&w, web, "open").await;
    assert_eq!(
        people_after(&w, &noura, &mut snap, "Website opens to every member").await,
        ["Jonas Member", "Lina Member", "Noura Guest", "Olivia Owner", "Omar Admin", "Rami Guest", "Tom Member"]
    );
    set_visibility(&w, web, "private").await;
    assert_eq!(
        people_after(&w, &noura, &mut snap, "Website is private again").await,
        ["Jonas Member", "Lina Member", "Noura Guest", "Olivia Owner", "Omar Admin", "Rami Guest"]
    );
    w.owner.delete(&format!("/projects/{home}/members/{jonas}")).await.unwrap();
    assert_eq!(
        people_after(&w, &noura, &mut snap, "Jonas leaves Home").await,
        ["Lina Member", "Noura Guest", "Olivia Owner", "Omar Admin", "Rami Guest"]
    );
    set_role(&w, omar, "member").await;
    assert_eq!(
        people_after(&w, &noura, &mut snap, "Omar is no longer an admin").await,
        ["Lina Member", "Noura Guest", "Olivia Owner", "Rami Guest"]
    );
    w.owner.delete(&format!("/projects/{web}/members/{noura_id}")).await.unwrap();
    assert_eq!(
        people_after(&w, &noura, &mut snap, "Noura leaves Website").await,
        ["Lina Member", "Noura Guest", "Olivia Owner"]
    );
}

/// A member made a guest keeps only their project rows and the people on those projects; made a
/// member again, they see everyone.
#[tokio::test]
async fn a_member_made_a_guest_sees_fewer_people() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let home = id(&w.private_project(&w.owner, "Home").await);
    w.join("Jonas Member", "member", &[(home, "manager")]).await;
    let (lina, lina_id) = w.join("Lina Member", "member", &[(home, "editor")]).await;
    let mut snap = snapshot(&w, &lina).await;
    assert_eq!(names(&snap), ["Jonas Member", "Lina Member", "Olivia Owner"]);
    set_role(&w, lina_id, "guest").await;
    assert_eq!(
        people_after(&w, &lina, &mut snap, "Lina is a guest").await,
        ["Jonas Member", "Lina Member", "Olivia Owner"]
    );
    assert!(!snap.projects.contains_key(&web), "the open project went");
    set_member(&w, home, lina_id, "viewer").await;
    w.join("Mia Member", "member", &[]).await;
    assert_eq!(
        people_after(&w, &lina, &mut snap, "Mia joins").await,
        ["Jonas Member", "Lina Member", "Olivia Owner"],
        "Mia shares no project with Lina"
    );
    set_role(&w, lina_id, "member").await;
    assert_eq!(
        people_after(&w, &lina, &mut snap, "Lina is a member again").await,
        ["Jonas Member", "Lina Member", "Mia Member", "Olivia Owner"]
    );
    assert!(snap.projects.contains_key(&web), "the open project is back");
}

/// Archiving makes a project read-only for a while; it must not cost anyone their work items.
/// Losing edit for good still does, archived or not.
#[tokio::test]
async fn archiving_a_project_keeps_its_assignees() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let (_, mia) = w.join("Mia Member", "member", &[]).await;
    let todo = w.lane(&w.owner, web, "todo").await;
    let task = id(&w.task(&w.owner, todo, web, "One").await);
    w.owner.patch::<_, Value>(&format!("/tasks/{task}"), &json!({ "assignee_id": mia })).await.unwrap();
    let assignee = || async { w.owner.get::<Value>(&format!("/tasks/{task}")).await.unwrap()["assignee_id"].clone() };
    w.owner.post::<_, Value>(&format!("/projects/{web}/archive"), &json!({})).await.unwrap();
    assert_eq!(assignee().await, json!(mia), "kept while archived");
    w.owner.post::<_, Value>(&format!("/projects/{web}/unarchive"), &json!({})).await.unwrap();
    assert_eq!(assignee().await, json!(mia), "kept after");
    w.owner.post::<_, Value>(&format!("/projects/{web}/archive"), &json!({})).await.unwrap();
    set_member(&w, web, mia, "viewer").await;
    assert_eq!(assignee().await, Value::Null, "a viewer can't stay assigned");
}
