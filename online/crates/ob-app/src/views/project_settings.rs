//! Project Settings, the Mac app's sheet: the name, its key, what the project is for, its icon,
//! and Edit Theme…. Save sends only what changed; Cancel keeps nothing. Labels and modules are on
//! the project's Labels and modules tab.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Window,
    component::input::{InputEvent, InputState, TextareaState},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::ops::{Op, ProjectPatch};
use ob_shared::records::ProjectRecord;
use ob_shared::rules::keys::normalized_key;
use uuid::Uuid;

use super::icon_picker::{IconPicker, Picked};
use super::shell::{Shell, sheet_frame};
use super::style::{self, Look, button};
use crate::state::ui::Ui;
use crate::text::{field, markdown_editor};

/// The field a refusal is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Name,
    Key,
}

pub struct ProjectSettingsSheet {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub project: Uuid,
    pub name: Entity<InputState>,
    pub key: Entity<InputState>,
    pub notes: Entity<TextareaState>,
    pub picker: Entity<IconPicker>,
    /// The icon picked, saved with the rest.
    pub icon: String,
    pub error: Option<String>,
    _picked: Subscription,
}

impl ProjectSettingsSheet {
    pub fn new(
        shell: Entity<Shell>,
        ui: Entity<Ui>,
        project: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let p = ui.read(cx).store.shown().and_then(|s| s.projects.get(&project)).cloned();
        let (name_text, key_text, notes_text, icon) = p.map(|p| (p.name, p.key, p.notes, p.icon)).unwrap_or_default();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Project name").default_value(name_text));
        let key = cx.new(|cx| InputState::new(window, cx).placeholder("Key, like WEB").default_value(key_text));
        let notes = cx
            .new(|cx| TextareaState::new(window, cx).placeholder("What this project is for").default_value(notes_text));
        for input in [&name, &key] {
            cx.subscribe_in(input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.save(false, window, cx),
                _ => {}
            })
            .detach();
        }
        let picker = cx.new(|cx| IconPicker::new(icon.clone(), window, cx));
        let picked = cx.subscribe(&picker, |this, _, ev: &Picked, cx| {
            this.icon = ev.0.clone();
            cx.notify();
        });
        Self { shell, ui, project, name, key, notes, picker, icon, error: None, _picked: picked }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    /// What Save sends: only the fields that changed. Refuses an empty name and a key that isn't
    /// one, or that another project shown here has, naming the field at fault.
    pub fn patch(&self, cx: &App) -> Result<ProjectPatch, (Option<Fault>, String)> {
        let ui = self.ui.read(cx);
        let snap = ui.store.shown().ok_or((None, "Still loading.".to_string()))?;
        let p: &ProjectRecord = snap.projects.get(&self.project).ok_or((None, "This project is gone.".to_string()))?;
        let name = self.name.read(cx).value().trim().to_string();
        if name.is_empty() {
            return Err((Some(Fault::Name), "A project needs a name.".into()));
        }
        let key = normalized_key(&self.key.read(cx).value()).map_err(|e| (Some(Fault::Key), e.message))?;
        if key != p.key && snap.projects.values().any(|o| o.id != p.id && o.key == key) {
            return Err((Some(Fault::Key), format!("Another project already uses the key {key}.")));
        }
        let notes = self.notes.read(cx).value().to_string();
        Ok(ProjectPatch {
            name: (name != p.name).then_some(name),
            key: (key != p.key).then_some(key),
            notes: (notes != p.notes).then_some(notes),
            icon: (self.icon != p.icon).then(|| self.icon.clone()),
            ..ProjectPatch::default()
        })
    }

    /// Saves what changed and closes; with `then_theme`, opens the theme editor after.
    pub fn save(&mut self, then_theme: bool, window: &mut Window, cx: &mut Context<Self>) {
        let patch = match self.patch(cx) {
            Ok(patch) => patch,
            Err((fault, why)) => {
                self.error = Some(why);
                // Back to the field at fault, to fix it (a click on Save took the keys away).
                match fault {
                    Some(Fault::Name) => self.name.update(cx, |s, cx| s.focus(window, cx)),
                    Some(Fault::Key) => self.key.update(cx, |s, cx| s.focus(window, cx)),
                    None => {}
                }
                cx.notify();
                return;
            }
        };
        let id = self.project;
        self.shell.update(cx, |sh, cx| {
            let saved = patch == ProjectPatch::default() || sh.change(Op::UpdateProject { id, patch }, cx);
            if !saved {
                return;
            }
            if then_theme {
                sh.edit_theme_of(id, cx);
            } else {
                sh.close_overlay(window, cx);
            }
        });
    }
}

impl Render for ProjectSettingsSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (project, theme) = {
            let ui = self.ui.read(cx);
            let p = ui.store.shown().and_then(|s| s.projects.get(&self.project)).cloned();
            let theme = p.as_ref().map(|p| ui.theme_of(p)).unwrap_or_default();
            (p, theme)
        };
        let Some(mut shown) = project else { return div().into_any_element() };
        // The tile shows the icon picked, before it is saved.
        shown.icon = self.icon.clone();
        let typed = self.key.read(cx).value().trim().to_ascii_uppercase();
        let key = if typed.is_empty() { shown.key.clone() } else { typed };
        let section = |title: &'static str| div().pt_2().child(style::heading(title));
        sheet_frame(520.)
            .id("project-settings-sheet")
            .test_support()
            .child(
                div().flex().items_center().gap_3().child(super::look::glyph(&shown, &theme, 40.)).child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_size(px(16.)).child(field(&self.name)))
                        .child(style::note(format!("Work items show as {key}-12"))),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().id("project-key").test_support().w(px(120.)).child(field(&self.key)))
                    .child(style::note("1 to 5 letters or digits, starting with a letter.")),
            )
            .child(markdown_editor(&self.notes).h(px(64.)))
            .child(section("Icon"))
            .child(div().flex().justify_center().child(self.picker.clone()))
            .child(
                div().flex().items_center().gap_3().child(div().flex_1().child(style::heading("Theme"))).child(
                    button("project-edit-theme", "Edit Theme…", Look::Plain, true)
                        .on_click(cx.listener(|this, _, window, cx| this.save(true, window, cx))),
                ),
            )
            .child(style::note("Opens beside the sidebar: colors, light or dark, intensity, and grain, shown live."))
            .when_some(self.error.clone(), |d, e| {
                d.child(
                    div().id("project-settings-error").test_support().child(style::note(e).text_color(style::red())),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("project-settings-cancel", "Cancel", Look::Plain, true).on_click(
                        cx.listener(|this, _, window, cx| this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx))),
                    ))
                    .child(
                        button("project-settings-save", "Save", Look::Primary, true)
                            .on_click(cx.listener(|this, _, window, cx| this.save(false, window, cx))),
                    ),
            )
            .into_any_element()
    }
}
