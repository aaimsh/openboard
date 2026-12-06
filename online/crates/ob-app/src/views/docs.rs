//! Pages, as the prototype shows them: the sidebar's workspace pages, a project's Docs tab, and a
//! page: where it is, its title, the version saved, History, Edit and View; who is editing it; the
//! editor beside the formatted text; and where the page is mentioned. Typing takes the page for
//! 30 s (others watch the text live and can't edit meanwhile), and the text is saved 700 ms after
//! the last key. In the editor `@` suggests people, work items and pages; mentions show by name
//! while editing. Also the page dialogs: History, a save that conflicted, text that couldn't be
//! saved, and Move.
use chrono::{DateTime, Utc};
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, AppContext, ClipboardItem, Context, ElementId, Entity, Focusable, FontWeight, Hsla, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Window, anchored,
    component::input::{Enter, Escape, IndentInline, InputEvent, InputState, MoveDown, MoveUp, TextareaState},
    deferred, div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::chat;
use ob_client::docs::{self as pages, SaveState, Settle};
use ob_client::ops::Op;
use ob_client::query;
use ob_client::store::Conn;
use ob_shared::access::Level;
use ob_shared::chat::{Named, readable, storable};
use ob_shared::model::{ChannelKind, WorkspaceRole};
use ob_shared::records::{DocRecord, MessageRecord, PersonRecord, RevisionNote, Snapshot};
use uuid::Uuid;

use super::chat::{Picker, Reader, channel_mark, open_target, picker_view};
use super::shell::{Shell, sheet_frame};
use super::sidebar::presence;
use super::style::{self, Look, button, row};
use crate::state::nav::View;
use crate::state::overlay::Overlay;
use crate::state::ui::Ui;
use crate::text::field::{FIELD_ROOM, text_width};
use crate::text::markdown_view::{link_at, markdown_view_in};
use crate::text::{field, label, markdown_editor, wrapped};

/// A page's mark: a sheet with two lines on it.
pub fn page_mark(color: Hsla) -> impl IntoElement {
    div().flex_none().w(px(16.)).flex().justify_center().child(
        div()
            .w(px(10.))
            .h(px(13.))
            .rounded(px(2.))
            .border_1()
            .border_color(color)
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(2.))
            .px(px(2.))
            .child(div().h(px(1.)).bg(color))
            .child(div().h(px(1.)).bg(color)),
    )
}

/// Where New Page makes a page: the project the window is in (its tabs, or one of its pages),
/// else the workspace.
pub fn new_page_place(snap: &Snapshot, view: View) -> Option<Uuid> {
    match view {
        View::Project { id, .. } => Some(id),
        View::Doc(doc) => snap.docs.get(&doc).and_then(|d| d.project_id),
        _ => None,
    }
}

/// Why this person can't make a page there, in words.
pub fn cannot_create(snap: &Snapshot, project: Option<Uuid>) -> &'static str {
    match project {
        None => "Guests can't make workspace pages. Your project pages are in each project.",
        Some(p) if snap.projects.get(&p).is_some_and(|p| p.archived_at.is_some()) => {
            "This project is archived, so its pages are read-only."
        }
        Some(_) => "You can view this project, not edit it.",
    }
}

/// A page in a list: its mark and title, indented by its depth; archived ones dimmed.
fn page_row(
    id: impl Into<ElementId>,
    d: &DocRecord,
    indent: f32,
    on: bool,
    cx: &Context<Shell>,
) -> super::style::Clickable {
    let doc = d.id;
    let archived = d.archived_at.is_some();
    row(id, on)
        .pl(px(indent))
        .when(archived, |r| r.opacity(0.6))
        .child(page_mark(style::mute()))
        .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(d.title.clone())))
        .when(archived, |r| r.child(style::note("archived")))
        .on_click(cx.listener(move |this, _, _, cx| this.go(View::Doc(doc), cx)))
}

/// The sidebar's Docs: the workspace's pages as a tree, archived ones after, dimmed. Guests have
/// none.
pub fn sidebar_rows(snap: &Snapshot, current: View, cx: &Context<Shell>) -> Vec<AnyElement> {
    let mut rows: Vec<AnyElement> = Vec::new();
    for (depth, d) in pages::tree(snap, None) {
        let id = ElementId::Name(format!("nav-page-{}", d.id).into());
        rows.push(page_row(id, d, 8. + depth as f32 * 14., current == View::Doc(d.id), cx).into_any_element());
    }
    for d in pages::archived(snap, None) {
        let id = ElementId::Name(format!("nav-page-{}", d.id).into());
        rows.push(page_row(id, d, 8., current == View::Doc(d.id), cx).into_any_element());
    }
    if rows.is_empty() {
        let text = if query::my_role(snap) == Some(WorkspaceRole::Guest) {
            "Workspace pages are for members. Your project pages are in each project."
        } else {
            "No pages yet."
        };
        rows.push(div().id("nav-pages-empty").test_support().px(px(8.)).child(style::note(text)).into_any_element());
    }
    rows
}

