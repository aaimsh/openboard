//! Screenshots of the screens with Arabic work items and names, rendered by the platform's headless
//! renderer (wgpu on Linux, Metal on macOS; Windows has none in this GPUI). Run with
//! `cargo test -p ob-app --test screen_shots -- --ignored --test-threads=1`. Images go to
//! `OB_RTL_SHOTS` (default `target/rtl-shots`), next to the Arabic corpus.
mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{AppContext, Entity, HeadlessAppContext, base::Root, px, size};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::{Overlay, Secret};
use ob_app::state::settings::{Accent, Appearance, Layout};
use ob_app::state::ui::{Leave, Ui};
use ob_app::views::auth::{AuthView, Step};
use ob_app::views::shell::Shell;
use ob_client::calls::Call;
use ob_client::fixtures::*;
use ob_client::query::DoneWindow;
use ob_client::store::{Cmd, Conn, Update};
use ob_sdk::auth::{InviteInfo, InviteProjectInfo, ResetInfo};
use ob_shared::chat::person_mention;
use ob_shared::model::{PinKind, Priority, ProjectRole, TaskKind, ThemeMode, Visibility, WorkspaceRole};
use ob_shared::records::{
    InviteProjectRecord, InviteRecord, MessageRecord, ModuleRecord, PinRecord, ProjectMemberRecord, Snapshot, Theme,
};
use ob_shared::wire::Live;

fn shots_dir() -> std::path::PathBuf {
    std::env::var_os("OB_RTL_SHOTS")
        .map(Into::into)
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/rtl-shots"))
}

pub const NOTES: &str = "## خطة العمل\n\nنبدأ بـ **التصميم** ثم ننتقل إلى البرمجة مع فريق OpenBoard.\n\n- مراجعة الألوان\n- [ ] اختبار الصفحة على الجوال\n- [x] كتابة النصوص 2026\n\n> مُلاحظة: التسليم يوم الخميس.";

fn workspace() -> Snapshot {
    let mut s = chat_world(OWNER);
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
    // Unread messages: in #leads one mentions the owner.
    let leads = s.reads.get_mut(&uid(LEADS)).unwrap();
    (leads.newest_seq, leads.unread, leads.mentions) = (2, 2, vec![2]);
    let web = s.reads.get_mut(&uid(WEB_CHANNEL)).unwrap();
    (web.newest_seq, web.unread) = (4, 4);
    let general = s.reads.get_mut(&uid(GENERAL)).unwrap();
    (general.last_read_seq, general.newest_seq, general.unread) = (3, 5, 1);
    s.channels.get_mut(&uid(GENERAL)).unwrap().topic = "Company-wide news and questions".into();
    // Mentions in notes: a person, work items (one with an Arabic title), and where WEB-1 is
    // mentioned.
    s.tasks.get_mut(&uid(11)).unwrap().notes = format!(
        "Ask {} about the logo, and see @WEB-3 first.\n\nThe old one is in @SEC-1.",
        person_mention(uid(MEMBER), "Omar Member")
    );
    s.tasks.get_mut(&uid(12)).unwrap().notes = "Waits on @WEB-1.".into();
    add_pages(&mut s);
    s
}

const HOW: u128 = 404;
const ARABIC: u128 = 405;
const ABOUT_AR: u128 = 406;
const OLD_NOTES: u128 = 407;

pub const HANDBOOK_TEXT: &str = "# Team handbook\n\nHow Acme Studio works. Start with **Onboarding**.\n\n- Boards live per project.\n- Chat in the project channel, not in DMs, so guests can follow along.\n- Docs autosave. One person edits at a time.";

