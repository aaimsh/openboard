//! The command bar (⌘K / Ctrl+K): commands, then projects, work items and modules the person
//! can see, with the Mac app's search scoring, then channels and people (choosing someone opens a
//! direct message), then pages whose title or text has the words, then messages, which the server
//! finds. Arabic search ignores tashkeel and alef forms. ↑↓ choose, Return opens, Esc closes.
use chrono::Utc;
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
    component::input::{InputEvent, InputState, MoveDown, MoveUp},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::{chat, query};
use ob_shared::access::Level;
use ob_shared::fold::fold;
use ob_shared::model::{ChannelKind, WorkspaceRole};
use ob_shared::records::{MessageRecord, Snapshot};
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
    Channel(Uuid),
    /// Someone to message.
    Person(Uuid),
    Page(Uuid),
    /// A message the server found.
    Message(Uuid),
}

/// How many pages the command bar lists at most, as the prototype's.
pub const PAGES_SHOWN: usize = 5;

impl Item {
    fn group(self) -> &'static str {
        match self {
            Item::Command(_) => "Commands",
            Item::Project(_) => "Projects",
            Item::Task(_) => "Work items",
            Item::Module(_) => "Modules",
            Item::Channel(_) => "Channels",
            Item::Person(_) => "People",
            Item::Page(_) => "Pages",
            Item::Message(_) => "Messages",
        }
    }
}

/// Whether a command makes sense where the window is.
fn available(c: &Command, snap: &Snapshot, view: View) -> bool {
    // A project's tabs, or one of its pages.
    let project = view.project().or_else(|| super::docs::new_page_place(snap, view));
    let name = c.name;
    if name.starts_with("New Work Item") {
        return project.is_some_and(|p| query::level(snap, p) >= Level::Edit);
    }
    if name.starts_with("New Project") {
        return query::my_role(snap) != Some(WorkspaceRole::Guest);
    }
    if matches!(
        name,
        "Board" | "Overview" | "Docs" | "Archive" | "Labels and Modules" | "Members & Access" | "Kanban or List"
    ) {
        return project.is_some();
    }
    if name == "Manage Projects…" {
        return query::my_role(snap) != Some(WorkspaceRole::Guest);
    }
    if c.menu == MenuName::Project {
        // The project in view, for those who manage it.
        return project.is_some_and(|p| query::level(snap, p) >= Level::Manage);
    }
    if name == "Import…" {
        return query::my_role(snap).is_some_and(WorkspaceRole::is_staff);
    }
    if name == "New Page" {
        let place = super::docs::new_page_place(snap, view);
        return ob_client::docs::can_create(snap, place, None);
    }
    if c.menu == MenuName::Page {
        let View::Doc(doc) = view else { return false };
        let Some(d) = snap.docs.get(&doc) else { return false };
        let editable = ob_client::docs::level(snap, d) >= Level::Edit;
        return match name {
            "Page History…" => true,
            "Archive or Restore Page" => {
                editable || (d.archived_at.is_some() && ob_client::docs::level_unarchived(snap, d) >= Level::Edit)
            }
            _ => editable,
        };
    }
    if matches!(name, "Invite People…" | "Members" | "Invites" | "Audit Log") {
        return query::my_role(snap).is_some_and(WorkspaceRole::is_staff);
    }
    let channel = match view {
        View::Channel(id) => snap.channels.get(&id),
        _ => None,
    };
    match name {
        "New Channel…" => return chat::can_create_channel(snap),
        "Channel Members…" => return channel.is_some_and(|c| c.kind == ChannelKind::Private),
        "Edit Channel…" => return channel.is_some_and(|c| chat::can_edit_channel(snap, c.id)),
        _ => {}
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
    let (named, dms) = chat::sidebar(snap);
    out.extend(
        named
            .into_iter()
            .chain(dms)
            .filter(|c| fold(&chat::title(snap, c)).contains(&folded))
            .map(|c| Item::Channel(c.id)),
    );
    out.extend(
        chat::dm_candidates(snap)
            .into_iter()
            .filter(|p| fold(&format!("{} {}", p.name, p.email)).contains(&folded))
            .map(|p| Item::Person(p.id)),
    );
    out.extend(pages(snap, &folded).into_iter().take(PAGES_SHOWN).map(Item::Page));
    out
}

/// The pages whose title or text has `folded` (already folded), live ones before archived ones,
/// title matches first, then the newest.
fn pages(snap: &Snapshot, folded: &str) -> Vec<Uuid> {
    let mut found: Vec<(bool, bool, &ob_shared::records::DocRecord)> = snap
        .docs
        .values()
        .filter(|d| ob_client::docs::level(snap, d) > Level::None)
        .filter_map(|d| {
            let in_title = fold(&d.title).contains(folded);
            (in_title || fold(&d.content).contains(folded)).then_some((d.archived_at.is_some(), !in_title, d))
        })
        .collect();
    found.sort_by(|a, b| {
        (a.0, a.1).cmp(&(b.0, b.1)).then(b.2.updated_at.cmp(&a.2.updated_at)).then(a.2.id.cmp(&b.2.id))
    });
    found.into_iter().map(|(_, _, d)| d.id).collect()
}

/// The messages the server found for `q`, in channels the window still has, not deleted.
pub fn messages<'a>(snap: &Snapshot, found: &'a [MessageRecord]) -> Vec<&'a MessageRecord> {
    found.iter().filter(|m| m.deleted_at.is_none() && snap.channels.contains_key(&m.channel_id)).collect()
}