/// A project's Docs tab: its pages as a tree (who is editing one, and its version), archived ones
/// after, and New page.
pub fn project_tab(snap: &Snapshot, project: Uuid, writable: bool, cx: &mut Context<Shell>) -> AnyElement {
    let now = Utc::now();
    let can_create = writable && pages::can_create(snap, Some(project), None);
    let mut rows: Vec<AnyElement> = Vec::new();
    let entries: Vec<(usize, &DocRecord)> = pages::tree(snap, Some(project))
        .into_iter()
        .chain(pages::archived(snap, Some(project)).into_iter().map(|d| (0, d)))
        .collect();
    for (depth, d) in entries {
        let editing = pages::editor(snap, d.id, now).and_then(|u| snap.people.get(&u)).map(|p| p.name.clone());
        let id = ElementId::Name(format!("page-{}", d.id).into());
        rows.push(
            page_row(id, d, 4. + depth as f32 * 20., false, cx)
                .when_some(editing, |r, name| {
                    r.child(
                        div()
                            .flex_none()
                            .max_w(px(220.))
                            .overflow_hidden()
                            .text_size(px(11.))
                            .text_color(style::faint())
                            .child(label(format!("{name} is editing"))),
                    )
                })
                .child(div().flex_none().text_size(px(11.)).text_color(style::faint()).child(format!("v{}", d.version)))
                .into_any_element(),
        );
    }
    div()
        .id("project-docs")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .mb(px(10.))
                .child(
                    div()
                        .flex_1()
                        .child(style::note("Project pages follow the project's access: viewers read, editors edit.")),
                )
                .child(button("new-page", "+ New page", Look::Plain, can_create).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.new_page(Some(project), cx);
                    },
                ))),
        )
        .when(rows.is_empty(), |d| {
            d.child(div().p(px(30.)).flex().justify_center().child(style::note("No pages yet.")))
        })
        .children(rows)
        .into_any_element()
}

/// Whom `@` suggests in a page: the people who can read it (not deactivated), oneself too.
fn page_people<'a>(snap: &'a Snapshot, d: &DocRecord) -> Vec<&'a PersonRecord> {
    match d.project_id {
        Some(p) => chat::note_people(snap, p),
        None => query::members(snap).into_iter().filter(|p| !p.deactivated && p.role != WorkspaceRole::Guest).collect(),
    }
}

/// "Created", "Edited", "Restored".
fn note_word(note: RevisionNote) -> &'static str {
    match note {
        RevisionNote::Created => "Created",
        RevisionNote::Edited => "Edited",
        RevisionNote::Restored => "Restored",
    }
}

/// How many whole seconds are left until `until`, at least 1.
fn seconds_left(until: DateTime<Utc>, now: DateTime<Utc>) -> i64 {
    let ms = (until - now).num_milliseconds().max(0);
    ((ms + 999) / 1000).max(1)
}

// --- The page ---

pub struct PagePane {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub doc: Uuid,
    pub title: Entity<InputState>,
    pub editor: Entity<TextareaState>,
    /// The people and pages the editor shows by name, and the mentions they stand for.
    named: Vec<Named>,
    /// The editing the editor shows (its start and how often its text was replaced); none while
    /// the page isn't being edited here.
    shown: Option<(u64, u64)>,
    /// What the title field last showed, or saved: a field that differs holds a rename not saved
    /// yet.
    title_shown: String,
    /// What `@` offers in the editor.
    pub picker: Option<Picker>,
}