pub const ARABIC_TEXT: &str = "# دليل الكتابة بالعربية\n\nهذه الصفحة تختبر **اتجاه النص** في كل فقرة على حدة.\n\n- اكتب الأرقام هكذا: ١٢٣ أو 123، كلاهما صحيح.\n- المعرّفات مثل WEB-12 والروابط مثل https://example.com/ar تبقى بترتيبها اللاتيني.\n- التشكيل: مَرْحَبًا بِكُمْ — ولام ألف: لا، لأن.\n- [x] كتابة النصوص\n\nThis paragraph is English, so it reads left to right, even though the page title is Arabic.\n\n> اقتباس: الشريط يظهر على اليمين في الفقرة العربية.\n\n```\ncode blocks stay left to right\n```";

pub const PLAN_TEXT: &str = "# Content plan\n\n| Page | Owner |\n|---|---|\n| About | Rami |\n| Contact | Lina |\n\nShip the English site first, then Arabic.";

/// The prototype's pages on the fixtures' projects: the handbook with two pages under it, an
/// Arabic page, the website's content plan with an Arabic page under it and an archived one.
fn add_pages(s: &mut Snapshot) {
    let how = format!(
        "## Lanes\n\nBacklog stays first. Done stays last.\n\n## Keys\n\nEvery task has an id like `WEB-1`. Paste one in chat and people can find it with ⌘K.\n\n## Mentions\n\nType @ to mention a person, a work item like @WEB-1, or a page like {}. People who can’t see the item get “Hidden work item” with no title.",
        ob_shared::chat::doc_mention(uid(PLAN), "Content plan")
    );
    let about = "# من نحن\n\nنحن استوديو صغير يصمّم مواقع وتطبيقات منذ عام ٢٠٢٠.\n\nعملنا مع أكثر من 40 عميلاً، منهم مشروع WEB-12 الذي فاز بجائزة.\n\nللتواصل: https://example.com/ar/contact";
    let mut old = doc(
        OLD_NOTES,
        Some(WEB),
        None,
        "Old launch notes",
        "# Old launch notes\n\nSuperseded by the content plan.",
        "c",
    );
    old.archived_at = Some(chrono::Utc::now() - chrono::Duration::days(3));
    let pages = [
        doc(HANDBOOK, None, None, "Team handbook", HANDBOOK_TEXT, "a"),
        doc(
            ONBOARDING,
            None,
            Some(HANDBOOK),
            "Onboarding",
            "# Onboarding\n\n1. Accept your invite link.\n2. Set a password (at least 10 characters).\n3. Pin the projects you work on.\n\n> Guests see only the projects they were added to.",
            "a",
        ),
        doc(HOW, None, Some(HANDBOOK), "How we use OpenBoard", &how, "b"),
        doc(ARABIC, None, None, "دليل الكتابة بالعربية", ARABIC_TEXT, "b"),
        doc(PLAN, Some(WEB), None, "Content plan", PLAN_TEXT, "a"),
        doc(ABOUT_AR, Some(WEB), Some(PLAN), "صفحة من نحن — مسودة", about, "a"),
        old,
        doc(SPEC, Some(SECRET), None, "Spec", "Secret spec", "a"),
    ];
    for mut d in pages {
        d.version = 3;
        d.updated_at = chrono::Utc::now() - chrono::Duration::hours(5);
        s.docs.insert(d.id, d);
    }
}

/// A message written `minutes` ago.
fn said(channel: u128, seq: i64, author: u128, minutes: i64, body: &str) -> MessageRecord {
    let mut m = message(channel, seq, author, body);
    m.created_at = chrono::Utc::now() - chrono::Duration::minutes(minutes);
    m
}

