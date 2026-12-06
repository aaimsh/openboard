//! The M3 screens: Members, Invites, the invite dialog, reset links, the Audit log, Account (with
//! M7's API tokens and Sign Out saving first) and a project's Members & access tab, driven like a
//! person would on a real window. Changes and calls
//! are read from the channel the live session reads; the server's answers are fed back in.
mod common;

use chrono::{Duration, Utc};
use common::screen::*;
use gpui_kit::{AppContext as _, test::TestWindowExt};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::ui::{Leave, Stuck};
use ob_app::views::access::GUEST_NOT_MANAGER;
use ob_app::views::actions::{COMMANDS, MenuName};
use ob_app::views::invite::GUEST_NEEDS_A_PROJECT;
use ob_app::views::palette::{self, Item};
use ob_client::calls::{AUDIT_PAGE, Call};
use ob_client::fixtures::*;
use ob_client::ops::{Op, ProjectPatch, TaskPatch};
use ob_shared::model::{ProjectRole, TokenScope, Visibility, WorkspaceRole};
use ob_shared::records::{InviteProjectRecord, InviteRecord, Snapshot};
use serde_json::json;

fn members(me: u128) -> Screen {
    open(me, world(me), View::Members)
}

/// The world with Omar Member made an admin, seen by him.
fn admin_world() -> Snapshot {
    let mut s = world(MEMBER);
    s.people.get_mut(&uid(MEMBER)).unwrap().role = WorkspaceRole::Admin;
    s
}

fn invite(n: u128, role: WorkspaceRole, uses: (i32, i32), revoked: bool, expires_in: Duration) -> InviteRecord {
    InviteRecord {
        id: uid(n),
        role,
        projects: vec![InviteProjectRecord { project_id: uid(WEB), role: ProjectRole::Viewer }],
        created_by: uid(OWNER),
        created_at: t0() + Duration::minutes(n as i64),
        expires_at: Utc::now() + expires_in,
        max_uses: uses.1,
        uses: uses.0,
        revoked_at: revoked.then(t0),
    }
}

fn call_of(s: &mut Screen) -> (u64, Call) {
    let calls = s.calls();
    assert_eq!(calls.len(), 1, "one call: {calls:?}");
    calls.into_iter().next().unwrap()
}

// --- Sidebar and commands ---

#[test]
fn the_workspace_section_is_for_the_owner_and_admins() {
    let mut s = open(OWNER, world(OWNER), View::Home);
    for item in ["nav-members", "nav-invites", "nav-audit"] {
        assert!(s.shows(item), "{item}");
    }
    s.click("nav-members");
    assert_eq!(s.view(), View::Members);
    s.click("nav-invites");
    assert_eq!(s.view(), View::Invites);

    let mut admin = open(MEMBER, admin_world(), View::Home);
    assert!(admin.shows("nav-members"), "admins too");

    for who in [MEMBER, GUEST] {
        let mut s = open(who, world(who), View::Home);
        assert!(!s.shows("nav-members"));
        assert!(!s.shows("nav-audit"));
        s.press(&format!("{SECONDARY}-4"));
        assert_eq!(s.view(), View::Home, "the shortcut doesn't open Members");
        assert_eq!(s.toasts(), vec!["Members, invites and the audit log are for the owner and admins."]);
        s.press(&format!("{SECONDARY}-shift-i"));
        assert_eq!(s.overlay(), None, "no invite dialog");
    }
}

#[test]
fn the_staff_commands_are_offered_only_to_the_owner_and_admins() {
    let names = |snap: &Snapshot, view: View| -> Vec<&'static str> {
        palette::items(snap, view, "")
            .into_iter()
            .filter_map(|i| match i {
                Item::Command(n) => Some(COMMANDS[n].name),
                _ => None,
            })
            .collect()
    };
    let staff = ["Invite People…", "Members", "Invites", "Audit Log"];
    let owner = names(&world(OWNER), View::Home);
    let admin = names(&admin_world(), View::Home);
    for c in staff {
        assert!(owner.contains(&c), "{c} for the owner");
        assert!(admin.contains(&c), "{c} for an admin");
    }
    for who in [MEMBER, GUEST] {
        let offered = names(&world(who), View::Home);
        for c in staff {
            assert!(!offered.contains(&c), "{c} is not offered to {who}");
        }
        assert!(offered.contains(&"Account…"), "everyone has an account");
    }
    assert!(!owner.contains(&"Members & Access"), "needs a project");
    let on_board = names(&world(GUEST), View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(on_board.contains(&"Members & Access"), "anyone who sees a project reads its access");
}

