//! M3: people, roles, project access and invites in the client: who may change what (checked
//! before anything is sent, as the server will), how a change shows at once, what the Members,
//! Invites, Audit log and access screens list, and when the app reloads.
use chrono::Duration;
use ob_shared::access::Level;
use ob_shared::model::{ProjectRole, WorkspaceRole};
use ob_shared::records::{InviteProjectRecord, InviteRecord, MemberChange, Snapshot, UserRef};
use serde_json::json;

use super::*;
use crate::calls::{AuditRow, Call, invite_link, reset_link};
use crate::ops::Op;
use crate::query::{self, Why};
use crate::store::{Cmd, Conn, Refusal, Store, Update};

const ADMIN: u128 = 5;

/// The fixture workspace with an admin, an invite, and the member assigned to two open items and
/// one done item.
fn workspace(me: u128) -> Snapshot {
    let mut s = world(me);
    let (id, admin) = person(ADMIN, "Ada Admin", WorkspaceRole::Admin);
    s.people.insert(id, admin);
    for (task, who) in [(11, MEMBER), (12, MEMBER), (14, MEMBER), (13, GUEST)] {
        if let Some(t) = s.tasks.get_mut(&uid(task)) {
            t.assignee_id = Some(uid(who));
        }
    }
    if WorkspaceRole::is_staff(s.people[&uid(me)].role) {
        s.invites.insert(uid(900), invite(900, WorkspaceRole::Guest, 0, None));
    }
    s
}

fn invite(n: u128, role: WorkspaceRole, uses: i32, revoked: Option<chrono::DateTime<chrono::Utc>>) -> InviteRecord {
    InviteRecord {
        id: uid(n),
        role,
        projects: vec![InviteProjectRecord { project_id: uid(WEB), role: ProjectRole::Viewer }],
        created_by: uid(OWNER),
        created_at: t0() - Duration::days(1),
        expires_at: t0() + Duration::days(6),
        max_uses: 1,
        uses,
        revoked_at: revoked,
    }
}

fn live(me: u128) -> Store {
    let mut s = Store::new();
    s.receive(Update::Snapshot(Box::new(workspace(me))), t0());
    s.receive(Update::Status(Conn::Live), t0());
    s
}

fn shown(s: &Store) -> &Snapshot {
    s.shown().unwrap()
}

fn role(s: &Store, n: u128) -> WorkspaceRole {
    shown(s).people[&uid(n)].role
}

fn assignee(s: &Store, task: u128) -> Option<uuid::Uuid> {
    shown(s).tasks[&uid(task)].assignee_id
}

#[test]
fn the_owner_and_admins_change_roles_and_it_shows_at_once() {
    let mut s = live(OWNER);
    s.begin(Op::SetRole { user: uid(MEMBER), role: WorkspaceRole::Admin }, t0()).unwrap();
    assert_eq!(role(&s, MEMBER), WorkspaceRole::Admin);
    // Made a guest: manager rows become editor rows, and open projects without a row go, so
    // their work there is unassigned.
    let mut s = live(OWNER);
    s.begin(Op::SetProjectMember { project_id: uid(WEB), user: uid(VIEWER), role: ProjectRole::Manager }, t0())
        .unwrap();
    s.begin(Op::SetRole { user: uid(VIEWER), role: WorkspaceRole::Guest }, t0()).unwrap();
    let row = shown(&s).project_members.iter().find(|m| m.user_id == uid(VIEWER)).unwrap().role;
    assert_eq!(row, ProjectRole::Editor);
    s.begin(Op::SetRole { user: uid(MEMBER), role: WorkspaceRole::Guest }, t0()).unwrap();
    assert_eq!(query::level_of(shown(&s), uid(MEMBER), uid(WEB)), Level::None);
    assert_eq!((assignee(&s, 11), assignee(&s, 12)), (None, None), "open items unassigned");
    assert_eq!(assignee(&s, 14), Some(uid(MEMBER)), "done items keep their assignee");
}