/// #general as the prototype has it: Markdown, a mention of the owner, a work item with an
/// Arabic title, Arabic with Latin ids and links, an edited message, and new ones under a line.
fn general_messages() -> Vec<MessageRecord> {
    let mut edited = said(
        GENERAL,
        4,
        OWNER,
        12,
        "Looks great. One fix: keep **WEB-1** and the URL https://example.com/ar in Latin order inside the Arabic sentence.",
    );
    edited.edited_at = Some(chrono::Utc::now());
    vec![
        said(
            GENERAL,
            1,
            OWNER,
            900,
            "Welcome to **OpenBoard Online**, everyone. Boards, chat and docs now live in one place.",
        ),
        said(
            GENERAL,
            2,
            MEMBER,
            40,
            &format!("{} can you look at @WEB-3 before lunch?", person_mention(uid(OWNER), "Maya Owner")),
        ),
        said(GENERAL, 3, MEMBER, 30, "تمام، سأبدأ بالترجمة اليوم. The Arabic version will be WEB-2."),
        edited,
        said(GENERAL, 5, MEMBER, 2, "Found a crash in `import` with an empty lane, filed as @WEB-4."),
    ]
}

fn shoot(name: &str, view: View, overlay: Option<Overlay>) {
    shoot_with(name, view, overlay, |_| {});
}

/// Like `shoot`, after `prep` has fed the window what the server would answer.
fn shoot_with(name: &str, view: View, overlay: Option<Overlay>, prep: impl FnOnce(&mut Ui) + 'static) {
    shoot_answering(name, view, overlay, prep, |_| None);
}

/// Like `shoot_with`, and once the window is drawn, gives it the server's answer to each call it
/// made (`answer` returns None for one left unanswered).
fn shoot_answering(
    name: &str,
    view: View,
    overlay: Option<Overlay>,
    prep: impl FnOnce(&mut Ui) + 'static,
    answer: impl Fn(&Call) -> Option<serde_json::Value>,
) {
    shoot_checking(name, view, overlay, prep, answer, |_, _| {}, |_| {});
}

/// Like `shoot_answering`; then `act` works the drawn window (a drag in progress, say) before the
/// picture, and `check` reads the picture's pixels (`[r, g, b, a]`, at twice the window's size).
fn shoot_checking(
    name: &str,
    view: View,
    overlay: Option<Overlay>,
    prep: impl FnOnce(&mut Ui) + 'static,
    answer: impl Fn(&Call) -> Option<serde_json::Value>,
    act: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App),
    check: impl FnOnce(&dyn Fn(u32, u32) -> [u8; 4]),
) {
    if cfg!(target_os = "windows") {
        eprintln!("skipped: no headless renderer on Windows");
        return;
    }
    let text_system = common::platform_text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(ob_app::icons::AppAssets), || {
        gpui_kit::platform::current_headless_renderer()
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        ob_app::text::init(cx);
    });
    let (tx, mut cmds) = tokio::sync::mpsc::unbounded_channel();
    let made: Rc<RefCell<Option<Entity<Ui>>>> = Rc::default();
    let keep = made.clone();
    let window = cx
        .open_window(size(px(1360.), px(820.)), move |window, cx| {
            let ui = cx.new(|_| {
                let mut ui = Ui::new();
                ui.attach(tx);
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
            *keep.borrow_mut() = Some(ui.clone());
            let shell = cx.new(|cx| Shell::new(ui, None, cx));
            cx.new(|cx| Root::new(shell, window, cx))
        })
        .expect("window");
    cx.run_until_parked();
    // The sheet is built during the first frame; draw again so it shows.
    let _ = cx.capture_screenshot(window.into());
    cx.run_until_parked();
    let ui = made.borrow().clone().expect("the window's state");
    let mut answered = false;
    while let Ok(cmd) = cmds.try_recv() {
        if let Cmd::Call { id, call } = cmd
            && let Some(value) = answer(&call)
        {
            cx.update(|cx| {
                ui.update(cx, |ui, cx| {
                    ui.receive(Update::Answer { id, result: Ok(value) }, t0());
                    cx.notify();
                })
            });
            answered = true;
        }
    }
    if answered {
        cx.run_until_parked();
        let _ = cx.capture_screenshot(window.into());
        cx.run_until_parked();
    }
    cx.update_window(window.into(), |_, w, cx| act(w, cx)).unwrap();
    cx.run_until_parked();
    let _ = cx.capture_screenshot(window.into());
    cx.run_until_parked();
    let image = cx.capture_screenshot(window.into()).expect("screenshot (is a renderer available?)");
    let dir = shots_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}-{}.png", std::env::consts::OS));
    image.save(&path).unwrap();
    eprintln!("saved {}", path.display());
    check(&|x, y| image.get_pixel(x, y).0);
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
    shoot_answering(
        "m3-account",
        View::Account,
        None,
        |_| {},
        |call| match call {
            Call::Sessions => Some(sessions_json()),
            Call::ApiTokens => Some(serde_json::json!([])),
            _ => None,
        },
    );
}

