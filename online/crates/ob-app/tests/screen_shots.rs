//! Screenshots of the screens with Arabic work items and names, rendered by the platform's headless
//! renderer (wgpu on Linux, Metal on macOS; Windows has none in this GPUI). Run with
//! `cargo test -p ob-app --test screen_shots -- --ignored --test-threads=1`. Images go to
//! `OB_RTL_SHOTS` (default `target/rtl-shots`), next to the Arabic corpus.
mod common;

use std::sync::Arc;

use gpui_kit::{AppContext, HeadlessAppContext, base::Root, px, size};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::ui::Ui;
use ob_app::views::auth::{AuthView, Step};
use ob_app::views::shell::Shell;
use ob_client::fixtures::*;
use ob_client::store::{Conn, Update};
use ob_sdk::auth::{InviteInfo, InviteProjectInfo, ResetInfo};
use ob_shared::model::{Priority, ProjectRole, TaskKind, WorkspaceRole};
use ob_shared::records::{InviteProjectRecord, InviteRecord, ProjectMemberRecord, Snapshot};

fn shots_dir() -> std::path::PathBuf {
    std::env::var_os("OB_RTL_SHOTS")
        .map(Into::into)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/rtl-shots"))
}

pub const NOTES: &str = "## خطة العمل\n\nنبدأ بـ **التصميم** ثم ننتقل إلى البرمجة مع فريق OpenBoard.\n\n- مراجعة الألوان\n- [ ] اختبار الصفحة على الجوال\n- [x] كتابة النصوص 2026\n\n> مُلاحظة: التسليم يوم الخميس.";

fn workspace() -> Snapshot {
    let mut s = world(OWNER);
    let t = s.tasks.get_mut(&uid(13)).unwrap();
    t.notes = NOTES.into();
    t.priority = Priority::High;
    t.kind = TaskKind::Feature;
    t.assignee_id = Some(uid(MEMBER));
    t.due_date = Some(today() + chrono::Duration::days(2));
    let mut extra = task(15, TODO, 5, "إصلاح خطأ في نموذج التسجيل (Login form)", "c");
    extra.kind = TaskKind::Bug;
    extra.priority = Priority::Urgent;
    extra.assignee_id = Some(uid(OWNER));
    extra.due_date = Some(today() - chrono::Duration::days(1));
    s.tasks.insert(extra.id, extra);
    // An Arabic name among the people, a guest on WEB.
    let (id, noura) = person(5, "نورة الحربي", WorkspaceRole::Guest);
    s.people.insert(id, noura);
    s.project_members.push(ProjectMemberRecord { project_id: uid(WEB), user_id: id, role: ProjectRole::Viewer });
    s.people.get_mut(&uid(VIEWER)).unwrap().deactivated = true;
    let invite = InviteRecord {
        id: uid(900),
        role: WorkspaceRole::Guest,
        projects: vec![InviteProjectRecord { project_id: uid(WEB), role: ProjectRole::Editor }],
        created_by: uid(OWNER),
        created_at: t0(),
        expires_at: chrono::Utc::now() + chrono::Duration::days(6),
        max_uses: 5,
        uses: 1,
        revoked_at: None,
    };
    s.invites.insert(invite.id, invite);
    s
}

fn shoot(name: &str, view: View, overlay: Option<Overlay>) {
    shoot_with(name, view, overlay, |_| {});
}