#[test]
fn only_the_owner_makes_admins_and_nobody_touches_the_owner_or_themselves() {
    let mut admin = live(ADMIN);
    let refused = |s: &mut Store, op: Op| assert_eq!(s.begin(op, t0()), Err(Refusal::NotAllowed));
    refused(&mut admin, Op::SetRole { user: uid(MEMBER), role: WorkspaceRole::Admin });
    refused(&mut admin, Op::SetRole { user: uid(OWNER), role: WorkspaceRole::Member });
    refused(&mut admin, Op::Deactivate { user: uid(OWNER) });
    refused(&mut admin, Op::Deactivate { user: uid(ADMIN) });
    refused(&mut admin, Op::SetRole { user: uid(MEMBER), role: WorkspaceRole::Owner });
    admin.begin(Op::SetRole { user: uid(MEMBER), role: WorkspaceRole::Guest }, t0()).unwrap();
    admin.begin(Op::Deactivate { user: uid(GUEST) }, t0()).unwrap();
    let mut owner = live(OWNER);
    refused(&mut owner, Op::SetRole { user: uid(OWNER), role: WorkspaceRole::Admin });
    refused(&mut owner, Op::Deactivate { user: uid(OWNER) });
    owner.begin(Op::SetRole { user: uid(ADMIN), role: WorkspaceRole::Member }, t0()).unwrap();
    for me in [MEMBER, GUEST] {
        let mut s = live(me);
        refused(&mut s, Op::SetRole { user: uid(VIEWER), role: WorkspaceRole::Guest });
        refused(&mut s, Op::Deactivate { user: uid(VIEWER) });
        refused(&mut s, Op::RevokeInvite { id: uid(900) });
    }
}

#[test]
fn deactivating_unassigns_open_work_and_reactivating_brings_them_back() {
    let mut s = live(OWNER);
    s.begin(Op::Deactivate { user: uid(MEMBER) }, t0()).unwrap();
    assert!(shown(&s).people[&uid(MEMBER)].deactivated);
    assert_eq!((assignee(&s, 11), assignee(&s, 12), assignee(&s, 14)), (None, None, Some(uid(MEMBER))));
    assert!(query::assignable(shown(&s), uid(WEB)).iter().all(|p| p.id != uid(MEMBER)));
    s.begin(Op::Reactivate { user: uid(MEMBER) }, t0()).unwrap();
    assert!(!shown(&s).people[&uid(MEMBER)].deactivated);
    assert!(query::assignable(shown(&s), uid(WEB)).iter().any(|p| p.id == uid(MEMBER)));
}

#[test]
fn project_managers_add_change_and_remove_people() {
    let mut s = live(OWNER);
    let web = uid(WEB);
    s.begin(Op::SetProjectMember { project_id: web, user: uid(GUEST), role: ProjectRole::Viewer }, t0()).unwrap();
    assert_eq!(query::level_of(shown(&s), uid(GUEST), web), Level::View);
    assert_eq!(assignee(&s, 13), None, "a viewer can't stay assigned");
    assert_eq!(
        s.begin(Op::SetProjectMember { project_id: web, user: uid(GUEST), role: ProjectRole::Manager }, t0()),
        Err(Refusal::NotAllowed),
        "a guest can't be a manager"
    );
    s.begin(Op::RemoveProjectMember { project_id: web, user: uid(GUEST) }, t0()).unwrap();
    assert_eq!(query::level_of(shown(&s), uid(GUEST), web), Level::None);
    assert_eq!(
        s.begin(Op::RemoveProjectMember { project_id: web, user: uid(GUEST) }, t0()),
        Err(Refusal::NotAllowed),
        "no row to remove"
    );
    // A member edits the open project but doesn't manage it.
    let mut member = live(MEMBER);
    assert_eq!(
        member.begin(Op::SetProjectMember { project_id: web, user: uid(VIEWER), role: ProjectRole::Editor }, t0()),
        Err(Refusal::NotAllowed)
    );
}

#[test]
fn an_archived_project_keeps_its_assignees() {
    let mut s = live(OWNER);
    s.begin(Op::ArchiveProject { id: uid(WEB) }, t0()).unwrap();
    s.begin(Op::SetRole { user: uid(VIEWER), role: WorkspaceRole::Admin }, t0()).unwrap();
    assert_eq!(assignee(&s, 11), Some(uid(MEMBER)), "archiving caps edit for a while, it doesn't unassign");
}

#[test]
fn anyone_renames_themselves() {
    let mut s = live(GUEST);
    s.begin(Op::Rename { name: "  غُس  ".into() }, t0()).unwrap();
    assert_eq!(query::me(shown(&s)).unwrap().name, "غُس");
    assert_eq!(s.begin(Op::Rename { name: " ".into() }, t0()), Err(Refusal::NotAllowed), "a name can't be empty");
}