/// A message found, on one line: where it is, who wrote it and the start of its text, mentions by
/// name.
pub fn message_line(snap: &Snapshot, m: &MessageRecord) -> String {
    let place = snap.channels.get(&m.channel_id).map_or_else(String::new, |c| match c.kind {
        ChannelKind::Dm => chat::title(snap, c),
        _ => format!("#{}", c.name),
    });
    let who = snap.people.get(&m.author_id).map_or("Someone", |p| p.name.as_str());
    let text = ob_shared::chat::plain_text(&m.body).split_whitespace().collect::<Vec<_>>().join(" ");
    let short: String = text.chars().take(120).collect();
    format!("{place} · {who}: {short}")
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
            InputState::new(window, cx)
                .placeholder("Search work items, projects, channels, people, pages, messages… or type a command")
        });
        cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => {
                this.selected = 0;
                let q = input.read(cx).value().to_string();
                this.ui.update(cx, |ui, _| ui.search_messages(&q));
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.run(this.selected, window, cx),
            _ => {}
        })
        .detach();
        let ui = ui.clone();
        // A search from the last time the bar was open is not this one's.
        ui.update(cx, |ui, _| ui.message_search = None);
        cx.observe(&ui, |_, _, cx| cx.notify()).detach();
        Self { shell, ui, input, selected: 0 }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.input.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn items(&self, cx: &gpui_kit::App) -> Vec<Item> {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown() else { return vec![] };
        let q = self.input.read(cx).value();
        let mut out = items(snap, ui.view(), &q);
        if let Some((asked, found)) = &ui.message_search
            && *asked == q.trim()
        {
            out.extend(messages(snap, found).into_iter().map(|m| Item::Message(m.id)));
        }
        out
    }

    fn found(&self, id: Uuid, cx: &gpui_kit::App) -> Option<MessageRecord> {
        self.ui.read(cx).message_search.as_ref()?.1.iter().find(|m| m.id == id).cloned()
    }

    pub fn run(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items(cx).get(index).copied() else { return };
        let found = match item {
            Item::Message(id) => self.found(id, cx),
            _ => None,
        };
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
            Item::Channel(id) => sh.go(View::Channel(id), cx),
            Item::Page(id) => sh.go(View::Doc(id), cx),
            Item::Person(id) => {
                sh.dropdown = None;
                sh.ui.update(cx, |ui, cx| {
                    ui.open_dm(id, Utc::now());
                    cx.notify();
                });
            }
            Item::Message(_) => {
                if let Some(m) = &found {
                    sh.go(View::Channel(m.channel_id), cx);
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
                        el.child(super::look::glyph(p, &p.theme, 16.))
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
                    Item::Channel(id) => {
                        let c = &snap.channels[&id];
                        let mark: gpui_kit::AnyElement = match c.kind {
                            ChannelKind::Dm => match chat::dm_other(snap, id) {
                                Some(p) => style::avatar(p, 16.).into_any_element(),
                                None => div().into_any_element(),
                            },
                            kind => super::chat::channel_mark(kind, style::mute()).into_any_element(),
                        };
                        el.child(mark).child(div().flex_1().min_w(px(0.)).child(label(chat::title(snap, c))))
                    }
                    Item::Person(id) => {
                        let p = &snap.people[&id];
                        el.child(style::avatar(p, 16.)).child(div().flex_1().min_w(px(0.)).child(label(p.name.clone())))
                    }
                    Item::Page(id) => {
                        let d = &snap.docs[&id];
                        el.child(super::docs::page_mark(style::mute()))
                            .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(d.title.clone())))
                            .when(d.archived_at.is_some(), |e| e.child(style::note("archived")))
                    }
                    Item::Message(id) => {
                        let line = self.found(id, cx).map(|m| message_line(snap, &m)).unwrap_or_default();
                        el.child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(line)))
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