/// Like `shoot`, after `prep` has fed the window what the server would answer.
fn shoot_with(name: &str, view: View, overlay: Option<Overlay>, prep: impl FnOnce(&mut Ui) + 'static) {
    if cfg!(target_os = "windows") {
        eprintln!("skipped: no headless renderer on Windows");
        return;
    }
    let text_system = common::platform_text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(gpui_kit::assets::Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        ob_app::text::init(cx);
    });
    let window = cx
        .open_window(size(px(1360.), px(820.)), move |window, cx| {
            let ui = cx.new(|_| {
                let mut ui = Ui::new();
                ui.today = Some(today());
                ui.receive(Update::Snapshot(Box::new(workspace())), t0());
                ui.receive(Update::Status(Conn::Live), t0());
                ui.server = "https://board.acme.test".into();
                ui.go(view);
                prep(&mut ui);
                if let Some(o) = overlay {
                    ui.overlays.open(o);
                }
                ui
            });
            let shell = cx.new(|cx| Shell::new(ui, None, cx));
            cx.new(|cx| Root::new(shell, window, cx))
        })
        .expect("window");
    cx.run_until_parked();
    // The sheet is built during the first frame; draw again so it shows.
    let _ = cx.capture_screenshot(window.into());
    cx.run_until_parked();
    let image = cx.capture_screenshot(window.into()).expect("screenshot (is a renderer available?)");
    let dir = shots_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}-{}.png", std::env::consts::OS));
    image.save(&path).unwrap();
    eprintln!("saved {}", path.display());
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn board_with_arabic_cards() {
    shoot("m2-board", View::Project { id: uid(WEB), tab: Tab::Board }, None);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn task_sheet_with_arabic_title_and_notes() {
    shoot("m2-task", View::Project { id: uid(WEB), tab: Tab::Board }, Some(Overlay::Task(uid(13))));
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn home() {
    shoot("m2-home", View::Home, None);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn command_bar() {
    shoot("m2-palette", View::Project { id: uid(WEB), tab: Tab::Board }, Some(Overlay::Palette));
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn members() {
    shoot("m3-members", View::Members, None);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn invites() {
    shoot("m3-invites", View::Invites, None);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn invite_dialog() {
    shoot("m3-invite", View::Invites, Some(Overlay::Invite));
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn reset_link() {
    shoot(
        "m3-reset-link",
        View::Members,
        Some(Overlay::ResetReady { user: uid(5), link: "https://board.acme.test/join#reset-Qm9vZDNkYXk".into() }),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn access_tab() {
    shoot("m3-access", View::Project { id: uid(WEB), tab: Tab::Access }, None);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn audit_log() {
    shoot_with("m3-audit", View::Audit, None, |ui| {
        let rows = serde_json::json!([
            { "id": 3, "at": chrono::Utc::now() - chrono::Duration::minutes(4), "actor_id": uid(OWNER), "action": "project.member_set",
              "target": uid(WEB).to_string(), "data": { "user_id": uid(5), "role": "viewer", "from": null, "name": "Website" } },
            { "id": 2, "at": chrono::Utc::now() - chrono::Duration::hours(3), "actor_id": uid(5), "action": "invite.accepted",
              "target": uid(5).to_string(), "data": { "role": "guest", "invited_by": uid(OWNER) } },
            { "id": 1, "at": t0() - chrono::Duration::days(2), "actor_id": uid(OWNER), "action": "member.deactivated",
              "target": uid(VIEWER).to_string(), "data": { "unassigned": 2 } },
        ]);
        ui.receive(ob_client::store::Update::Answer { id: 1, result: Ok(rows) }, t0());
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn account() {
    shoot_with("m3-account", View::Account, None, |ui| {
        let sessions = serde_json::json!([
            { "id": uid(70), "label": "Linux · OpenBoard Online 0.1", "created_at": t0(), "last_used_at": t0(), "current": true },
            { "id": uid(71), "label": "Mac · OpenBoard Online 0.1", "created_at": t0(), "last_used_at": t0() - chrono::Duration::days(2), "current": false },
        ]);
        ui.receive(ob_client::store::Update::Answer { id: 1, result: Ok(sessions) }, t0());
    });
}

/// The sign-in window at one of its steps, as `prep` sets it.
fn shoot_auth(name: &str, prep: impl FnOnce(&mut AuthView) + 'static) {
    if cfg!(target_os = "windows") {
        eprintln!("skipped: no headless renderer on Windows");
        return;
    }
    let text_system = common::platform_text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(gpui_kit::assets::Assets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        ob_app::text::init(cx);
    });
    let window = cx
        .open_window(size(px(1360.), px(820.)), move |window, cx| {
            let auth = cx.new(|cx| {
                let mut auth = AuthView::new("https://board.acme.test".into(), "sara@client.test".into(), window, cx);
                prep(&mut auth);
                auth
            });
            cx.new(|cx| Root::new(auth, window, cx))
        })
        .expect("window");
    cx.run_until_parked();
    let _ = cx.capture_screenshot(window.into());
    cx.run_until_parked();
    let image = cx.capture_screenshot(window.into()).expect("screenshot (is a renderer available?)");
    let dir = shots_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}-{}.png", std::env::consts::OS));
    image.save(&path).unwrap();
    eprintln!("saved {}", path.display());
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn sign_in() {
    shoot_auth("m3-sign-in", |_| {});
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn join_as_a_guest() {
    shoot_auth("m3-join", |auth| {
        auth.step = Step::Join;
        auth.invite = Some((
            "k3Fz9Q".into(),
            InviteInfo {
                workspace_name: "Acme Studio".into(),
                role: "guest".into(),
                invited_by: "Maya Chen".into(),
                invited_by_color: "indigo".into(),
                projects: vec![
                    InviteProjectInfo { name: "Personal Website".into(), role: "editor".into() },
                    InviteProjectInfo { name: "ترجمة الموقع".into(), role: "viewer".into() },
                ],
            },
        ));
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn reset_password() {
    shoot_auth("m3-reset", |auth| {
        auth.step = Step::Reset;
        auth.reset = Some(("Qm9vZDNkYXk".into(), ResetInfo { name: "نورة الحربي".into() }));
    });
}