#[test]
fn revoking_an_invite_closes_it_at_once() {
    let mut s = live(ADMIN);
    assert_eq!(query::open_invites(shown(&s), t0()).len(), 1);
    s.begin(Op::RevokeInvite { id: uid(900) }, t0()).unwrap();
    assert!(query::open_invites(shown(&s), t0()).is_empty());
    assert_eq!(s.begin(Op::RevokeInvite { id: uid(900) }, t0()), Err(Refusal::NotAllowed), "already revoked");
}

#[test]
fn open_invites_are_the_unrevoked_unexpired_unused_ones_newest_first() {
    let mut snap = workspace(OWNER);
    let mut newer = invite(901, WorkspaceRole::Member, 0, None);
    newer.created_at = t0();
    snap.invites.insert(newer.id, newer);
    snap.invites.insert(uid(902), invite(902, WorkspaceRole::Guest, 1, None));
    snap.invites.insert(uid(903), invite(903, WorkspaceRole::Guest, 0, Some(t0())));
    let ids: Vec<_> = query::open_invites(&snap, t0()).iter().map(|i| i.id).collect();
    assert_eq!(ids, vec![uid(901), uid(900)]);
    assert!(query::open_invites(&snap, t0() + Duration::days(7)).is_empty(), "expired");
}

#[test]
fn requests_go_where_the_server_expects_them() {
    let ws = uid(9);
    let cases: Vec<(Op, &str, &str, Option<serde_json::Value>)> = vec![
        (
            Op::SetRole { user: uid(2), role: WorkspaceRole::Guest },
            "PATCH",
            "/workspaces/00000000-0000-0000-0000-000000000009/members/00000000-0000-0000-0000-000000000002",
            Some(json!({ "role": "guest" })),
        ),
        (
            Op::Deactivate { user: uid(2) },
            "POST",
            "/workspaces/00000000-0000-0000-0000-000000000009/members/00000000-0000-0000-0000-000000000002/deactivate",
            None,
        ),
        (
            Op::Reactivate { user: uid(2) },
            "POST",
            "/workspaces/00000000-0000-0000-0000-000000000009/members/00000000-0000-0000-0000-000000000002/reactivate",
            None,
        ),
        (
            Op::SetProjectMember { project_id: uid(100), user: uid(2), role: ProjectRole::Editor },
            "PUT",
            "/projects/00000000-0000-0000-0000-000000000064/members/00000000-0000-0000-0000-000000000002",
            Some(json!({ "role": "editor" })),
        ),
        (
            Op::RemoveProjectMember { project_id: uid(100), user: uid(2) },
            "DELETE",
            "/projects/00000000-0000-0000-0000-000000000064/members/00000000-0000-0000-0000-000000000002",
            None,
        ),
        (Op::Rename { name: " Maya ".into() }, "PATCH", "/me", Some(json!({ "name": "Maya" }))),
        (
            Op::RevokeInvite { id: uid(7) },
            "DELETE",
            "/workspaces/00000000-0000-0000-0000-000000000009/invites/00000000-0000-0000-0000-000000000007",
            None,
        ),
    ];
    for (op, method, path, body) in cases {
        let req = op.request_in(ws);
        assert_eq!((req.method.as_str(), req.path.as_str(), req.body), (method, path, body), "{op:?}");
    }
    let calls: Vec<(Call, &str, String, Option<serde_json::Value>)> = vec![
        (
            Call::CreateInvite {
                role: WorkspaceRole::Guest,
                projects: vec![InviteProjectRecord { project_id: uid(100), role: ProjectRole::Viewer }],
                max_uses: 5,
            },
            "POST",
            format!("/workspaces/{ws}/invites"),
            Some(json!({ "role": "guest", "projects": [{ "project_id": uid(100), "role": "viewer" }], "max_uses": 5 })),
        ),
        (Call::ResetLink { user: uid(2) }, "POST", format!("/workspaces/{ws}/members/{}/password-reset", uid(2)), None),
        (Call::Audit { before: None }, "GET", format!("/workspaces/{ws}/audit?limit=100"), None),
        (Call::Audit { before: Some(40) }, "GET", format!("/workspaces/{ws}/audit?limit=100&before=40"), None),
        (Call::Sessions, "GET", "/me/sessions".into(), None),
        (Call::EndSession { id: uid(3) }, "DELETE", format!("/me/sessions/{}", uid(3)), None),
        (
            Call::ChangePassword { current: "old one 123".into(), new: "new one 456".into() },
            "POST",
            "/me/password".into(),
            Some(json!({ "current_password": "old one 123", "new_password": "new one 456" })),
        ),
    ];
    for (call, method, path, body) in calls {
        let req = call.request_in(ws);
        assert_eq!((req.method.as_str(), req.path.clone(), req.body), (method, path, body), "{call:?}");
    }
    let debug = format!("{:?}", Call::ChangePassword { current: "secret one".into(), new: "secret two".into() });
    assert!(!debug.contains("secret"), "passwords stay out of logs: {debug}");
    assert_eq!(invite_link("https://board.acme.test/", "k3Fz9Q"), "https://board.acme.test/join#k3Fz9Q");
    assert_eq!(reset_link("http://127.0.0.1:8787", "abc"), "http://127.0.0.1:8787/join#reset-abc");
}

