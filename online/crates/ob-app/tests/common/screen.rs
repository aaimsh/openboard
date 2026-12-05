//! A signed-in window for the screen tests, driven like a person would: clicks, drags and keys on
//! a real window, with the workspace fed in the way the live session feeds it. What leaves the
//! window is read from the command channel the session would read: changes and calls.
#![allow(dead_code)]
use gpui_kit::{AnyWindowHandle, AppContext, ElementId, Entity, TestAppContext, px, size, test::TestWindowExt};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::ui::Ui;
use ob_app::views::actions;
use ob_app::views::shell::Shell;
use ob_client::calls::{Call, CallId};
use ob_client::fixtures::*;
use ob_client::ops::Op;
use ob_client::store::{Cmd, Conn, Update};
use ob_shared::records::Snapshot;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use uuid::Uuid;

use super::{open_window, real_text_cx};

pub const SECONDARY: &str = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };

pub struct Screen {
    pub cx: TestAppContext,
    pub window: AnyWindowHandle,
    pub shell: Entity<Shell>,
    pub ui: Entity<Ui>,
    cmds: UnboundedReceiver<Cmd>,
    ops: Vec<Op>,
    calls: Vec<(CallId, Call)>,
}

pub fn eid(s: &str) -> ElementId {
    ElementId::Name(s.to_string().into())
}

pub fn id(prefix: &str, n: u128) -> String {
    format!("{prefix}-{}", uid(n))
}

pub fn open(me: u128, snap: Snapshot, view: View) -> Screen {
    open_in(me, snap, view, size(px(1400.), px(900.)))
}

/// Like `open`, in a window of `window_size`.
pub fn open_in(me: u128, snap: Snapshot, view: View, window_size: gpui_kit::Size<gpui_kit::Pixels>) -> Screen {
    let mut cx = real_text_cx();
    cx.update(|cx| {
        gpui_kit::init(cx);
        actions::bind_keys(cx);
    });
    let (tx, cmds) = unbounded_channel();
    let ui = cx.new(|_| {
        let mut ui = Ui::new();
        ui.attach(tx);
        ui.today = Some(today());
        ui.server = "https://board.acme.test".into();
        ui.receive(Update::Snapshot(Box::new(snap)), t0());
        ui.receive(Update::Status(Conn::Live), t0());
        ui.go(view);
        ui
    });
    let _ = me;
    let u = ui.clone();
    let (window, shell) = open_window(&mut cx, window_size, move |_, cx| cx.new(|cx| Shell::new(u, None, cx)));
    let window: AnyWindowHandle = window.into();
    // Nothing is given focus here, as in the app after signing in: the shell takes it itself.
    let mut s = Screen { cx, window, shell, ui, cmds, ops: vec![], calls: vec![] };
    s.act(|_, _, _| {});
    s
}

pub fn board(me: u128) -> Screen {
    open(me, world(me), View::Project { id: uid(WEB), tab: Tab::Board })
}

impl Screen {
    /// Runs `f` on the window, then lets the window settle and draws a frame.
    pub fn act(&mut self, f: impl FnOnce(&mut gpui_kit::Window, &mut gpui_kit::App, &Entity<Shell>)) {
        let shell = self.shell.clone();
        self.cx
            .update_window(self.window, |_, w, cx| {
                w.render_frame(cx);
                f(w, cx, &shell);
            })
            .unwrap();
        self.cx.run_until_parked();
        self.cx.update_window(self.window, |_, w, cx| w.render_frame(cx)).unwrap();
    }

    pub fn click(&mut self, target: &str) {
        let t = target.to_string();
        self.act(move |w, cx, _| w.click(eid(&t), cx));
    }

    /// Scrolls `target` down by `by` pixels, as a mouse wheel or trackpad would.
    pub fn scroll_down(&mut self, target: &str, by: f32) {
        let t = target.to_string();
        self.act(move |w, cx, _| {
            w.scroll(eid(&t), gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-by))), cx)
        });
    }

    pub fn press(&mut self, key: &str) {
        let k = key.to_string();
        self.act(move |w, cx, _| w.press(&k, cx));
    }

    pub fn type_text(&mut self, text: &str) {
        let t = text.to_string();
        self.act(move |w, cx, _| w.input(&t, cx));
    }

    pub fn shows(&mut self, target: &str) -> bool {
        let t = target.to_string();
        self.cx.update_window(self.window, |_, w, _| w.try_find(eid(&t)).is_some()).unwrap()
    }

    pub fn overlay(&mut self) -> Option<Overlay> {
        self.ui.read_with(&self.cx, |ui, _| ui.overlays.current().cloned())
    }

    pub fn shown(&mut self) -> Snapshot {
        self.ui.read_with(&self.cx, |ui, _| ui.store.shown().cloned().expect("loaded"))
    }

    pub fn view(&mut self) -> View {
        self.ui.read_with(&self.cx, |ui, _| ui.view())
    }

    pub fn toasts(&mut self) -> Vec<String> {
        self.ui.read_with(&self.cx, |ui, _| ui.toasts().iter().map(|t| t.text.clone()).collect())
    }

    fn pump(&mut self) {
        while let Ok(cmd) = self.cmds.try_recv() {
            match cmd {
                Cmd::Perform { change, .. } => self.ops.push(change),
                Cmd::Call { id, call } => self.calls.push((id, call)),
                _ => {}
            }
        }
    }

    /// The changes sent to the server since the last look.
    pub fn sent(&mut self) -> Vec<Op> {
        self.pump();
        std::mem::take(&mut self.ops)
    }

    /// The calls sent to the server since the last look, with their ids.
    pub fn calls(&mut self) -> Vec<(CallId, Call)> {
        self.pump();
        std::mem::take(&mut self.calls)
    }

    /// The server answers call `id`.
    pub fn answer(&mut self, id: CallId, value: serde_json::Value) {
        self.receive(Update::Answer { id, result: Ok(value) });
    }

    /// What the clipboard holds.
    pub fn clipboard(&mut self) -> Option<String> {
        self.cx.read_from_clipboard().and_then(|c| c.text())
    }

    pub fn receive(&mut self, update: Update) {
        self.ui.update(&mut self.cx, |ui, cx| {
            ui.receive(update, t0());
            cx.notify();
        });
        self.cx.run_until_parked();
        self.cx.update_window(self.window, |_, w, cx| w.render_frame(cx)).unwrap();
    }

    pub fn lane_of(&mut self, task: u128) -> Uuid {
        self.shown().tasks[&uid(task)].lane_id
    }
}