#[test]
fn the_person_at_the_bottom_of_the_sidebar_opens_their_account() {
    let mut s = open(GUEST, world(GUEST), View::Home);
    s.click("nav-account");
    assert_eq!(s.view(), View::Account);
    let calls: Vec<Call> = s.calls().into_iter().map(|(_, c)| c).collect();
    assert_eq!(calls, [Call::Sessions, Call::ApiTokens], "guests make tokens too: they act as their person");
    s.press(&format!("{SECONDARY}-1"));
    s.press(&format!("alt-{SECONDARY}-u"));
    assert_eq!(s.view(), View::Account, "Account… has a shortcut too");
}

// --- Members ---

#[test]
fn the_owner_changes_a_role_from_its_select() {
    let mut s = members(OWNER);
    assert!(s.shows("members"));
    assert!(!s.shows(&id("role", OWNER)), "the owner's own row is locked");
    s.click(&id("role", MEMBER));
    assert!(s.shows("select-menu"), "the options open");
    s.click(&format!("role-{}-guest", uid(MEMBER)));
    assert_eq!(s.sent(), vec![Op::SetRole { user: uid(MEMBER), role: WorkspaceRole::Guest }]);
    assert_eq!(s.shown().people[&uid(MEMBER)].role, WorkspaceRole::Guest, "shown at once");
    assert!(!s.shows("select-menu"), "picking closes the options");
    // Only the owner makes admins.
    s.click(&id("role", VIEWER));
    s.click(&format!("role-{}-admin", uid(VIEWER)));
    assert_eq!(s.sent(), vec![Op::SetRole { user: uid(VIEWER), role: WorkspaceRole::Admin }]);
}

#[test]
fn an_admin_cannot_make_admins_or_change_the_owner() {
    let mut s = open(MEMBER, admin_world(), View::Members);
    assert!(!s.shows(&id("role", OWNER)));
    assert!(!s.shows(&id("deactivate", OWNER)));
    assert!(!s.shows(&id("role", MEMBER)), "nor their own role");
    s.click(&id("role", VIEWER));
    s.click(&format!("role-{}-admin", uid(VIEWER)));
    assert_eq!(s.sent(), vec![], "the admin option is off");
    s.click(&format!("role-{}-guest", uid(VIEWER)));
    assert_eq!(s.sent(), vec![Op::SetRole { user: uid(VIEWER), role: WorkspaceRole::Guest }]);
}

#[test]
fn deactivating_and_reactivating_someone() {
    let mut s = members(OWNER);
    s.click(&id("deactivate", VIEWER));
    assert_eq!(s.sent(), vec![Op::Deactivate { user: uid(VIEWER) }]);
    assert!(s.shown().people[&uid(VIEWER)].deactivated);
    assert!(!s.shows(&id("deactivate", VIEWER)));
    s.click(&id("role", VIEWER));
    assert!(!s.shows("select-menu"), "a deactivated person's role can't be changed");
    s.click(&id("reactivate", VIEWER));
    assert_eq!(s.sent(), vec![Op::Reactivate { user: uid(VIEWER) }]);
    assert!(!s.shown().people[&uid(VIEWER)].deactivated);
}

#[test]
fn a_new_link_and_its_note_wrap_so_all_of_them_show() {
    // As the prototype's link box (word-break: break-all): a link wider than the dialog goes on
    // over more lines rather than being cut, and so does the note under it.
    let mut s = open(OWNER, world(OWNER), View::Invites);
    let height = |s: &mut Screen, link: &str, target: &str| -> f32 {
        let link = link.to_string();
        s.ui.update(&mut s.cx, |ui, cx| {
            ui.overlays.open(Overlay::InviteReady { link });
            cx.notify();
        });
        s.act(|_, _, _| {});
        let t = target.to_string();
        s.cx.update_window(s.window, |_, w, _| f32::from(w.find(eid(&t)).bounds().size.height)).unwrap()
    };
    let short = height(&mut s, "https://a.test/join#k3Fz9Q", "link-box");
    let long =
        height(&mut s, &format!("https://openboard.example-company.com/join#{}", "k3Fz9Qx7".repeat(12)), "link-box");
    assert!(long > short * 1.3, "the whole link shows, over more lines ({short} px, then {long} px)");
    let note = height(&mut s, "https://a.test/join#k3Fz9Q", "link-note");
    let line = short - 24.; // the box's padding
    assert!(note > line * 1.5, "the note wraps rather than being cut ({note} px; a line is {line} px)");
}