#[test]
fn a_new_role_of_ones_own_or_new_people_to_see_reload_the_workspace() {
    let mut s = live(MEMBER);
    let mut me = shown(&s).people[&uid(MEMBER)].clone();
    me.name = "Omar M.".into();
    let renamed = event(11, OWNER, "member.updated", MemberChange { user_id: me.id, person: me.clone() });
    assert!(s.receive(Update::Event(Box::new(renamed)), t0()).is_empty(), "a new name changes nothing else");
    me.role = WorkspaceRole::Admin;
    let promoted = event(12, OWNER, "member.updated", MemberChange { user_id: me.id, person: me.clone() });
    assert_eq!(s.receive(Update::Event(Box::new(promoted)), t0()), vec![Cmd::Reload]);
    let mut other = shown(&s).people[&uid(VIEWER)].clone();
    other.role = WorkspaceRole::Guest;
    let theirs = event(13, OWNER, "member.updated", MemberChange { user_id: other.id, person: other });
    assert!(s.receive(Update::Event(Box::new(theirs)), t0()).is_empty(), "someone else's role is applied in place");
    assert_eq!(role(&s, VIEWER), WorkspaceRole::Guest);
    let people = event(14, OWNER, "access.people_changed", UserRef { user_id: uid(MEMBER) });
    assert_eq!(s.receive(Update::Event(Box::new(people)), t0()), vec![Cmd::Reload]);
}

#[test]
fn invites_follow_their_events() {
    let mut s = live(OWNER);
    let made = invite(905, WorkspaceRole::Member, 0, None);
    s.receive(Update::Event(Box::new(event(11, OWNER, "invite.created", &made))), t0());
    assert_eq!(query::open_invites(shown(&s), t0()).len(), 2);
    let used = InviteRecord { uses: 1, ..made };
    s.receive(Update::Event(Box::new(event(12, OWNER, "invite.updated", &used))), t0());
    assert_eq!(query::open_invites(shown(&s), t0()).len(), 1, "used up");
}

#[test]
fn the_members_screen_lists_everyone_with_their_projects() {
    let snap = workspace(OWNER);
    let names: Vec<&str> = query::members(&snap).iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Ada Admin", "Gus Guest", "Maya Owner", "Omar Member", "Vera Viewer"]);
    let keys = |n: u128| -> Vec<String> { query::projects_of(&snap, uid(n)).iter().map(|p| p.key.clone()).collect() };
    assert_eq!(keys(OWNER), ["WEB", "SEC"]);
    assert_eq!(keys(MEMBER), ["WEB"], "open projects, not the private one");
    assert_eq!(keys(GUEST), ["WEB"]);
    assert_eq!(query::active_count(&snap), 5);
}

#[test]
fn the_access_tab_says_why_each_person_can_do_what_they_can() {
    let mut snap = workspace(OWNER);
    snap.people.get_mut(&uid(VIEWER)).unwrap().deactivated = true;
    let rows = query::access_rows(&snap, uid(WEB));
    let seen: Vec<(&str, Why, Option<ProjectRole>, Level)> =
        rows.iter().map(|r| (r.person.name.as_str(), r.why, r.role, r.level)).collect();
    assert_eq!(
        seen,
        vec![
            ("Ada Admin", Why::Admin, None, Level::Manage),
            ("Gus Guest", Why::ProjectRole, Some(ProjectRole::Editor), Level::Edit),
            ("Maya Owner", Why::Owner, None, Level::Manage),
            ("Omar Member", Why::OpenProject, None, Level::Edit),
            ("Vera Viewer", Why::Deactivated, Some(ProjectRole::Viewer), Level::None),
        ]
    );
    let secret = query::access_rows(&snap, uid(SECRET));
    let why: Vec<Why> = secret.iter().map(|r| r.why).collect();
    assert_eq!(why, [Why::Admin, Why::GuestNotAdded, Why::Owner, Why::MemberNotAdded, Why::Deactivated]);
    assert_eq!(Why::OpenProject.text(), "Member, open project");
    // Who can be added: not yet in, active, not the owner or an admin (they manage everything).
    let addable: Vec<&str> = query::addable(&snap, uid(SECRET)).iter().map(|p| p.name.as_str()).collect();
    assert_eq!(addable, ["Gus Guest", "Omar Member"]);
}