impl PagePane {
    pub fn new(shell: Entity<Shell>, ui: Entity<Ui>, doc: Uuid, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (title_text, fresh) = {
            let ui = ui.read(cx);
            let title = ui.store.shown().and_then(|s| s.docs.get(&doc)).map(|d| d.title.clone()).unwrap_or_default();
            (title, ui.new_page == Some(doc))
        };
        let title = cx.new(|cx| InputState::new(window, cx).default_value(title_text.clone()));
        let editor = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("Write in Markdown. @ mentions people, work items and pages.")
        });
        cx.subscribe_in(&title, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.save_title(window, cx);
            }
            // Return moves on to the text, so a new page can be written straight away.
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.editor.update(cx, |e, cx| e.focus(window, cx));
            }
        })
        .detach();
        cx.subscribe_in(&editor, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::Change) {
                this.editor_changed(window, cx);
            }
        })
        .detach();
        cx.observe_in(&ui, window, |this, _, window, cx| this.follow(window, cx)).detach();
        let mut pane = Self {
            shell,
            ui: ui.clone(),
            doc,
            title,
            editor,
            named: Vec::new(),
            shown: None,
            title_shown: title_text,
            picker: None,
        };
        pane.follow(window, cx);
        if fresh {
            // A page just made: its title is selected, to type over.
            ui.update(cx, |ui, _| ui.new_page = None);
            pane.title.update(cx, |t, cx| {
                t.focus(window, cx);
                t.select_all(window, cx);
            });
        }
        pane
    }

    /// The editor shows the page's text when editing starts and when the text is replaced (a
    /// conflict settled, someone's save followed); the title follows renames from elsewhere unless
    /// the person is typing one.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ui = self.ui.read(cx);
        let Some(title_now) = ui.store.shown().and_then(|s| s.docs.get(&self.doc)).map(|d| d.title.clone()) else {
            return;
        };
        let editing = ui.store.doc_editing(self.doc).map(|e| ((e.run, e.replaced), e.text.clone()));
        match editing {
            Some((key, text)) if self.shown != Some(key) => {
                let (text, named) = readable(&text);
                if self.editor.read(cx).value() != text {
                    self.editor.update(cx, |s, cx| s.set_value(text, window, cx));
                }
                self.named = named;
                self.shown = Some(key);
            }
            Some(_) => {}
            None => {
                self.shown = None;
                self.picker = None;
            }
        }
        let title = self.title.read(cx);
        if !title.focus_handle(cx).is_focused(window)
            && title.value() == self.title_shown
            && title_now != self.title_shown
        {
            self.title.update(cx, |s, cx| s.set_value(title_now.clone(), window, cx));
            self.title_shown = title_now;
        }
        cx.notify();
    }

    /// The person typed: the text, as stored, goes to the page's editing; `@` offers mentions.
    fn editor_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.shown.is_none() {
            return;
        }
        let editor = self.editor.read(cx);
        let focused = editor.focus_handle(cx).is_focused(window);
        let (text, caret) = (editor.value().to_string(), editor.cursor());
        let stored = storable(&text, &self.named);
        let doc = self.doc;
        self.ui.update(cx, |ui, cx| {
            ui.type_doc(doc, stored, Utc::now());
            cx.notify();
        });
        let ui = self.ui.read(cx);
        self.picker = ui.store.shown().filter(|_| focused).and_then(|snap| {
            let d = snap.docs.get(&doc)?;
            Picker::for_text(snap, &page_people(snap, d), d.project_id, &text, caret)
        });
        cx.notify();
    }

    /// Writes the chosen suggestion over the `@` and what was typed after it: a person or page by
    /// name, a work item by its id.
    pub fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.take() else { return };
        let Some(item) = picker.items.get(index).copied() else { return };
        let Some((insert, named)) = self.ui.read(cx).store.shown().and_then(|s| chat::insertion(s, item)) else {
            return;
        };
        if let Some(n) = named {
            // Last, so it wins over another of the same name; before the text changes, so the
            // change is stored with it.
            self.named.retain(|x| *x != n);
            self.named.push(n);
        }
        let caret = self.editor.read(cx).cursor();
        self.editor.update(cx, |e, cx| {
            e.set_selected_range(picker.at..caret, cx);
            e.replace(format!("{insert} "), window, cx);
            e.focus(window, cx);
        });
        self.picker = None;
        cx.notify();
    }

    /// For a page being left without the title field saying so (quitting, signing out): the title
    /// typed and not saved yet, as a change, or why it can't be saved. An empty one goes back to
    /// the page's, so nothing is lost.
    pub fn unsaved_title(&self, cx: &gpui_kit::App) -> Result<Option<Op>, String> {
        let typed = self.title.read(cx).value().to_string();
        let Some(current) = self.ui.read(cx).store.shown().and_then(|s| s.docs.get(&self.doc)).map(|d| d.title.clone())
        else {
            return Ok(None);
        };
        if typed == current || typed.trim().is_empty() {
            return Ok(None);
        }
        match ob_shared::docs::doc_title(&typed) {
            Ok(title) if title == current => Ok(None),
            Ok(title) => Ok(Some(Op::RenameDoc { id: self.doc, title })),
            Err(e) => Err(format!("The page's title wasn't saved. {}", e.message)),
        }
    }

    /// Saves the title as typed: one line, not empty. An empty one goes back to the page's.
    fn save_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.title.read(cx).value().to_string();
        let Some(current) = self.ui.read(cx).store.shown().and_then(|s| s.docs.get(&self.doc)).map(|d| d.title.clone())
        else {
            return;
        };
        if typed == self.title_shown && typed == current {
            return;
        }
        match ob_shared::docs::doc_title(&typed) {
            Ok(title) if typed.trim().is_empty() || title == current => {
                self.title.update(cx, |s, cx| s.set_value(current.clone(), window, cx));
                self.title_shown = current;
            }
            Ok(title) => {
                self.title_shown = title.clone();
                if title != typed {
                    self.title.update(cx, |s, cx| s.set_value(title.clone(), window, cx));
                }
                let id = self.doc;
                self.shell.update(cx, |sh, cx| {
                    sh.change(Op::RenameDoc { id, title }, cx);
                });
            }
            Err(e) => {
                let message = e.message.clone();
                self.ui.update(cx, |ui, cx| {
                    ui.toast(message, Utc::now());
                    cx.notify();
                });
            }
        }
    }

    /// The editor, with what `@` offers under it. While the list is open, the arrows move in it,
    /// Return or Tab picks and Escape closes it.
    fn editor_box(&self, snap: &Snapshot, cx: &mut Context<Self>) -> AnyElement {
        let picker =
            self.picker.as_ref().map(|p| picker_view(snap, p, cx, |this: &mut Self, n, w, cx| this.pick(n, w, cx)));
        div()
            .id("page-editor")
            .test_support()
            .relative()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .bg(style::panel())
            .border_r_1()
            .border_color(style::line())
            .px(px(24.))
            .py(px(20.))
            .when(picker.is_some(), |d| {
                d.capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                    if let Some(p) = &mut this.picker {
                        p.up();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                    if let Some(p) = &mut this.picker {
                        p.down();
                        cx.stop_propagation();
                        cx.notify();
                    }
                }))
                .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                    if let Some(n) = this.picker.as_ref().map(|p| p.selected) {
                        this.pick(n, window, cx);
                        cx.stop_propagation();
                    }
                }))
                .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                    if let Some(n) = this.picker.as_ref().map(|p| p.selected) {
                        this.pick(n, window, cx);
                        cx.stop_propagation();
                    }
                }))
                .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                    this.picker = None;
                    cx.stop_propagation();
                    cx.notify();
                }))
            })
            .child(markdown_editor(&self.editor).h_full().appearance(false))
            .when_some(picker, |d, p| {
                d.child(
                    div().absolute().top(px(60.)).left(px(24.)).child(deferred(anchored().child(p)).with_priority(1)),
                )
            })
            .into_any_element()
    }

    /// Where the page is mentioned, among the places this person can see: messages (read from the
    /// server), pages and work items. Nothing when there are none, as in the prototype.
    fn mentioned_in(
        &self,
        snap: &Snapshot,
        messages: Vec<MessageRecord>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ui = self.ui.read(cx);
        let now = Utc::now();
        let mut rows: Vec<AnyElement> = Vec::new();
        for m in messages {
            let Some(c) = snap.channels.get(&m.channel_id) else { continue };
            let (mark, place) = match c.kind {
                ChannelKind::Dm => {
                    let other = chat::dm_other(snap, c.id);
                    let online = other.is_some_and(|p| ui.store.is_online(p.id) && !p.deactivated);
                    (style::any(presence(online)), chat::title(snap, c))
                }
                // The mark says it is a channel; the name follows it, as in the sidebar.
                kind => (style::any(channel_mark(kind, style::mute())), c.name.clone()),
            };
            let who = snap.people.get(&m.author_id).map_or("Someone".to_string(), |p| p.name.clone());
            let channel = c.id;
            rows.push(
                row(ElementId::Name(format!("mentioned-message-{}", m.id).into()), false)
                    .child(mark)
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(place)))
                    .child(
                        div()
                            .flex_none()
                            .max_w(px(220.))
                            .overflow_hidden()
                            .text_size(px(11.))
                            .text_color(style::faint())
                            .child(label(format!("{who} · {}", style::ago(m.created_at, now)))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shell.update(cx, |sh, cx| sh.go(View::Channel(channel), cx));
                    }))
                    .into_any_element(),
            );
        }
        let (in_pages, in_tasks) = pages::mentioning_doc(snap, self.doc);
        for d in in_pages {
            let id = d.id;
            rows.push(
                row(ElementId::Name(format!("mentioned-page-{id}").into()), false)
                    .child(page_mark(style::mute()))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(d.title.clone())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shell.update(cx, |sh, cx| sh.go(View::Doc(id), cx));
                    }))
                    .into_any_element(),
            );
        }
        for t in in_tasks {
            let id = t.id;
            rows.push(
                row(ElementId::Name(format!("mentioned-task-{id}").into()), false)
                    .child(style::kind_mark(t.kind))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(format!(
                        "{} {}",
                        query::task_ref(snap, t),
                        t.title
                    ))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shell.update(cx, |sh, cx| sh.open(Overlay::Task(id), cx));
                    }))
                    .into_any_element(),
            );
        }
        if rows.is_empty() {
            return None;
        }
        Some(
            div()
                .id("mentioned-in")
                .test_support()
                .flex()
                .flex_col()
                .gap(px(2.))
                .mt(px(18.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(style::heading("Mentioned in"))
                        .child(style::count(rows.len())),
                )
                .children(rows)
                .child(style::note("Only places you can see are listed.").mt_1())
                .into_any_element(),
        )
    }
}

