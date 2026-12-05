//! The command bar (⌘K / Ctrl+K): commands, then projects, work items and modules the person
//! can see, with the Mac app's search scoring. Arabic search ignores tashkeel and alef forms.
//! ↑↓ choose, Return opens, Esc closes.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
    component::input::{InputEvent, InputState, MoveDown, MoveUp},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::query;
use ob_shared::access::Level;
use ob_shared::fold::fold;
use ob_shared::model::WorkspaceRole;
use ob_shared::records::Snapshot;
use uuid::Uuid;

use super::actions::MenuName;
use super::actions::{COMMANDS, Command};
use super::shell::Shell;
use super::style::{self, row};
use crate::state::nav::{Tab, View};
use crate::state::overlay::Overlay;
use crate::state::ui::Ui;
use crate::text::{field, label};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Command(usize),
    Project(Uuid),
    Task(Uuid),
    Module(Uuid),
}

impl Item {
    fn group(self) -> &'static str {
        match self {
            Item::Command(_) => "Commands",
            Item::Project(_) => "Projects",
            Item::Task(_) => "Work items",
            Item::Module(_) => "Modules",
        }
    }
}

/// Whether a command makes sense where the window is.
fn available(c: &Command, snap: &Snapshot, view: View) -> bool {
    let project = view.project();
    let name = c.name;
    if name.starts_with("New Work Item") {
        return project.is_some_and(|p| query::level(snap, p) >= Level::Edit);
    }
    if name.starts_with("New Project") {
        return query::my_role(snap) != Some(WorkspaceRole::Guest);
    }
    if matches!(name, "Board" | "Archive" | "Labels and Modules" | "Members & Access") {
        return project.is_some();
    }
    if matches!(name, "Invite People…" | "Members" | "Invites" | "Audit Log") {
        return query::my_role(snap).is_some_and(WorkspaceRole::is_staff);
    }
    // Pin and archive act on the open work item; the command bar replaces it.
    !name.contains("Work Item") || name.starts_with("New")
}

/// The command bar's items for `query`, in order.
pub fn items(snap: &Snapshot, view: View, q: &str) -> Vec<Item> {
    let folded = fold(q.trim());
    let mut out: Vec<Item> = COMMANDS
        .iter()
        .enumerate()
        .filter(|(_, c)| c.in_palette && available(c, snap, view))
        .filter(|(_, c)| folded.is_empty() || fold(c.name).contains(&folded))
        .map(|(i, _)| Item::Command(i))
        .collect();
    // Signing out is never what a stray Return picks: app commands go last.
    out.sort_by_key(|i| matches!(i, Item::Command(n) if COMMANDS[*n].menu == MenuName::App));
    if folded.is_empty() {
        return out;
    }
    let r = query::search(snap, q, 7);
    out.extend(r.projects.iter().map(|p| Item::Project(p.id)));
    out.extend(r.tasks.iter().map(|t| Item::Task(t.id)));
    out.extend(r.modules.iter().map(|m| Item::Module(m.id)));
    out
}

pub struct Palette {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub input: Entity<InputState>,
    pub selected: usize,
}