#[test]
fn a_reset_link_is_made_on_request_and_shown_once() {
    let mut s = members(OWNER);
    s.click(&id("reset-link", MEMBER));
    let (call, what) = call_of(&mut s);
    assert_eq!(what, Call::ResetLink { user: uid(MEMBER) });
    s.click(&id("reset-link", MEMBER));
    assert_eq!(s.calls(), vec![], "one at a time");
    s.answer(call, json!({ "token": "r3S7", "expires_at": t0() }));
    let link = "https://board.acme.test/join#reset-r3S7".to_string();
    assert_eq!(s.overlay(), Some(Overlay::ResetReady { user: uid(MEMBER), link: link.clone() }));
    assert!(s.shows("link-ready"));
    s.click("link-copy");
    assert_eq!(s.clipboard().as_deref(), Some(link.as_str()));
    assert_eq!(s.toasts(), vec!["Copied."]);
    s.press("escape");
    assert_eq!(s.overlay(), None);
}

// --- Invites ---

#[test]
fn the_invite_dialog_makes_a_guest_link() {
    let mut s = members(OWNER);
    s.click("invite-people");
    assert_eq!(s.overlay(), Some(Overlay::Invite));
    assert!(s.shows("invite-sheet"));
    assert!(s.shows("invite-role-admin"), "the owner can invite admins");
    // A guest invite with no project is refused here, with the prototype's words.
    s.click("invite-create");
    assert_eq!(s.calls(), vec![]);
    assert!(s.shows("invite-error"));
    assert_eq!(s.ui.read_with(&s.cx, |ui, _| ui.invite_error.clone()).as_deref(), Some(GUEST_NEEDS_A_PROJECT));
    // A guest is never a manager.
    s.click(&format!("invite-prole-{}-manager", uid(WEB)));
    s.click(&format!("invite-prole-{}-viewer", uid(SECRET)));
    s.click("invite-uses-5");
    s.click("invite-create");
    let (call, what) = call_of(&mut s);
    assert_eq!(
        what,
        Call::CreateInvite {
            role: WorkspaceRole::Guest,
            projects: vec![InviteProjectRecord { project_id: uid(SECRET), role: ProjectRole::Viewer }],
            max_uses: 5,
        }
    );
    s.answer(call, json!({ "id": uid(900), "token": "k3Fz9Q", "expires_at": t0() }));
    assert_eq!(s.overlay(), Some(Overlay::InviteReady { link: "https://board.acme.test/join#k3Fz9Q".into() }));
    assert!(s.shows("link-box"));
}

#[test]
fn the_server_refusing_an_invite_says_why_in_the_dialog() {
    let mut s = members(OWNER);
    s.press(&format!("{SECONDARY}-shift-i"));
    s.click("invite-role-member");
    s.click("invite-create");
    let (call, what) = call_of(&mut s);
    assert_eq!(what, Call::CreateInvite { role: WorkspaceRole::Member, projects: vec![], max_uses: 1 });
    let refusal = ob_sdk::SdkError::from_status(
        403,
        &json!({ "error": { "code": "forbidden", "message": "Only the owner can invite admins." } }).to_string(),
    );
    s.receive(ob_client::store::Update::Answer { id: call, result: Err(refusal) });
    assert_eq!(s.overlay(), Some(Overlay::Invite), "the dialog stays open");
    assert!(s.shows("invite-error"));
}

#[test]
fn an_admin_invites_members_and_guests_but_not_admins() {
    let mut s = open(MEMBER, admin_world(), View::Invites);
    s.click("invite-people");
    assert!(s.shows("invite-role-member"));
    assert!(s.shows("invite-role-guest"));
    assert!(!s.shows("invite-role-admin"));
}