impl Render for PagePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let now = Utc::now();
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown().cloned() else { return div().into_any_element() };
        let Some(d) = snap.docs.get(&self.doc).cloned() else { return div().into_any_element() };
        let writable = ui.store.writable();
        let live = ui.store.conn() == &Conn::Live;
        let level = pages::level(&snap, &d);
        let editable = writable && level >= Level::Edit;
        let lease = snap.leases.get(&d.id).filter(|l| l.until > now).cloned();
        let other = lease.clone().filter(|l| l.user_id != snap.me);
        let mine = lease.as_ref().is_some_and(|l| l.user_id == snap.me);
        let editing = ui.store.doc_editing(d.id).cloned();
        let reading = ui.doc_reading;
        let live_text = ui.store.live_text(d.id, now).map(|l| l.content.clone());
        let messages: Vec<MessageRecord> = ui.doc_mentions(d.id).map(|m| m.to_vec()).unwrap_or_default();
        let restorable = d.archived_at.is_some() && writable && pages::level_unarchived(&snap, &d) >= Level::Edit;
        let in_editor = editable && editing.is_some() && other.is_none() && !reading;

        // The header: where the page is, its title, the version saved, History, Edit and View.
        let crumbs = format!("{} ›", pages::crumbs(&snap, &d).join(" › "));
        let save_state = match editing.as_ref().map(|e| e.state(live)) {
            None | Some(SaveState::Unchanged) => format!("v{}", d.version),
            Some(SaveState::Saving) => "Saving…".to_string(),
            Some(SaveState::Saved(v)) => format!("Saved · v{v}"),
            Some(SaveState::Waiting) => "Not saved yet: saves when back online".to_string(),
        };
        // While editing, the title is a field, drawn as one: its text starts at the edge it reads
        // from, inside the box, so an Arabic title sits on the box's right. It asks for the room
        // its title takes (up to 520), so in a narrow window the buttons go to a second row
        // instead of the title being cut.
        let title: AnyElement = if in_editor {
            let typed = self.title.read(cx).value().to_string();
            let room = text_width(&typed, px(20.), FontWeight::SEMIBOLD, window) + px(FIELD_ROOM);
            div()
                .id("page-title")
                .test_support()
                .flex_1()
                .flex_basis(room.clamp(px(160.), px(520.)))
                .min_w(px(160.))
                .max_w(px(520.))
                .child(field(&self.title).text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).h(px(38.)))
                .into_any_element()
        } else {
            div()
                .id("page-title")
                .test_support()
                .min_w(px(0.))
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label(d.title.clone()))
                .into_any_element()
        };
        let tabs = (editable && other.is_none()).then(|| {
            let editing_on = !reading;
            div()
                .flex()
                .gap_1()
                .child(
                    button("page-edit", "Edit", if editing_on { Look::Plain } else { Look::Ghost }, true)
                        .when(editing_on, |d| d.bg(style::selected()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ui.update(cx, |ui, cx| {
                                ui.read_doc(false, Utc::now());
                                cx.notify();
                            })
                        })),
                )
                .child(
                    button("page-view", "View", if editing_on { Look::Ghost } else { Look::Plain }, true)
                        .when(!editing_on, |d| d.bg(style::selected()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ui.update(cx, |ui, cx| {
                                ui.read_doc(true, Utc::now());
                                cx.notify();
                            })
                        })),
                )
        });
        let doc = d.id;
        let header = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(style::line())
            .child(page_mark(style::mute()))
            .child(div().flex_none().max_w(px(360.)).overflow_hidden().text_color(style::mute()).child(label(crumbs)))
            .child(title)
            .when(d.archived_at.is_some(), |h| h.child(style::chip().child("Archived: read-only")))
            .child(div().flex_1())
            .child(div().id("save-state").test_support().text_size(px(12.)).text_color(style::mute()).child(save_state))
            .child(button("page-history", "History", Look::Plain, true).on_click(cx.listener(move |this, _, _, cx| {
                this.ui.update(cx, |ui, cx| {
                    ui.open_history(doc);
                    cx.notify();
                })
            })))
            .when_some(tabs, |h, t| h.child(t))
            .when(editable, |h| {
                h.child(button("page-move", "Move…", Look::Plain, true).on_click(cx.listener(move |this, _, _, cx| {
                    this.shell.update(cx, |sh, cx| sh.open(Overlay::MoveDoc(doc), cx))
                })))
            })
            // Archive waits while someone else is editing: the page would turn read-only under
            // their typing.
            .when(editable && other.is_none(), |h| {
                h.child(button("page-archive", "Archive", Look::Plain, true).on_click(
                    cx.listener(move |this, _, _, cx| this.shell.update(cx, |sh, cx| sh.archive_page_now(doc, cx))),
                ))
            })
            .when(restorable, |h| {
                h.child(button("page-restore", "Restore", Look::Primary, true).on_click(
                    cx.listener(move |this, _, _, cx| this.shell.update(cx, |sh, cx| sh.restore_page(doc, cx))),
                ))
            });

        // Who is editing it, or why it is read-only.
        let banner: Option<AnyElement> = if let Some(l) = &other {
            let who = snap.people.get(&l.user_id);
            let name = who.map_or("Someone".to_string(), |p| p.name.clone());
            Some(
                div()
                    .id("page-lease")
                    .test_support()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(20.))
                    .py(px(6.))
                    .text_size(px(13.))
                    .bg(style::selected())
                    .text_color(style::accent())
                    .when_some(who, |b, p| b.child(style::avatar(p, 18.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .gap(px(4.))
                            .child(div().flex_none().max_w(px(260.)).font_weight(FontWeight::BOLD).child(label(name)))
                            .child(div().flex_1().min_w(px(0.)).child(label(format!(
                                "is editing. You see their changes live; you can edit when they stop ({} s).",
                                seconds_left(l.until, now)
                            )))),
                    )
                    .into_any_element(),
            )
        } else if mine && in_editor {
            Some(
                div()
                    .id("page-lease")
                    .test_support()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(20.))
                    .py(px(6.))
                    .text_size(px(13.))
                    .bg(style::lease_mine().0)
                    .text_color(style::lease_mine().1)
                    .child("✎ You are editing. Others see your text live and can't edit until you stop for 30 s. Autosaves.")
                    .into_any_element(),
            )
        } else if writable && level < Level::Edit {
            let project_archived =
                d.project_id.and_then(|p| snap.projects.get(&p)).is_some_and(|p| p.archived_at.is_some());
            let text = if project_archived {
                "This project is archived, so its pages are read-only."
            } else if d.archived_at.is_some() {
                "This page is archived, so it is read-only."
            } else if d.project_id.is_some() {
                "View only: you can view this project."
            } else {
                "View only."
            };
            Some(
                div()
                    .id("page-lease")
                    .test_support()
                    .px(px(20.))
                    .py(px(6.))
                    .text_size(px(13.))
                    .bg(style::selected())
                    .text_color(style::accent())
                    .child(text)
                    .into_any_element(),
            )
        } else {
            None
        };

        // The text: what this person types, what someone else is typing, or the page's.
        let text = match (&editing, &live_text) {
            (_, Some(theirs)) if other.is_some() => theirs.clone(),
            (Some(e), _) if !reading => e.text.clone(),
            _ => d.content.clone(),
        };
        let view = markdown_view_in(&text, &Reader(&snap));
        let probes = view.probes();
        let shell = self.shell.clone();
        let mentioned = self.mentioned_in(&snap, messages, cx);
        let preview = div()
            .id("page-preview")
            .test_support()
            .flex_1()
            .min_w(px(0.))
            .h_full()
            .overflow_y_scroll()
            .px(px(28.))
            .py(px(20.))
            .child(
                div()
                    .max_w(px(780.))
                    .flex()
                    .flex_col()
                    .when(text.trim().is_empty() && !in_editor, |d| d.child(style::note("This page is empty.")))
                    .child(div().id("page-text").test_support().child(view).on_click(move |ev, _, cx| {
                        if let Some(target) = link_at(&probes, ev.position()) {
                            open_target(&shell, &target, cx);
                        }
                    }))
                    .when_some(mentioned, |d, m| d.child(m)),
            );
        let editor = in_editor.then(|| self.editor_box(&snap, cx));
        div()
            .id("page")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .when_some(banner, |d, b| d.child(b))
            .child(div().flex_1().min_h(px(0.)).flex().when_some(editor, |d, e| d.child(e)).child(preview))
            .into_any_element()
    }
}

