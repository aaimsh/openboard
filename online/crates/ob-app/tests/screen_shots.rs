//! Screenshots of the M2 screens with Arabic work items, rendered by the platform's headless
//! renderer (wgpu on Linux, Metal on macOS; Windows has none in this GPUI). Run with
//! `cargo test -p ob-app --test screen_shots -- --ignored --test-threads=1`. Images go to
//! `OB_RTL_SHOTS` (default `target/rtl-shots`), next to the Arabic corpus.
mod common;

use std::sync::Arc;

use gpui_kit::{AppContext, HeadlessAppContext, base::Root, px, size};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::ui::Ui;
use ob_app::views::shell::Shell;
use ob_client::fixtures::*;
use ob_client::store::{Conn, Update};
use ob_shared::model::{Priority, TaskKind};
use ob_shared::records::Snapshot;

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
    s
}

fn shoot(name: &str, view: View, overlay: Option<Overlay>) {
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
                ui.go(view);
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