fn sessions_json() -> serde_json::Value {
    serde_json::json!([
        { "id": uid(70), "label": "Linux · OpenBoard Online 0.1", "created_at": t0(), "last_used_at": t0(), "current": true },
        { "id": uid(71), "label": "Mac · OpenBoard Online 0.1", "created_at": t0(), "last_used_at": t0() - chrono::Duration::days(2), "current": false },
    ])
}

/// A token for agents, one for a report that only reads and never expires, and one expired.
fn api_tokens_json() -> serde_json::Value {
    use chrono::Duration;
    serde_json::json!([
        { "id": uid(80), "name": "Claude Code on my laptop", "scope": "write", "created_at": t0() - Duration::days(3),
          "last_used_at": t0() - Duration::hours(1), "expires_at": t0() + Duration::days(87) },
        { "id": uid(81), "name": "Weekly report", "scope": "read", "created_at": t0() - Duration::days(40),
          "last_used_at": null, "expires_at": null },
        { "id": uid(82), "name": "Old import script", "scope": "write", "created_at": t0() - Duration::days(120),
          "last_used_at": t0() - Duration::days(95), "expires_at": t0() - Duration::days(30) },
    ])
}

fn answer_account(call: &Call) -> Option<serde_json::Value> {
    match call {
        Call::Sessions => Some(sessions_json()),
        Call::ApiTokens => Some(api_tokens_json()),
        _ => None,
    }
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn account_with_api_tokens() {
    use gpui_kit::test::TestWindowExt as _;
    let down = gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-600.)));
    shoot_checking(
        "m7-account-api-tokens",
        View::Account,
        None,
        |_| {},
        answer_account,
        // Down to the tokens.
        move |w, cx| w.scroll(gpui_kit::ElementId::Name("account".into()), down, cx),
        |_| {},
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn new_api_token() {
    shoot_answering("m7-new-api-token", View::Account, Some(Overlay::NewToken), |_| {}, answer_account);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn api_token_ready() {
    let ready = Overlay::TokenReady {
        name: "Claude Code on my laptop".into(),
        secret: Secret(format!("obo_{}", "Xq7r2VfK9mWc4LpZ8tYb3NdH6sJe1GuA5kRo0iEwTnB")),
        scope: ob_shared::model::TokenScope::Write,
        expires_at: Some(t0() + chrono::Duration::days(90)),
    };
    shoot_answering("m7-api-token-ready", View::Account, Some(ready), |_| {}, answer_account);
}

/// A work item renamed, its change on its way when the person quits (offline: not reaching the
/// server).
fn quitting(ui: &mut Ui, offline: bool) {
    let patch = ob_client::ops::TaskPatch { title: Some("Header v2".into()), ..Default::default() };
    ui.change(ob_client::ops::Op::UpdateTask { id: uid(11), patch }, t0());
    if offline {
        ui.receive(Update::Status(Conn::Offline { reason: "gone".into(), retry_in_secs: 4 }), t0());
    }
    ui.leave(Leave::Quit, t0());
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn quit_while_saving() {
    shoot_with("m7-quit-saving", View::Project { id: uid(WEB), tab: Tab::Board }, None, |ui| quitting(ui, false));
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn quit_while_offline() {
    shoot_with("m7-quit-offline", View::Project { id: uid(WEB), tab: Tab::Board }, None, |ui| quitting(ui, true));
}

/// The sign-in window at one of its steps, as `prep` sets it.
fn shoot_auth(name: &str, prep: impl FnOnce(&mut AuthView) + 'static) {
    if cfg!(target_os = "windows") {
        eprintln!("skipped: no headless renderer on Windows");
        return;
    }
    let text_system = common::platform_text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(ob_app::icons::AppAssets), || {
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

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn channel() {
    shoot_with("m4-channel", View::Channel(uid(GENERAL)), None, |ui| {
        ui.receive(Update::Live(Live::Online { users: vec![uid(MEMBER)] }), t0());
        ui.receive(Update::Messages { channel: uid(GENERAL), before: None, result: Ok(general_messages()) }, t0());
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn direct_message() {
    shoot_with("m4-dm", View::Channel(uid(DM_OWNER_MEMBER)), None, |ui| {
        ui.receive(Update::Live(Live::Online { users: vec![uid(MEMBER)] }), t0());
        let page = vec![
            said(DM_OWNER_MEMBER, 1, MEMBER, 60, "مرحباً، متى يصل الدش الجديد؟"),
            said(DM_OWNER_MEMBER, 2, OWNER, 55, "Thursday. سأرسل لك التفاصيل."),
        ];
        ui.receive(Update::Messages { channel: uid(DM_OWNER_MEMBER), before: None, result: Ok(page) }, t0());
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn new_channel() {
    shoot("m4-new-channel", View::Home, Some(Overlay::NewChannel));
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn private_channel_members() {
    shoot_with("m4-channel-members", View::Channel(uid(LEADS)), Some(Overlay::ChannelMembers(uid(LEADS))), |ui| {
        ui.receive(Update::Messages { channel: uid(LEADS), before: None, result: Ok(vec![]) }, t0());
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn new_direct_message() {
    shoot("m4-new-dm", View::Home, Some(Overlay::NewDm));
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn work_item_mentioned_in() {
    // WEB-1: the server lists the messages that mention it; the notes of WEB-2 mention it too.
    let found = [
        said(GENERAL, 6, MEMBER, 3, "Moved @WEB-1 to review."),
        said(DM_OWNER_MEMBER, 3, MEMBER, 50, "Is @WEB-1 waiting on the logo?"),
    ];
    shoot_answering(
        "m4-task-mentions",
        View::Project { id: uid(WEB), tab: Tab::Board },
        Some(Overlay::Task(uid(11))),
        |ui| ui.receive(Update::Live(Live::Online { users: vec![uid(MEMBER)] }), t0()),
        move |call| matches!(call, Call::TaskMentions { .. }).then(|| serde_json::json!(found)),
    );
}

// --- M5: pages ---

fn revision(n: u128, version: i64, note: &str, who: u128, hours: i64, content: &str) -> serde_json::Value {
    serde_json::json!({ "id": uid(n), "doc_id": uid(HANDBOOK), "version": version, "content": content,
        "actor_id": uid(who), "note": note, "at": chrono::Utc::now() - chrono::Duration::hours(hours) })
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn page_being_edited() {
    // The owner typed a line: they hold the page (the green line) and it is being saved. The
    // server lists a message that mentions the page.
    let found = [said(
        GENERAL,
        6,
        MEMBER,
        20,
        &format!("New here? Read the {} first.", ob_shared::chat::doc_mention(uid(HANDBOOK), "Team handbook")),
    )];
    shoot_answering(
        "m5-page",
        View::Doc(uid(HANDBOOK)),
        None,
        |ui| {
            let typed = format!("{HANDBOOK_TEXT}\n- Pages show who is editing them.");
            ui.type_doc(uid(HANDBOOK), typed, chrono::Utc::now());
        },
        move |call| matches!(call, Call::DocMentions { .. }).then(|| serde_json::json!(found)),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn arabic_page() {
    shoot_answering(
        "m5-page-arabic",
        View::Doc(uid(ARABIC)),
        None,
        |_| {},
        |call| matches!(call, Call::DocMentions { .. }).then(|| serde_json::json!([])),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn page_someone_else_is_editing() {
    shoot_answering(
        "m5-page-someone-editing",
        View::Doc(uid(PLAN)),
        None,
        |ui| {
            let frame = Live::DocFrame {
                doc_id: uid(PLAN),
                user_id: uid(MEMBER),
                content: format!("{PLAN_TEXT}\n\nThe Arabic site follows two weeks later"),
                until: Some(chrono::Utc::now() + chrono::Duration::seconds(22)),
            };
            ui.receive(Update::Live(frame), t0());
        },
        |call| matches!(call, Call::DocMentions { .. }).then(|| serde_json::json!([])),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn project_docs_tab() {
    shoot_with("m5-project-docs", View::Project { id: uid(WEB), tab: Tab::Docs }, None, |ui| {
        let lease = Live::DocLease {
            doc_id: uid(PLAN),
            user_id: Some(uid(MEMBER)),
            until: Some(chrono::Utc::now() + chrono::Duration::seconds(22)),
        };
        ui.receive(Update::Live(lease), t0());
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn page_history() {
    shoot_answering(
        "m5-history",
        View::Doc(uid(HANDBOOK)),
        None,
        |ui| ui.open_history(uid(HANDBOOK)),
        |call| match call {
            Call::DocRevisions { .. } => Some(serde_json::json!([
                revision(83, 3, "edited", MEMBER, 5, HANDBOOK_TEXT),
                revision(82, 2, "restored", OWNER, 26, "# Team handbook\n\nHow Acme Studio works."),
                revision(
                    81,
                    1,
                    "created",
                    OWNER,
                    48,
                    "# Team handbook\n\nHow Acme Studio works. Start with **Onboarding**."
                ),
            ])),
            Call::DocMentions { .. } => Some(serde_json::json!([])),
            _ => None,
        },
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn save_conflict() {
    shoot_answering(
        "m5-conflict",
        View::Doc(uid(HANDBOOK)),
        Some(Overlay::DocConflict {
            doc: uid(HANDBOOK),
            mine: format!("{HANDBOOK_TEXT}\n- Pages show who is editing them."),
            theirs: format!("{HANDBOOK_TEXT}\n- Guests read the pages of their projects."),
            theirs_version: 4,
            by: Some(uid(MEMBER)),
        }),
        |_| {},
        |call| matches!(call, Call::DocMentions { .. }).then(|| serde_json::json!([])),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn unsaved_text() {
    shoot_answering(
        "m5-unsaved",
        View::Doc(uid(PLAN)),
        Some(Overlay::DocUnsaved {
            doc: uid(PLAN),
            mine: format!("{PLAN_TEXT}\n\nArabic second."),
            why: "This page was archived. Your change wasn't saved.".into(),
        }),
        |_| {},
        |call| matches!(call, Call::DocMentions { .. }).then(|| serde_json::json!([])),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn move_page() {
    shoot_answering(
        "m5-move",
        View::Doc(uid(ONBOARDING)),
        Some(Overlay::MoveDoc(uid(ONBOARDING))),
        |_| {},
        |call| matches!(call, Call::DocMentions { .. }).then(|| serde_json::json!([])),
    );
}

// --- M6: Settings, light and dark, Display options, List ---

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn settings_screen() {
    shoot("m6-settings", View::Settings, None);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn board_in_dark() {
    shoot_with("m6-board-dark", View::Project { id: uid(WEB), tab: Tab::Board }, None, |ui| {
        ui.settings.appearance = Appearance::Dark;
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn task_sheet_in_dark_with_teal() {
    shoot_with("m6-task-dark", View::Project { id: uid(WEB), tab: Tab::Board }, Some(Overlay::Task(uid(13))), |ui| {
        ui.settings.appearance = Appearance::Dark;
        ui.settings.accent = Accent::Teal;
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn board_as_a_list() {
    shoot_with("m6-list", View::Project { id: uid(WEB), tab: Tab::Board }, None, |ui| {
        ui.settings.layout = Layout::List;
        ui.settings.done_window = DoneWindow::Month;
    });
}

// --- M6: the Overview, Project Settings, the icon picker, the theme editor, themes ---

/// WEB with a description, an icon and a three-color theme with grain.
fn themed(ui: &mut Ui, icon: &str, theme: Theme) {
    let mut snap = ui.store.shown().cloned().expect("loaded");
    let web = snap.projects.get_mut(&uid(WEB)).unwrap();
    web.icon = icon.into();
    web.theme = theme;
    web.notes = "The public website, in English and Arabic: الموقع العام بالعربية والإنجليزية.".into();
    ui.receive(Update::Snapshot(Box::new(snap)), t0());
}

fn three_colors() -> Theme {
    Theme {
        colors: vec!["#6E5BF0".into(), "#C45BD8".into(), "#F76B15".into()],
        mode: ThemeMode::Auto,
        intensity: 60,
        grain: 40,
    }
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn overview() {
    shoot_with("m6-overview", View::Project { id: uid(WEB), tab: Tab::Overview }, None, |ui| {
        themed(ui, "hammer.fill", three_colors());
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn project_settings() {
    shoot_with(
        "m6-project-settings",
        View::Project { id: uid(WEB), tab: Tab::Board },
        Some(Overlay::ProjectSettings(uid(WEB))),
        |ui| themed(ui, "hammer.fill", three_colors()),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn icon_picker_on_emoji() {
    shoot_with(
        "m6-icon-picker",
        View::Project { id: uid(WEB), tab: Tab::Board },
        Some(Overlay::ProjectIcon(uid(WEB))),
        |ui| themed(ui, "🚀", three_colors()),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn theme_editor() {
    shoot_with(
        "m6-theme-editor",
        View::Project { id: uid(WEB), tab: Tab::Board },
        Some(Overlay::Theme(uid(WEB))),
        |ui| themed(ui, "🚀", three_colors()),
    );
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn dark_themed_sidebar_in_a_light_window() {
    shoot_with("m6-theme-dark-sidebar", View::Project { id: uid(WEB), tab: Tab::Board }, None, |ui| {
        let theme =
            Theme { colors: vec!["#12A594".into(), "#0090FF".into()], mode: ThemeMode::Dark, intensity: 80, grain: 70 };
        themed(ui, "leaf.fill", theme);
    });
}

// --- M6: Pinned, Manage Projects, Import ---

/// The owner's pins: two work items and a module in WEB, one in Secret; a mobile app project
/// with an Arabic name, and an archived one.
fn pinned_and_projects(ui: &mut Ui) {
    let mut snap = ui.store.shown().cloned().expect("loaded");
    let web = snap.projects.get_mut(&uid(WEB)).unwrap();
    web.icon = "hammer.fill".into();
    web.theme = three_colors();
    let module = ModuleRecord {
        id: uid(601),
        project_id: uid(WEB),
        name: "Launch".into(),
        description: String::new(),
        position: "a".into(),
    };
    snap.modules.insert(module.id, module);
    let pins = [
        (901, WEB, 15, PinKind::Task, "a"),
        (902, WEB, 601, PinKind::Module, "b"),
        (903, WEB, 11, PinKind::Task, "c"),
        (904, SECRET, 21, PinKind::Task, "a"),
    ];
    for (n, project, item, kind, position) in pins {
        let pin =
            PinRecord { id: uid(n), project_id: uid(project), kind, item_id: uid(item), position: position.into() };
        snap.pins.insert(pin.id, pin);
    }
    let (id, mut app) = project(300, "APP", "تطبيق الجوال", Visibility::Open, "c");
    app.icon = "📱".into();
    app.theme = Theme { colors: vec!["#12A594".into()], mode: ThemeMode::Auto, intensity: 50, grain: 0 };
    snap.projects.insert(id, app);
    let (id, mut old) = project(301, "OLD", "Old website", Visibility::Open, "d");
    old.archived_at = Some(t0());
    old.icon = "archivebox.fill".into();
    snap.projects.insert(id, old);
    ui.receive(Update::Snapshot(Box::new(snap)), t0());
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn pinned_by_project() {
    shoot_with("m6-pinned", View::Pinned, None, pinned_and_projects);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn manage_projects() {
    shoot_with("m6-manage-projects", View::Home, Some(Overlay::ManageProjects), pinned_and_projects);
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn dragging_a_project_in_the_dark() {
    use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, PlatformInput, point, test::TestWindowExt};
    // Dark, the mobile app project being dragged above Website in Manage Projects: the line shows
    // where it lands, and the name it carries reads light on dark.
    let preview: Rc<std::cell::Cell<(f32, f32)>> = Rc::default();
    let at = preview.clone();
    shoot_checking(
        "m6-drag-dark",
        View::Home,
        Some(Overlay::ManageProjects),
        |ui| {
            pinned_and_projects(ui);
            ui.settings.appearance = Appearance::Dark;
        },
        |_| None,
        move |w, cx| {
            let app = w.find(common::screen::eid(&common::screen::id("manage-project", 300))).bounds();
            let web = w.find(common::screen::eid(&common::screen::id("manage-project", WEB))).bounds();
            let (from, to) = (app.center(), web.origin + point(px(60.), px(4.)));
            let step = |f: f32| point(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
            let modifiers = Modifiers::default();
            w.dispatch_event(
                PlatformInput::MouseMove(MouseMoveEvent { position: from, pressed_button: None, modifiers }),
                cx,
            );
            let down = MouseDownEvent {
                button: MouseButton::Left,
                position: from,
                modifiers,
                click_count: 1,
                first_mouse: false,
            };
            w.dispatch_event(PlatformInput::MouseDown(down), cx);
            for i in 1..=8 {
                let moved = MouseMoveEvent {
                    position: step(i as f32 / 8.),
                    pressed_button: Some(MouseButton::Left),
                    modifiers,
                };
                w.dispatch_event(PlatformInput::MouseMove(moved), cx);
            }
            // The preview keeps the place in the row where the drag began (the first step).
            let origin = to - (step(1. / 8.) - app.origin);
            at.set((f32::from(origin.x), f32::from(origin.y)));
        },
        move |pixel| {
            let (x, y) = preview.get();
            let mut light = 0;
            for dx in 8..232 {
                for dy in 6..26 {
                    let [r, g, b, _] = pixel(((x + dx as f32) * 2.) as u32, ((y + dy as f32) * 2.) as u32);
                    if 0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32 > 190. {
                        light += 1;
                    }
                }
            }
            assert!(light > 40, "the dragged name reads light on dark: {light} light pixels");
        },
    );
}

fn export_file() -> serde_json::Value {
    serde_json::json!({ "version": 3, "projects": [], "tasks": [] })
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn import_merge_or_replace() {
    shoot_with("m6-import", View::Home, None, |ui| {
        ui.begin_import("OpenBoard Export 2026-12-05.json".into(), export_file());
    });
}

#[test]
#[ignore = "needs a GPU or software renderer; run with --ignored"]
fn import_replace_all_asks_again() {
    shoot_with("m6-import-replace", View::Home, None, |ui| {
        ui.begin_import("OpenBoard Export 2026-12-05.json".into(), export_file());
        if let Some(i) = ui.import.as_mut() {
            i.step = ob_app::state::ui::ImportStep::ConfirmReplace;
        }
    });
}