// --- The page dialogs ---

/// A box of formatted text in a dialog.
fn text_box(snap: Option<&Snapshot>, text: &str) -> gpui_kit::Div {
    let view = match snap {
        Some(snap) => markdown_view_in(text, &Reader(snap)),
        None => crate::text::markdown_view(text),
    };
    div().p_3().rounded(px(8.)).bg(style::panel()).border_1().border_color(style::line()).child(view)
}

/// A page's revisions, newest first: who and when, and Restore on the older ones for people who
/// can edit it while nobody else is.
pub fn history(
    snap: &Snapshot,
    revisions: Option<Vec<ob_shared::records::RevisionRecord>>,
    writable: bool,
    doc: Uuid,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let now = Utc::now();
    let Some(d) = snap.docs.get(&doc) else { return div().into_any_element() };
    let free = pages::editor(snap, doc, now).is_none_or(|u| u == snap.me);
    let can_restore = writable && pages::level(snap, d) >= Level::Edit && free;
    let rows: Vec<AnyElement> = match revisions.as_deref() {
        None => vec![style::note("Loading…").into_any_element()],
        Some([]) => vec![style::note("No history yet.").into_any_element()],
        Some(list) => list
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let who = r.actor_id.and_then(|u| snap.people.get(&u));
                let name = who.map_or("Someone".to_string(), |p| p.name.clone());
                let revision = r.id;
                div()
                    .id(ElementId::Name(format!("revision-{}", r.id).into()))
                    .test_support()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_h(px(32.))
                    .when_some(who, |d, p| d.child(style::avatar(p, 20.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(label(format!("{} by {name}", note_word(r.note)))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .text_color(style::faint())
                            .child(format!("v{}", r.version)),
                    )
                    .child(style::note(style::ago(r.at, now)).flex_none())
                    .when(i > 0 && can_restore, |d| {
                        d.child(
                            button(ElementId::Name(format!("restore-{}", r.id).into()), "Restore", Look::Plain, true)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.ui.update(cx, |ui, cx| {
                                        ui.restore_revision(doc, revision, Utc::now());
                                        cx.notify();
                                    })
                                })),
                        )
                    })
                    .into_any_element()
            })
            .collect(),
    };
    sheet_frame(520.)
        .id("history")
        .test_support()
        .child(
            div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(label(format!("History of {}", d.title))),
        )
        .child(div().id("history-rows").max_h(px(480.)).overflow_y_scroll().flex().flex_col().gap_1().children(rows))
        .child(
            div().flex().justify_end().child(
                button("history-close", "Close", Look::Plain, true)
                    .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
            ),
        )
        .into_any_element()
}