impl Palette {
    pub fn new(shell: Entity<Shell>, ui: Entity<Ui>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Search work items, projects, modules… or type a command")
        });
        cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => {
                this.selected = 0;
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.run(this.selected, window, cx),
            _ => {}
        })
        .detach();
        let ui = ui.clone();
        cx.observe(&ui, |_, _, cx| cx.notify()).detach();
        Self { shell, ui, input, selected: 0 }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.input.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn items(&self, cx: &gpui_kit::App) -> Vec<Item> {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown() else { return vec![] };
        items(snap, ui.view(), &self.input.read(cx).value())
    }

    pub fn run(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items(cx).get(index).copied() else { return };
        self.shell.update(cx, |sh, cx| match item {
            Item::Command(i) => {
                sh.close_overlay(window, cx);
                window.dispatch_action((COMMANDS[i].action)(), cx);
            }
            Item::Project(id) => sh.go(View::Project { id, tab: Tab::Board }, cx),
            Item::Task(id) => sh.open(Overlay::Task(id), cx),
            Item::Module(id) => {
                let project = sh.ui.read(cx).store.shown().and_then(|s| s.modules.get(&id)).map(|m| m.project_id);
                if let Some(project) = project {
                    sh.go(View::Project { id: project, tab: Tab::LabelsAndModules }, cx);
                }
            }
        });
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let items = self.items(cx);
        let selected = self.selected.min(items.len().saturating_sub(1));
        let snap = self.ui.read(cx).store.shown().cloned();
        let mut rows = Vec::new();
        let mut group = "";
        if let Some(snap) = &snap {
            for (n, item) in items.iter().enumerate() {
                if item.group() != group {
                    group = item.group();
                    rows.push(style::note(group).px_2().pt_2().into_any_element());
                }
                let el = row(ElementId::Name(format!("pal-{n}").into()), n == selected);
                let el = match *item {
                    Item::Command(i) => {
                        el.child(div().flex_1().child(COMMANDS[i].name)).child(style::note(shortcut(COMMANDS[i].keys)))
                    }
                    Item::Project(id) => {
                        let p = &snap.projects[&id];
                        el.child(style::project_glyph(&p.key, &p.color, 16.))
                            .child(div().flex_1().min_w(px(0.)).child(label(p.name.clone())))
                    }
                    Item::Task(id) => {
                        let t = &snap.tasks[&id];
                        el.child(style::kind_mark(t.kind))
                            .child(div().text_size(px(12.)).text_color(style::faint()).child(query::task_ref(snap, t)))
                            .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(t.title.clone())))
                    }
                    Item::Module(id) => {
                        let m = &snap.modules[&id];
                        el.child(style::note("Module")).child(div().flex_1().min_w(px(0.)).child(label(m.name.clone())))
                    }
                };
                rows.push(
                    el.on_click(cx.listener(move |this, _, window, cx| this.run(n, window, cx))).into_any_element(),
                );
            }
        }
        let count = items.len();
        div()
            .id("palette")
            .test_support()
            .w(px(640.))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .bg(style::bg())
            .border_1()
            .border_color(style::line())
            .shadow_lg()
            .capture_action(cx.listener(move |this, _: &MoveUp, _, cx| {
                this.selected = this.selected.min(count.saturating_sub(1)).saturating_sub(1);
                cx.stop_propagation();
                cx.notify();
            }))
            .capture_action(cx.listener(move |this, _: &MoveDown, _, cx| {
                if this.selected + 1 < count {
                    this.selected += 1;
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(div().p_3().border_b_1().border_color(style::line()).child(field(&self.input)))
            .child(
                div()
                    .id("palette-results")
                    .test_support()
                    .max_h(px(420.))
                    .overflow_y_scroll()
                    .p_2()
                    .when(rows.is_empty(), |d| d.child(style::note("Nothing you can see matches.").p_3()))
                    .children(rows),
            )
            .child(
                style::note("↑↓ to choose · Return to open · Esc to close · Arabic search ignores tashkeel and alef forms, and ١٢ finds 12")
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(style::line()),
            )
    }
}

/// A shortcut as people read it on this platform.
pub fn shortcut(keys: &str) -> String {
    format_keys(keys, cfg!(target_os = "macos"))
}

/// A GPUI key string (`secondary-shift-n`) as people read it: on macOS the symbols in Apple's
/// order (⌃⌥⇧⌘, then the key), elsewhere `Ctrl+Alt+Shift+Key`.
pub fn format_keys(keys: &str, mac: bool) -> String {
    let parts: Vec<&str> = keys.split('-').collect();
    let has = |m: &str| parts.contains(&m);
    let control = has("ctrl") || (!mac && has("secondary"));
    let command = has("cmd") || (mac && has("secondary"));
    let key = parts
        .iter()
        .rev()
        .find(|p| !matches!(**p, "secondary" | "shift" | "alt" | "ctrl" | "cmd"))
        .map(|k| match *k {
            "escape" => "Esc".to_string(),
            k => k.to_uppercase(),
        })
        .unwrap_or_default();
    let mut out = String::new();
    if mac {
        for (on, sym) in [(control, "⌃"), (has("alt"), "⌥"), (has("shift"), "⇧"), (command, "⌘")] {
            if on {
                out.push_str(sym);
            }
        }
    } else {
        for (on, name) in [(control, "Ctrl+"), (has("alt"), "Alt+"), (has("shift"), "Shift+")] {
            if on {
                out.push_str(name);
            }
        }
    }
    out + &key
}

#[cfg(test)]
mod tests {
    use super::format_keys;

    #[test]
    fn shortcuts_show_modifiers_in_each_systems_order() {
        // macOS: Control, Option, Shift, Command, then the key.
        assert_eq!(format_keys("secondary-shift-n", true), "⇧⌘N");
        assert_eq!(format_keys("alt-secondary-1", true), "⌥⌘1");
        assert_eq!(format_keys("secondary-k", true), "⌘K");
        assert_eq!(format_keys("escape", true), "Esc");
        // Windows and Linux: Ctrl, Alt, Shift, then the key.
        assert_eq!(format_keys("secondary-shift-n", false), "Ctrl+Shift+N");
        assert_eq!(format_keys("alt-secondary-1", false), "Ctrl+Alt+1");
        assert_eq!(format_keys("secondary-k", false), "Ctrl+K");
    }
}