#[test]
fn the_invites_screen_lists_the_links_that_still_work() {
    let mut snap = world(OWNER);
    for i in [
        invite(901, WorkspaceRole::Guest, (0, 1), false, Duration::days(7)),
        invite(902, WorkspaceRole::Member, (0, 5), true, Duration::days(7)),
        invite(903, WorkspaceRole::Member, (0, 5), false, Duration::days(-1)),
        invite(904, WorkspaceRole::Member, (5, 5), false, Duration::days(7)),
    ] {
        snap.invites.insert(i.id, i);
    }
    let mut s = open(OWNER, snap, View::Invites);
    assert!(s.shows(&id("invite", 901)));
    for gone in [902, 903, 904] {
        assert!(!s.shows(&id("invite", gone)), "revoked, expired and used-up links are not listed ({gone})");
    }
    s.click(&id("revoke", 901));
    assert_eq!(s.sent(), vec![Op::RevokeInvite { id: uid(901) }]);
    assert!(!s.shows(&id("invite", 901)), "gone at once");
}

// --- Audit log ---

#[test]
fn the_audit_log_reads_its_rows_in_words_and_pages_back() {
    let mut s = open(OWNER, world(OWNER), View::Home);
    s.click("nav-audit");
    let (call, what) = call_of(&mut s);
    assert_eq!(what, Call::Audit { before: None });
    let rows: Vec<serde_json::Value> = (0..AUDIT_PAGE)
        .map(|i| {
            json!({ "id": 1000 - i, "at": t0(), "actor_id": uid(OWNER), "action": "member.deactivated",
                    "target": uid(VIEWER).to_string(), "data": { "unassigned": 2 } })
        })
        .collect();
    s.answer(call, json!(rows));
    assert!(s.shows("audit-1000"));
    let text = s.ui.read_with(&s.cx, |ui, _| ui.audit.rows[0].clone()).text(&s.shown());
    assert_eq!(text, "Deactivated Vera Viewer; 2 open tasks unassigned");
    s.scroll_down("audit", 6000.);
    s.click("audit-more");
    assert_eq!(call_of(&mut s).1, Call::Audit { before: Some(1000 - AUDIT_PAGE + 1) });
}

#[test]
fn a_long_audit_line_wraps_rather_than_being_cut() {
    let mut snap = world(OWNER);
    snap.people.get_mut(&uid(VIEWER)).unwrap().name = "Vera Viewer-Lindqvist ".repeat(16).trim().to_string();
    let mut s = open(OWNER, snap, View::Home);
    s.click("nav-audit");
    let (call, _) = call_of(&mut s);
    let row = |id: i64, who: u128| {
        json!({ "id": id, "at": t0(), "actor_id": uid(OWNER), "action": "member.deactivated",
                "target": uid(who).to_string(), "data": { "unassigned": 2 } })
    };
    s.answer(call, json!([row(2, VIEWER), row(1, MEMBER)]));
    let height = |s: &mut Screen, target: &'static str| {
        s.cx.update_window(s.window, |_, w, _| f32::from(w.find(eid(target)).bounds().size.height)).unwrap()
    };
    let (long, short) = (height(&mut s, "audit-2"), height(&mut s, "audit-1"));
    assert!(long > short * 1.3, "the long line takes more lines ({long} px; a one-line row is {short} px)");
}

// --- Account ---