/// Someone saved the page while this person's save was on its way: both texts, theirs first.
/// Keep theirs drops what this person typed; keep both puts it below theirs. Closing the dialog
/// keeps both.
pub fn conflict(
    snap: Option<&Snapshot>,
    mine: &str,
    theirs: &str,
    by: Option<Uuid>,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let who = by.and_then(|u| snap.and_then(|s| s.people.get(&u))).map_or("someone".to_string(), |p| p.name.clone());
    sheet_frame(620.)
        .id("page-conflict")
        .test_support()
        .child(style::heading("Your save conflicted"))
        .child(style::note(
            "Someone saved this page while your change was on its way. Nothing you typed is dropped: both texts are kept so you can merge them.",
        ))
        .child(
            div()
                .id("conflict-texts")
                .max_h(px(460.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_size(px(12.)).text_color(style::mute()).child(label(format!("Saved by {who} (current)"))))
                .child(text_box(snap, theirs))
                .child(style::note("Your text"))
                .child(text_box(snap, mine)),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(button("conflict-theirs", "Keep theirs", Look::Plain, true).on_click(cx.listener(
                    |this, _, window, cx| this.settle_conflict(Settle::Theirs, window, cx),
                )))
                .child(button("conflict-both", "Keep both, mine below theirs", Look::Primary, true).on_click(
                    cx.listener(|this, _, window, cx| this.settle_conflict(Settle::Both, window, cx)),
                )),
        )
        .into_any_element()
}

/// Text typed in a page that couldn't be saved, and why, so the person can copy it.
pub fn unsaved(mine: String, why: String, cx: &mut Context<Shell>) -> AnyElement {
    let copied = mine.clone();
    sheet_frame(560.)
        .id("page-unsaved")
        .test_support()
        .child(style::heading("Your change wasn't saved"))
        .child(div().text_size(px(13.)).child(label(why)))
        .child(style::note("Here is what you typed, so nothing is lost. Copy it before you close this."))
        .child(
            div()
                .id("unsaved-text")
                .max_h(px(360.))
                .overflow_y_scroll()
                .p_3()
                .rounded(px(8.))
                .bg(style::panel())
                .border_1()
                .border_color(style::line())
                .text_size(px(13.))
                .child(wrapped(mine)),
        )
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    button("unsaved-close", "Close", Look::Plain, true)
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                )
                .child(button("unsaved-copy", "Copy my text", Look::Primary, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        this.ui.update(cx, |ui, cx| {
                            ui.toast("Copied.".into(), Utc::now());
                            cx.notify();
                        });
                    },
                ))),
        )
        .into_any_element()
}

