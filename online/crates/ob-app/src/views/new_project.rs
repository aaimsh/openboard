//! The new project sheet: name, key (suggested from the name), open or private. The server
//! makes its lanes (Backlog, To Do, In Progress, Done) in the same step.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::ops::{NewProject, Op};
use ob_shared::model::{PROJECT_COLORS, Visibility};
use ob_shared::rules::keys::suggested_key;
use uuid::Uuid;

use super::shell::{Shell, sheet_frame};
use super::style::{self, Look, button};
use crate::state::nav::{Tab, View};
use crate::state::ui::Ui;
use crate::text::field;

pub struct NewProjectSheet {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub name: Entity<InputState>,
    pub key: Entity<InputState>,
    pub visibility: Visibility,
    error: Option<String>,
}

impl NewProjectSheet {
    pub fn new(shell: Entity<Shell>, ui: Entity<Ui>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Project name"));
        let key = cx.new(|cx| InputState::new(window, cx).placeholder("Key, like WEB"));
        cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.create(window, cx),
            _ => {}
        })
        .detach();
        cx.subscribe_in(&key, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.create(window, cx);
            }
        })
        .detach();
        Self { shell, ui, name, key, visibility: Visibility::Open, error: None }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.error = Some("A project needs a name.".into());
            cx.notify();
            return;
        }
        let key = self.key.read(cx).value().trim().to_string();
        let count = self.ui.read(cx).store.shown().map_or(0, |s| s.projects.len());
        let id = Uuid::new_v4();
        let op = Op::CreateProject(NewProject {
            id,
            name,
            key,
            visibility: self.visibility,
            color: PROJECT_COLORS[count % PROJECT_COLORS.len()].to_string(),
        });
        self.shell.update(cx, |sh, cx| {
            if sh.change(op, cx) {
                sh.go(View::Project { id, tab: Tab::Board }, cx);
                sh.close_overlay(window, cx);
            }
        });
    }
}

impl Render for NewProjectSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let suggested = suggested_key(&self.name.read(cx).value());
        let choice = |id: &'static str, text: &'static str, v: Visibility, on: bool, cx: &mut Context<Self>| {
            button(id, text, if on { Look::Primary } else { Look::Plain }, true).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.visibility = v;
                    cx.notify();
                },
            ))
        };
        let open = self.visibility == Visibility::Open;
        sheet_frame(520.)
            .id("new-project-sheet")
            .test_support()
            .child(style::heading("New project"))
            .child(field(&self.name))
            .child(div().flex().items_center().gap_2().child(div().w(px(160.)).child(field(&self.key))).child(
                style::note(if suggested.is_empty() {
                    "Leave empty to use a key made from the name.".to_string()
                } else {
                    format!("Leave empty to use {suggested}.")
                }),
            ))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(choice("np-open", "Open: every member", Visibility::Open, open, cx))
                    .child(choice("np-private", "Private: only people you add", Visibility::Private, !open, cx)),
            )
            .child(style::note("New projects start with the lanes Backlog, To Do, In Progress and Done."))
            .when_some(self.error.clone(), |d, e| d.child(style::note(e).text_color(style::red())))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("np-cancel", "Cancel", Look::Plain, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx));
                        },
                    )))
                    .child(
                        button("np-create", "Create", Look::Primary, true)
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    ),
            )
    }
}