#[test]
fn the_account_screen_renames_changes_the_password_and_signs_out_sessions() {
    let mut s = open(MEMBER, world(MEMBER), View::Home);
    s.press(&format!("alt-{SECONDARY}-u"));
    let calls = s.calls();
    assert_eq!(calls.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>(), [Call::Sessions, Call::ApiTokens]);
    let call = calls[0].0;
    let (this, other) = (uid(70), uid(71));
    s.answer(
        call,
        json!([
            { "id": this, "label": "Linux · OpenBoard Online 0.1", "created_at": t0(), "last_used_at": t0(), "current": true },
            { "id": other, "label": "Mac · OpenBoard Online 0.1", "created_at": t0(), "last_used_at": t0(), "current": false },
        ]),
    );
    assert!(s.shows(&format!("session-{this}")));
    assert!(!s.shows(&format!("session-end-{this}")), "this app's own session isn't ended here");
    s.click(&format!("session-end-{other}"));
    let (call, what) = call_of(&mut s);
    assert_eq!(what, Call::EndSession { id: other });
    s.answer(call, serde_json::Value::Null);
    assert!(!s.shows(&format!("session-{other}")));

    // Rename.
    s.act(|w, cx, shell| {
        let name = shell.read(cx).account.as_ref().unwrap().name.clone();
        name.update(cx, |f, cx| f.set_value("عمر الحسن", w, cx));
    });
    s.click("account-save-name");
    assert_eq!(s.sent(), vec![Op::Rename { name: "عمر الحسن".into() }]);
    assert_eq!(s.shown().people[&uid(MEMBER)].name, "عمر الحسن");

    // A password needs the current one and 10 characters.
    let set = |s: &mut Screen, current: &'static str, new: &'static str| {
        s.act(move |w, cx, shell| {
            let a = shell.read(cx).account.as_ref().unwrap();
            let (c, n) = (a.current.clone(), a.new.clone());
            c.update(cx, |f, cx| f.set_value(current, w, cx));
            n.update(cx, |f, cx| f.set_value(new, w, cx));
        });
    };
    set(&mut s, "old password 1", "nine char");
    s.click("account-password");
    assert_eq!(s.calls(), vec![]);
    assert!(s.shows("account-error"));
    set(&mut s, "old password 1", "a new password 1");
    s.click("account-password");
    let (call, what) = call_of(&mut s);
    assert_eq!(what, Call::ChangePassword { current: "old password 1".into(), new: "a new password 1".into() });
    assert!(!s.shows("account-error"));
    s.answer(call, serde_json::Value::Null);
    assert_eq!(s.toasts().last().map(String::as_str), Some("Password changed. Your other sessions are signed out."));
    assert_eq!(call_of(&mut s).1, Call::Sessions, "the sessions are read again");
    let cleared = s.cx.read(|cx| {
        let shell = s.shell.read(cx);
        let a = shell.account.as_ref().unwrap();
        (a.current.read(cx).value().to_string(), a.new.read(cx).value().to_string())
    });
    assert_eq!(cleared, (String::new(), String::new()), "the password fields clear");
}

// --- API tokens ---

/// Account open, with its sessions and these tokens read.
fn account_with_tokens(me: u128, tokens: serde_json::Value) -> Screen {
    let mut s = open(me, world(me), View::Home);
    s.press(&format!("alt-{SECONDARY}-u"));
    let calls = s.calls();
    s.answer(calls[0].0, json!([]));
    assert_eq!(calls[1].1, Call::ApiTokens);
    s.answer(calls[1].0, tokens);
    s
}

fn token_json(id: uuid::Uuid, name: &str, scope: &str, expires_at: Option<chrono::DateTime<Utc>>) -> serde_json::Value {
    json!({ "id": id, "name": name, "scope": scope, "created_at": t0(), "last_used_at": null, "expires_at": expires_at })
}

fn set_token_name(s: &mut Screen, name: &'static str) {
    s.act(move |w, cx, shell| {
        let sheet = shell.read(cx).new_token.clone().expect("the new token dialog");
        let field = sheet.read(cx).name.clone();
        field.update(cx, |f, cx| f.set_value(name, w, cx));
    });
}

#[test]
fn api_tokens_are_listed_made_shown_once_and_revoked() {
    let (laptop, old) = (uid(60), uid(61));
    let mut s = account_with_tokens(
        MEMBER,
        json!([
            token_json(laptop, "Claude on my laptop", "write", Some(Utc::now() + Duration::days(80))),
            token_json(old, "Old script", "read", Some(Utc::now() - Duration::days(2))),
        ]),
    );
    assert!(s.shows(&format!("token-{laptop}")) && s.shows(&format!("token-{old}")));
    assert!(s.shows(&format!("token-expired-{old}")), "an expired one says so");
    assert!(!s.shows(&format!("token-expired-{laptop}")));

    // New API Token…: a name, read only, never expires.
    s.click("token-new");
    assert_eq!(s.overlay(), Some(Overlay::NewToken));
    assert!(s.shows("token-sheet"));
    set_token_name(&mut s, "CI reports");
    s.click("token-scope-read");
    s.click("token-expires-never");
    s.click("token-create");
    let (call, what) = call_of(&mut s);
    assert_eq!(what, Call::MakeApiToken { name: "CI reports".into(), scope: TokenScope::Read, expires_in_days: None });
    s.click("token-create");
    assert_eq!(s.calls(), vec![], "one at a time");
    let secret = format!("obo_{}", "Zq9".repeat(14) + "x");
    let made = uid(62);
    s.answer(call, json!({ "token": token_json(made, "CI reports", "read", None), "secret": secret }));
    assert!(matches!(s.overlay(), Some(Overlay::TokenReady { .. })));
    assert!(s.shows("token-ready") && s.shows("token-secret") && s.shows("token-commands"));
    s.click("token-copy");
    assert_eq!(s.clipboard().as_deref(), Some(secret.as_str()));
    assert_eq!(s.toasts().last().map(String::as_str), Some("Copied."));
    s.click("token-copy-commands");
    let commands = s.clipboard().unwrap_or_default();
    assert!(commands.contains(" login https://board.acme.test"), "{commands}");
    assert!(commands.contains("claude mcp add openboard-online -- "), "{commands}");
    assert!(!commands.contains(&secret), "the commands don't carry the secret: `ob login` asks for it");
    s.press("escape");
    assert_eq!(s.overlay(), None);
    assert!(
        s.bounds(&format!("token-{made}")).origin.y < s.bounds(&format!("token-{laptop}")).origin.y,
        "the new one is listed first"
    );

    // Revoke ends one at once.
    s.click(&format!("token-revoke-{old}"));
    let (call, what) = call_of(&mut s);
    assert_eq!(what, Call::RevokeApiToken { id: old });
    s.answer(call, serde_json::Value::Null);
    assert!(!s.shows(&format!("token-{old}")));
    assert_eq!(s.toasts().last().map(String::as_str), Some("API token revoked. Anything using it stops working now."));
}