/// Where a page goes: the top of its place, or under one of its place's pages this person can
/// edit (not the page itself or one below it). It goes last there.
pub fn move_page(snap: &Snapshot, doc: Uuid, cx: &mut Context<Shell>) -> AnyElement {
    let Some(d) = snap.docs.get(&doc) else { return div().into_any_element() };
    let place = pages::crumbs(snap, d).into_iter().next().unwrap_or_default();
    let here = d.parent_id;
    let mut rows: Vec<AnyElement> = vec![
        row("move-top", here.is_none())
            .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(format!("Top of {place}"))))
            .when(here.is_none(), |r| r.child(style::note("here")))
            .on_click(cx.listener(move |this, _, window, cx| this.move_page_to(doc, None, window, cx)))
            .into_any_element(),
    ];
    for (depth, p) in pages::parents_for(snap, d) {
        let on = here == Some(p.id);
        let parent = p.id;
        rows.push(
            row(ElementId::Name(format!("move-under-{}", p.id).into()), on)
                .pl(px(8. + (depth as f32 + 1.) * 14.))
                .child(page_mark(style::mute()))
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(p.title.clone())))
                .when(on, |r| r.child(style::note("here")))
                .on_click(cx.listener(move |this, _, window, cx| this.move_page_to(doc, Some(parent), window, cx)))
                .into_any_element(),
        );
    }
    sheet_frame(460.)
        .id("move-page")
        .test_support()
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(label(format!("Move {}", d.title))))
        .child(style::note("Pick where it goes. It goes last there, with the pages under it."))
        .child(div().id("move-rows").max_h(px(420.)).overflow_y_scroll().flex().flex_col().gap(px(1.)).children(rows))
        .child(
            div().flex().justify_end().child(
                button("move-cancel", "Cancel", Look::Plain, true)
                    .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
            ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn the_lease_countdown_rounds_up_and_never_shows_zero() {
        let now = Utc::now();
        assert_eq!(seconds_left(now + Duration::milliseconds(29_100), now), 30);
        assert_eq!(seconds_left(now + Duration::seconds(5), now), 5);
        assert_eq!(seconds_left(now + Duration::milliseconds(10), now), 1);
        assert_eq!(seconds_left(now - Duration::seconds(1), now), 1);
    }

    #[test]
    fn new_page_goes_where_the_window_is() {
        use ob_client::fixtures::{HANDBOOK, PLAN, WEB, docs_world, uid};
        let snap = docs_world(ob_client::fixtures::MEMBER);
        assert_eq!(new_page_place(&snap, View::Home), None);
        assert_eq!(
            new_page_place(&snap, View::Project { id: uid(WEB), tab: crate::state::nav::Tab::Board }),
            Some(uid(WEB))
        );
        assert_eq!(new_page_place(&snap, View::Doc(uid(PLAN))), Some(uid(WEB)), "a project page: its project");
        assert_eq!(new_page_place(&snap, View::Doc(uid(HANDBOOK))), None);
    }
}
