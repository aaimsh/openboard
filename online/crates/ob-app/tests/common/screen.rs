//! A signed-in window for the screen tests, driven like a person would: clicks, drags and keys on
//! a real window, with the workspace fed in the way the live session feeds it. What leaves the
//! window is read from the command channel the session would read: changes and calls.
#![allow(dead_code)]
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::{AnyWindowHandle, AppContext, ElementId, Entity, TestAppContext, px, size, test::TestWindowExt};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::settings::Settings;
use ob_app::state::ui::{Leave, Ui};
use ob_app::views::actions;
use ob_app::views::shell::Shell;
use ob_client::calls::{Call, CallId};
use ob_client::fixtures::*;
use ob_client::ops::Op;
use ob_client::store::{Cmd, Conn, Update};
use ob_shared::records::{MessageRecord, Snapshot};
use ob_shared::wire::Live;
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
    ops: Vec<(u64, Op)>,
    calls: Vec<(CallId, Call)>,
    fetches: Vec<(Uuid, Option<i64>)>,
    lives: Vec<Live>,
    /// What the shell asked the app to do once everything reached the server: quit, sign out,
    /// close the window.
    left: Rc<RefCell<Vec<Leave>>>,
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
    build(me, snap, view, window_size, Settings::new(), None)
}

/// Like `open`, with these settings, kept in `dir` (`None` keeps them nowhere).
pub fn open_with_settings(me: u128, snap: Snapshot, view: View, settings: Settings, dir: Option<PathBuf>) -> Screen {
    build(me, snap, view, size(px(1400.), px(900.)), settings, dir)
}

fn build(
    me: u128,
    snap: Snapshot,
    view: View,
    window_size: gpui_kit::Size<gpui_kit::Pixels>,
    settings: Settings,
    dir: Option<PathBuf>,
) -> Screen {
    let mut cx = real_text_cx();
    cx.update(|cx| {
        gpui_kit::init(cx);
        actions::bind_keys(cx);
    });
    let (tx, cmds) = unbounded_channel();
    let ui = cx.new(|_| {
        let mut ui = Ui::with_settings(settings, dir);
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
    let left = Rc::new(RefCell::new(Vec::new()));
    let heard = left.clone();
    cx.update(|cx| cx.subscribe(&shell, move |_, ev: &Leave, _| heard.borrow_mut().push(*ev)).detach());
    // Nothing is given focus here, as in the app after signing in: the shell takes it itself. The
    // window is the active one, as for a person using it (fields hear that they were left).
    let mut s =
        Screen { cx, window, shell, ui, cmds, ops: vec![], calls: vec![], fetches: vec![], lives: vec![], left };
    s.act(|w, _, _| w.activate_window());
    s
}

pub fn board(me: u128) -> Screen {
    open(me, world(me), View::Project { id: uid(WEB), tab: Tab::Board })
}

/// A channel open in the window of `me`, with the chat fixtures.
pub fn in_channel(me: u128, channel: u128) -> Screen {
    open(me, chat_world(me), View::Channel(uid(channel)))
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

    /// Goes to `view`, as the sidebar or a link would.
    pub fn go_to(&mut self, view: View) {
        self.act(move |_, cx, shell| shell.update(cx, |sh, cx| sh.go(view, cx)));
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

    /// Presses the mouse at `from`, moves it to `to` and lets go there.
    pub fn drag(&mut self, from: gpui_kit::Point<gpui_kit::Pixels>, to: gpui_kit::Point<gpui_kit::Pixels>) {
        self.act(move |w, cx, _| w.drag(from, to, cx));
    }

    /// Presses the mouse at `from` and moves it to `to` without letting go: a drag in progress.
    pub fn drag_hold(&mut self, from: gpui_kit::Point<gpui_kit::Pixels>, to: gpui_kit::Point<gpui_kit::Pixels>) {
        use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, PlatformInput, point};
        self.act(move |w, cx, _| {
            let modifiers = Modifiers::default();
            let at = |f: f32| point(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f);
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
            for step in 1..=8 {
                let moved = MouseMoveEvent {
                    position: at(step as f32 / 8.),
                    pressed_button: Some(MouseButton::Left),
                    modifiers,
                };
                w.dispatch_event(PlatformInput::MouseMove(moved), cx);
            }
        });
    }

    /// Lets go of the mouse at `at`, ending a drag held with `drag_hold`.
    pub fn release(&mut self, at: gpui_kit::Point<gpui_kit::Pixels>) {
        use gpui_kit::{Modifiers, MouseButton, MouseUpEvent, PlatformInput};
        self.act(move |w, cx, _| {
            let up = MouseUpEvent {
                button: MouseButton::Left,
                position: at,
                modifiers: Modifiers::default(),
                click_count: 1,
            };
            w.dispatch_event(PlatformInput::MouseUp(up), cx);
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

    /// Where `target` is drawn in the window.
    pub fn bounds(&mut self, target: &str) -> gpui_kit::Bounds<gpui_kit::Pixels> {
        let t = target.to_string();
        self.cx.update_window(self.window, |_, w, _| w.find(eid(&t)).bounds()).unwrap()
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
                Cmd::Perform { op, change } => self.ops.push((op, change)),
                Cmd::Call { id, call } => self.calls.push((id, call)),
                Cmd::FetchMessages { channel, before } => self.fetches.push((channel, before)),
                Cmd::Live(live) => self.lives.push(live),
                _ => {}
            }
        }
    }

    /// The changes sent to the server since the last look.
    pub fn sent(&mut self) -> Vec<Op> {
        self.pump();
        std::mem::take(&mut self.ops).into_iter().map(|(_, op)| op).collect()
    }

    /// Like `sent`, with the ids the server's answers name.
    pub fn sent_with_ids(&mut self) -> Vec<(u64, Op)> {
        self.pump();
        std::mem::take(&mut self.ops)
    }

    /// The message pages asked for since the last look: channel, and the seq they come before.
    pub fn fetches(&mut self) -> Vec<(Uuid, Option<i64>)> {
        self.pump();
        std::mem::take(&mut self.fetches)
    }

    /// The live frames sent (typing) since the last look.
    pub fn lives(&mut self) -> Vec<Live> {
        self.pump();
        std::mem::take(&mut self.lives)
    }

    /// The server sends a page of a channel's messages.
    pub fn page(&mut self, channel: u128, before: Option<i64>, messages: Vec<MessageRecord>) {
        self.receive(Update::Messages { channel: uid(channel), before, result: Ok(messages) });
    }

    /// The server accepts change `op`, written as event `seq`.
    pub fn done(&mut self, op: u64, seq: Option<i64>) {
        self.receive(Update::Done { op, result: Ok(seq) });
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

    /// What the shell asked the app to do since the last look (quit, sign out, close), each once
    /// everything typed had reached the server or the person said to go anyway.
    pub fn left(&mut self) -> Vec<Leave> {
        std::mem::take(&mut *self.left.borrow_mut())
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

    /// Time passes in the window, as the app's ticker lets it: page text goes out and is saved,
    /// leases end.
    pub fn tick(&mut self, now: chrono::DateTime<chrono::Utc>) {
        self.ui.update(&mut self.cx, |ui, cx| {
            ui.tick(now);
            cx.notify();
        });
        self.cx.run_until_parked();
        self.cx.update_window(self.window, |_, w, cx| w.render_frame(cx)).unwrap();
    }

    pub fn lane_of(&mut self, task: u128) -> Uuid {
        self.shown().tasks[&uid(task)].lane_id
    }
}