#[test]
fn a_token_is_named_before_it_is_asked_for_and_the_servers_refusal_shows_in_the_dialog() {
    let mut s = account_with_tokens(MEMBER, json!([]));
    assert!(s.shows("tokens-empty"));
    s.click("token-new");
    s.click("token-create");
    assert_eq!(s.calls(), vec![], "a token needs a name");
    assert!(s.shows("token-error"));
    set_token_name(&mut s, "Claude");
    s.click("token-create");
    let (call, what) = call_of(&mut s);
    assert_eq!(
        what,
        Call::MakeApiToken { name: "Claude".into(), scope: TokenScope::Write, expires_in_days: Some(90) },
        "read and change, for 90 days, unless picked otherwise"
    );
    let refusal = ob_sdk::SdkError::from_status(
        403,
        &json!({ "error": { "code": "forbidden", "message": "Your account was deactivated." } }).to_string(),
    );
    s.receive(ob_client::store::Update::Answer { id: call, result: Err(refusal) });
    assert_eq!(s.overlay(), Some(Overlay::NewToken), "the dialog stays");
    assert!(s.shows("token-error"));
}

#[test]
fn new_api_token_has_its_menu_item_shortcut_and_command() {
    let mut s = open(GUEST, world(GUEST), View::Home);
    s.press(&format!("alt-{SECONDARY}-t"));
    assert_eq!(s.view(), View::Account, "the tokens are on Account");
    assert_eq!(s.overlay(), Some(Overlay::NewToken));
    let c = COMMANDS.iter().find(|c| c.name == "New API Token…").expect("a command");
    assert_eq!((c.keys, c.menu, c.in_palette), ("alt-secondary-t", MenuName::App, true));
    let offered: Vec<&str> = palette::items(&world(GUEST), View::Home, "token")
        .into_iter()
        .filter_map(|i| match i {
            Item::Command(n) => Some(COMMANDS[n].name),
            _ => None,
        })
        .collect();
    assert!(offered.contains(&"New API Token…"), "{offered:?}");
}

// --- Sign Out saves first ---

#[test]
fn sign_out_waits_for_a_change_on_its_way_and_says_so() {
    let mut s = board(MEMBER);
    s.act(|_, cx, shell| {
        shell.update(cx, |sh, cx| {
            let patch = TaskPatch { title: Some("Header v2".into()), ..Default::default() };
            sh.change(Op::UpdateTask { id: uid(11), patch }, cx);
        })
    });
    let op = s.sent_with_ids()[0].0;
    s.press(&format!("{SECONDARY}-shift-o"));
    assert_eq!(s.left(), vec![], "not before the server has it");
    assert_eq!(s.overlay(), Some(Overlay::Leaving));
    assert!(s.shows("leaving-sheet") && s.shows("leave-cancel"));
    assert!(!s.shows("leave-anyway"), "nothing to ask yet: it is saving");
    s.done(op, Some(11));
    assert_eq!(s.left(), vec![Leave::SignOut]);
    assert_eq!(s.overlay(), None);

    // Nothing on its way: signed out at once.
    let mut s = board(MEMBER);
    s.press(&format!("{SECONDARY}-shift-o"));
    assert_eq!(s.left(), vec![Leave::SignOut]);
    assert_eq!(s.overlay(), None);
}

