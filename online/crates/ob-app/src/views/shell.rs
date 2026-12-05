//! The window shell's commands: one action per command, shared by menu, shortcut, command bar and
//! button. Shortcuts use `secondary` (Cmd on macOS, Ctrl on Windows).
use gpui_kit::{
    App, Context, FocusHandle, InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Styled, Window, div,
    prelude::FluentBuilder as _,
};

use crate::state::overlay::{Overlay, Overlays};

gpui_kit::actions!(openboard, [OpenPalette, NewTask, CloseOverlay]);

/// Binds a shortcut. `secondary` resolves to Cmd on macOS and Ctrl elsewhere.
fn binding(keys: &str, action: impl gpui_kit::Action, context: &str, cx: &App) -> KeyBinding {
    let context = gpui_kit::KeyBindingContextPredicate::parse(context).ok().map(std::rc::Rc::new);
    KeyBinding::load(keys, Box::new(action), context, false, None, cx).expect("a valid shortcut")
}

pub fn bind_keys(cx: &mut App) {
    let bindings = [
        binding("secondary-k", OpenPalette, "Shell", cx),
        binding("secondary-n", NewTask, "Shell", cx),
        binding("escape", CloseOverlay, "Shell", cx),
    ];
    cx.bind_keys(bindings);
}

pub struct Shell {
    pub overlays: Overlays,
    pub focus: FocusHandle,
}

impl Shell {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self { overlays: Overlays::default(), focus: cx.focus_handle() }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Shell")
            .track_focus(&self.focus)
            .size_full()
            .on_action(cx.listener(|s, _: &OpenPalette, _, cx| {
                s.overlays.toggle(Overlay::Palette);
                cx.notify();
            }))
            .on_action(cx.listener(|s, _: &NewTask, _, cx| {
                s.overlays.open(Overlay::NewTask);
                cx.notify();
            }))
            .on_action(cx.listener(|s, _: &CloseOverlay, _, cx| {
                s.overlays.close();
                cx.notify();
            }))
            .child("OpenBoard Online")
            .when_some(self.overlays.current().cloned(), |d, o| d.child(div().id("overlay").child(format!("{o:?}"))))
    }
}