fn row(action: &str, actor: u128, target: &str, data: serde_json::Value) -> AuditRow {
    AuditRow { id: 1, at: t0(), actor_id: Some(uid(actor)), action: action.into(), target: target.into(), data }
}

#[test]
fn audit_rows_read_like_the_prototypes() {
    let snap = workspace(OWNER);
    let (member, web) = (uid(MEMBER).to_string(), uid(WEB).to_string());
    let gone = uid(777).to_string();
    let cases = vec![
        (
            row("member.role", OWNER, &member, json!({ "role": "admin", "from": "member" })),
            "Changed Omar Member from member to admin",
        ),
        (
            row("member.deactivated", OWNER, &member, json!({ "unassigned": 3 })),
            "Deactivated Omar Member; 3 open tasks unassigned",
        ),
        (
            row("member.deactivated", OWNER, &member, json!({ "unassigned": 1 })),
            "Deactivated Omar Member; 1 open task unassigned",
        ),
        (row("member.reactivated", OWNER, &member, json!({})), "Reactivated Omar Member"),
        (row("password_reset.created", OWNER, &member, json!({})), "Created a password reset link for Omar Member"),
        (
            row(
                "invite.created",
                OWNER,
                "x",
                json!({ "role": "guest", "projects": [{ "project_id": uid(WEB), "role": "viewer", "key": "WEB" }] }),
            ),
            "Created a guest invite (WEB)",
        ),
        (
            row("invite.created", OWNER, "x", json!({ "role": "admin", "projects": [] })),
            "Created an admin invite (no projects)",
        ),
        (row("invite.revoked", OWNER, "x", json!({})), "Revoked an invite link"),
        (
            row("invite.accepted", GUEST, "x", json!({ "role": "guest", "invited_by": uid(OWNER) })),
            "Joined as guest with invite from Maya Owner",
        ),
        (
            row("project.visibility", OWNER, &web, json!({ "visibility": "private", "name": "Old name" })),
            "Made Website private",
        ),
        (
            row(
                "project.member_set",
                OWNER,
                &web,
                json!({ "user_id": uid(GUEST), "role": "editor", "from": null, "name": "Website" }),
            ),
            "Added Gus Guest to Website as editor",
        ),
        (
            row(
                "project.member_set",
                OWNER,
                &web,
                json!({ "user_id": uid(GUEST), "role": "viewer", "from": "editor", "name": "Website" }),
            ),
            "Set Gus Guest to viewer on Website",
        ),
        (
            row("project.member_removed", OWNER, &gone, json!({ "user_id": uid(GUEST), "name": "Kitchen" })),
            "Removed Gus Guest from Kitchen",
        ),
        (
            row("project.deleted", OWNER, &gone, json!({ "name": "Kitchen", "key": "KIT" })),
            "Deleted the project Kitchen (KIT)",
        ),
        (row("workspace.renamed", OWNER, "", json!({ "name": "الفريق" })), "Renamed the workspace to الفريق"),
        (row("workspace.ownership", OWNER, &member, json!({})), "Made Omar Member the owner"),
        (row("workspace.setup", OWNER, "", json!({})), "Set up the workspace"),
        (
            row("workspace.import", OWNER, "merge", json!({ "projects": 5, "tasks": 59 })),
            "Imported 5 projects and 59 work items (merge)",
        ),
        (
            row("member.role", OWNER, &uid(555).to_string(), json!({ "role": "guest", "from": "member" })),
            "Changed someone from member to guest",
        ),
        (
            row("api_token.created", OWNER, "x", json!({ "name": "Claude on my laptop", "scope": "write" })),
            "Created the API token “Claude on my laptop” (read and change)",
        ),
        (
            row("api_token.created", OWNER, "x", json!({ "name": "Reports", "scope": "read" })),
            "Created the API token “Reports” (read only)",
        ),
        (
            row("api_token.revoked", OWNER, "x", json!({ "name": "Reports", "scope": "read" })),
            "Revoked the API token “Reports”",
        ),
        (row("something.new", OWNER, "", json!({})), "something.new"),
    ];
    for (r, text) in cases {
        assert_eq!(r.text(&snap), text, "{}", r.action);
    }
}