#[test]
fn signing_out_offline_with_a_change_unsaved_asks_first() {
    let mut s = board(MEMBER);
    s.act(|_, cx, shell| {
        shell.update(cx, |sh, cx| {
            let patch = TaskPatch { title: Some("Header v2".into()), ..Default::default() };
            sh.change(Op::UpdateTask { id: uid(11), patch }, cx);
        })
    });
    s.receive(ob_client::store::Update::Status(ob_client::store::Conn::Offline {
        reason: "gone".into(),
        retry_in_secs: 2,
    }));
    s.press(&format!("{SECONDARY}-shift-o"));
    assert_eq!(s.ui.read_with(&s.cx, |ui, _| ui.leaving.as_ref().and_then(|l| l.stuck.clone())), Some(Stuck::Offline));
    assert!(s.shows("leave-anyway"));
    s.click("leave-cancel");
    assert_eq!((s.overlay(), s.left()), (None, vec![]), "staying");
    s.press(&format!("{SECONDARY}-shift-o"));
    s.click("leave-anyway");
    assert_eq!(s.left(), vec![Leave::SignOut]);
}

// --- A project's Members & access tab ---

fn access(me: u128, project: u128) -> Screen {
    open(me, world(me), View::Project { id: uid(project), tab: Tab::Access })
}

#[test]
fn the_access_tab_shows_everyone_with_what_they_can_do_and_why() {
    let mut s = access(OWNER, WEB);
    assert!(s.shows("access"));
    for who in [OWNER, MEMBER, GUEST, VIEWER] {
        assert!(s.shows(&id("access", who)), "{who}");
    }
    assert!(s.shows(&id("prole", GUEST)), "people with a row have a role select");
    assert!(!s.shows(&id("prole", MEMBER)), "an open project's member has no row");
    // Make it private.
    s.click("vis-private");
    assert_eq!(
        s.sent(),
        vec![Op::UpdateProject {
            id: uid(WEB),
            patch: ProjectPatch { visibility: Some(Visibility::Private), ..Default::default() }
        }]
    );
    // Change a role; the guest's manager option is off.
    s.click(&id("prole", GUEST));
    s.click(&format!("prole-{}-manager", uid(GUEST)));
    assert_eq!(s.sent(), vec![]);
    s.click(&format!("prole-{}-viewer", uid(GUEST)));
    assert_eq!(
        s.sent(),
        vec![Op::SetProjectMember { project_id: uid(WEB), user: uid(GUEST), role: ProjectRole::Viewer }]
    );
    // Remove someone.
    s.click(&id("premove", VIEWER));
    assert_eq!(s.sent(), vec![Op::RemoveProjectMember { project_id: uid(WEB), user: uid(VIEWER) }]);
    assert!(!s.shows(&id("premove", VIEWER)));
}

#[test]
fn people_are_added_to_a_project_with_a_role() {
    let mut s = access(OWNER, SECRET);
    // Gus Guest comes first by name; pick Omar instead, as manager.
    s.click("add-person");
    s.click(&format!("add-person-{}", uid(MEMBER)));
    s.click("add-role");
    s.click("add-role-manager");
    s.click("add-to-project");
    assert_eq!(
        s.sent(),
        vec![Op::SetProjectMember { project_id: uid(SECRET), user: uid(MEMBER), role: ProjectRole::Manager }]
    );
    assert!(s.shows(&id("prole", MEMBER)), "Omar has a row now");
    // The next person shows; a guest picked as manager is added as editor, and told so.
    s.click("add-to-project");
    assert_eq!(
        s.sent(),
        vec![Op::SetProjectMember { project_id: uid(SECRET), user: uid(GUEST), role: ProjectRole::Editor }]
    );
    assert_eq!(s.toasts(), vec![GUEST_NOT_MANAGER]);
}

/// Someone to add shows as their name, through its own label, with their role after it apart:
/// an Arabic name reads right to left without pulling "(guest)" to its left.
#[test]
fn people_to_add_show_their_role_apart_from_their_name() {
    let mut s = access(OWNER, SECRET);
    assert!(s.shows("add-person-detail"), "the chosen person's role");
    s.click("add-person");
    for who in [GUEST, MEMBER] {
        assert!(s.shows(&format!("add-person-{}-detail", uid(who))), "{who}");
    }
}

/// A select near the window's bottom opens upward, so all its options show (the access tab's
/// "add someone" row, in a short window).
#[test]
fn a_select_near_the_bottom_of_the_window_opens_upward() {
    let view = View::Project { id: uid(SECRET), tab: Tab::Access };
    let mut s = open_in(OWNER, world(OWNER), view, gpui_kit::size(gpui_kit::px(1400.), gpui_kit::px(520.)));
    s.click("add-person");
    let (button, menu, window) =
        s.cx.update_window(s.window, |_, w, _| {
            (w.find(eid("add-person")).bounds(), w.find(eid("select-menu")).bounds(), w.viewport_size())
        })
        .unwrap();
    assert!(menu.bottom() <= window.height, "inside the window: {menu:?} in {window:?}");
    assert!(menu.bottom() <= button.top(), "above its button: {menu:?}, button {button:?}");
    // One near the top still opens downward.
    let mut s = access(OWNER, SECRET);
    s.click("add-person");
    let (button, menu) = s
        .cx
        .update_window(s.window, |_, w, _| (w.find(eid("add-person")).bounds(), w.find(eid("select-menu")).bounds()))
        .unwrap();
    assert!(menu.top() >= button.bottom(), "below its button: {menu:?}, button {button:?}");
}

#[test]
fn people_who_do_not_manage_a_project_read_its_access() {
    let mut s = access(MEMBER, WEB);
    assert!(s.shows(&id("access", GUEST)));
    assert!(!s.shows("add-to-project"));
    assert!(!s.shows(&id("premove", GUEST)));
    s.click(&id("prole", GUEST));
    assert!(!s.shows("select-menu"));
    s.click("vis-private");
    assert_eq!(s.sent(), vec![]);
    let mut guest = access(GUEST, WEB);
    assert!(guest.shows("access"), "a guest reads the access of a project they're in");
    assert!(!guest.shows("add-to-project"));
}

#[test]
fn the_access_tab_has_its_tab_and_shortcut() {
    let mut s = open(OWNER, world(OWNER), View::Project { id: uid(WEB), tab: Tab::Board });
    s.click("tab-Access");
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Access });
    s.press(&format!("alt-{SECONDARY}-1"));
    s.press(&format!("alt-{SECONDARY}-6"));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Access });
}

// --- Assignees ---

#[test]
fn the_assignee_note_wraps_in_the_task_sheet() {
    let mut s = open(OWNER, world(OWNER), View::Project { id: uid(WEB), tab: Tab::Board });
    s.click(&id("card", 11));
    let height = |s: &mut Screen, target: &'static str| {
        s.cx.update_window(s.window, |_, w, _| f32::from(w.find(eid(target)).bounds().size.height)).unwrap()
    };
    // "One assignee per work item. Only people who can edit WEB are listed." is longer than the
    // properties column: it goes on to a second line rather than being cut.
    let (note, line) = (height(&mut s, "assignee-note"), height(&mut s, "task-created-by"));
    assert!(note > line * 1.5, "the note wraps ({note} px; one line is {line} px)");
}

#[test]
fn only_people_who_can_edit_are_offered_as_assignees_and_the_current_one_stays() {
    let mut snap = world(OWNER);
    // Vera only views WEB, yet task 12 is still hers.
    snap.tasks.get_mut(&uid(12)).unwrap().assignee_id = Some(uid(VIEWER));
    let mut s = open(OWNER, snap, View::Project { id: uid(WEB), tab: Tab::Board });
    s.click(&id("card", 11));
    s.click("prop-Assignee");
    for who in [OWNER, MEMBER, GUEST] {
        assert!(s.shows(&id("opt-assignee", who)), "{who} can edit WEB");
    }
    assert!(!s.shows(&id("opt-assignee", VIEWER)), "a viewer can't be assigned");
    s.press("escape");
    s.click(&id("card", 12));
    s.click("prop-Assignee");
    assert!(s.shows(&id("opt-assignee", VIEWER)), "the current assignee stays shown");
    s.click(&id("opt-assignee", GUEST));
    let sent = s.sent();
    assert!(
        matches!(&sent[..], [Op::UpdateTask { id, patch }] if *id == uid(12) && patch.assignee_id == Some(Some(uid(GUEST)))),
        "{sent:?}"
    );
}
