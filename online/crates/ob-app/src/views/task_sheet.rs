//! A work item's sheet: title and notes (saved when you leave the field, press Return, or close
//! the sheet), its properties, pin and archive, where it is mentioned, and its history. Viewers see
//! it read-only. While someone else changes the item, fields you are not typing in follow their
//! change. In the notes, `@` suggests people, work items and pages; people and pages show by name
//! while you edit, and the notes below show mentions as chips.
use chrono::{DateTime, NaiveDate, Utc};
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, AppContext, Context, ElementId, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, anchored,
    component::input::{Enter, Escape, IndentInline, InputEvent, InputState, MoveDown, MoveUp, TextareaState},
    deferred, div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::chat;
use ob_client::ops::{Op, TaskPatch};
use ob_client::query;
use ob_shared::access::Level;
use ob_shared::chat::{Named, readable, storable};
use ob_shared::model::{ChannelKind, Priority, TaskKind};
use ob_shared::records::{MessageRecord, Snapshot, TaskRecord};
use serde::Deserialize;
use uuid::Uuid;

use super::chat::{Picker, Reader, channel_mark, open_target, picker_view};
use super::shell::{Shell, sheet_frame};
use super::sidebar::presence;
use super::style::{self, Look, button, row};
use crate::state::nav::View;
use crate::state::overlay::Overlay;
use crate::state::ui::Ui;
use crate::text::markdown_view::{link_at, markdown_view_in};
use crate::text::{field, label, markdown_editor, wrapped};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Status,
    Assignee,
    Priority,
    Type,
    Module,
    Labels,
}

/// One entry of a task's history, as the server sends it.
#[derive(Clone, Debug, Deserialize)]
pub struct Change {
    pub at: DateTime<Utc>,
    pub actor_id: Option<Uuid>,
    pub field: String,
    pub old_value: String,
    pub new_value: String,
}

pub struct TaskSheet {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    api: Option<ob_sdk::Client>,
    pub task: Uuid,
    pub title: Entity<InputState>,
    pub notes: Entity<TextareaState>,
    pub due: Entity<InputState>,
    /// The notes version the text in the editor started from.
    notes_base: i64,
    /// The people and pages the notes editor shows by name, and the mentions they stand for.
    notes_named: Vec<Named>,
    /// What each field last showed of the item, or last saved (the notes as stored). A field
    /// that differs holds an edit not saved yet: that is what is saved, and a change from
    /// elsewhere doesn't overwrite it.
    title_shown: String,
    notes_shown: String,
    due_shown: String,
    pub open: Option<Prop>,
    due_error: Option<String>,
    history: Option<Vec<Change>>,
    history_for: Option<DateTime<Utc>>,
    /// What `@` offers in the notes.
    pub picker: Option<Picker>,
    focus: FocusHandle,
}

fn task(ui: &Entity<Ui>, id: Uuid, cx: &gpui_kit::App) -> Option<(Snapshot, TaskRecord, bool)> {
    let ui = ui.read(cx);
    let snap = ui.store.shown()?;
    let t = snap.tasks.get(&id)?.clone();
    let editable = ui.store.writable() && query::level(snap, t.project_id) >= Level::Edit;
    Some((snap.clone(), t, editable))
}

impl TaskSheet {
    pub fn new(
        shell: Entity<Shell>,
        ui: Entity<Ui>,
        api: Option<ob_sdk::Client>,
        id: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let t = task(&ui, id, cx).map(|x| x.1);
        let (title_text, notes_text, version, due_text) = t
            .map(|t| (t.title, t.notes, t.notes_version, t.due_date.map(|d| d.to_string()).unwrap_or_default()))
            .unwrap_or_default();
        let (title_shown, notes_shown, due_shown) = (title_text.clone(), notes_text.clone(), due_text.clone());
        let title = cx.new(|cx| InputState::new(window, cx).default_value(title_text));
        // People and pages by name while editing, as in a message being edited.
        let (notes_text, notes_named) = readable(&notes_text);
        let notes =
            cx.new(|cx| TextareaState::new(window, cx).placeholder("Add notes (Markdown)").default_value(notes_text));
        let due = cx.new(|cx| InputState::new(window, cx).placeholder("YYYY-MM-DD").default_value(due_text));
        cx.subscribe_in(&title, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.save_title(window, cx);
            }
        })
        .detach();
        cx.subscribe_in(&notes, window, |this, _, ev: &InputEvent, window, cx| match ev {
            // An edit starts from the version shown; one not saved yet keeps the version it began on.
            InputEvent::Focus if this.notes_source(cx) == this.notes_shown => {
                this.notes_base = task(&this.ui, this.task, cx).map_or(0, |t| t.1.notes_version)
            }
            InputEvent::Blur => this.save_notes(window, cx),
            InputEvent::Change => this.notes_changed(window, cx),
            _ => {}
        })
        .detach();
        cx.subscribe_in(&due, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                this.save_due(window, cx);
            }
        })
        .detach();
        let ui = ui.clone();
        cx.observe_in(&ui, window, |this, _, window, cx| this.follow(window, cx)).detach();
        // Where it is mentioned: messages come from the server, notes from here.
        ui.update(cx, |ui, _| ui.read_task_mentions(id));
        let mut sheet = Self {
            shell,
            ui,
            api,
            task: id,
            title,
            notes,
            due,
            notes_base: version,
            notes_named,
            title_shown,
            notes_shown,
            due_shown,
            open: None,
            due_error: None,
            history: None,
            history_for: None,
            picker: None,
            focus: cx.focus_handle(),
        };
        sheet.load_history(cx);
        sheet
    }

    /// Fields the person is not typing in, and that hold no edit of theirs, follow the item's
    /// current values.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, t, _)) = task(&self.ui, self.task, cx) else { return };
        let title = self.title.read(cx);
        if !title.focus_handle(cx).is_focused(window)
            && title.value() == self.title_shown
            && t.title != self.title_shown
        {
            self.title.update(cx, |s, cx| s.set_value(t.title.clone(), window, cx));
            self.title_shown = t.title.clone();
        }
        let notes = self.notes.read(cx);
        if !notes.focus_handle(cx).is_focused(window)
            && self.notes_source(cx) == self.notes_shown
            && t.notes != self.notes_shown
        {
            let (text, named) = readable(&t.notes);
            self.notes.update(cx, |s, cx| s.set_value(text, window, cx));
            self.notes_named = named;
            self.notes_shown = t.notes.clone();
            self.notes_base = t.notes_version;
        }
        let due = t.due_date.map(|d| d.to_string()).unwrap_or_default();
        let field = self.due.read(cx);
        if !field.focus_handle(cx).is_focused(window) && field.value() == self.due_shown && due != self.due_shown {
            self.due.update(cx, |s, cx| s.set_value(due.clone(), window, cx));
            self.due_shown = due;
        }
        if self.history_for != Some(t.updated_at) {
            self.load_history(cx);
        }
        cx.notify();
    }

    fn load_history(&mut self, cx: &mut Context<Self>) {
        let Some((_, t, _)) = task(&self.ui, self.task, cx) else { return };
        self.history_for = Some(t.updated_at);
        if t.number == 0 {
            return; // not on the server yet
        }
        let Some(api) = self.api.clone() else { return };
        let id = self.task;
        let me = cx.entity().downgrade();
        crate::net::runtime::spawn(
            cx,
            async move { api.get::<Vec<Change>>(&format!("/tasks/{id}/history")).await },
            move |result, cx| {
                if let (Ok(list), Some(me)) = (result, me.upgrade()) {
                    me.update(cx, |s, cx| {
                        s.history = Some(list);
                        cx.notify();
                    });
                }
            },
        );
    }

    /// While typing in the notes, `@` offers the people who can see the project and work items.
    fn notes_changed(&mut self, window: &Window, cx: &mut Context<Self>) {
        let notes = self.notes.read(cx);
        let focused = notes.focus_handle(cx).is_focused(window);
        let (text, caret) = (notes.value().to_string(), notes.cursor());
        let ui = self.ui.read(cx);
        let id = self.task;
        self.picker = ui.store.shown().filter(|_| focused).and_then(|snap| {
            let project = snap.tasks.get(&id)?.project_id;
            Picker::for_text(snap, &chat::note_people(snap, project), Some(project), &text, caret)
        });
        cx.notify();
    }

    /// Writes the chosen suggestion over the `@` and what was typed after it: a person by name,
    /// a work item by its id.
    pub fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.take() else { return };
        let Some(item) = picker.items.get(index).copied() else { return };
        let Some((insert, named)) = self.ui.read(cx).store.shown().and_then(|s| chat::insertion(s, item)) else {
            return;
        };
        let caret = self.notes.read(cx).cursor();
        self.notes.update(cx, |n, cx| {
            n.set_selected_range(picker.at..caret, cx);
            n.replace(format!("{insert} "), window, cx);
            n.focus(window, cx);
        });
        if let Some(n) = named {
            // Last, so it wins over another of the same name.
            self.notes_named.retain(|x| *x != n);
            self.notes_named.push(n);
        }
        self.picker = None;
        cx.notify();
    }

    /// The notes as stored: each name the editor shows written as its mention.
    fn notes_source(&self, cx: &gpui_kit::App) -> String {
        storable(&self.notes.read(cx).value(), &self.notes_named)
    }

    /// The notes editor, with what `@` offers under it. While the list is open, the arrows move
    /// in it, Return or Tab picks and Escape closes it (not the sheet).
    fn notes_editor(&self, snap: &Snapshot, cx: &mut Context<Self>) -> AnyElement {
        let picker =
            self.picker.as_ref().map(|p| picker_view(snap, p, cx, |this: &mut Self, n, w, cx| this.pick(n, w, cx)));
        div()
            .id("notes-box")
            .test_support()
            .relative()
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
            .child(markdown_editor(&self.notes).h(px(160.)))
            .when_some(picker, |d, p| {
                d.child(div().absolute().top_full().left_0().child(deferred(anchored().child(p)).with_priority(1)))
            })
            .into_any_element()
    }

    /// Where the item is mentioned, among the places this person can see: messages (read from
    /// the server), pages and other items' notes. Nothing when there are none, as in the
    /// prototype.
    fn mentioned_in(&self, snap: &Snapshot, t: &TaskRecord, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ui = self.ui.read(cx);
        let now = Utc::now();
        let messages: Vec<MessageRecord> = ui.task_mentions(t.id).map(|m| m.to_vec()).unwrap_or_default();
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
        for d in ob_client::docs::pages_mentioning_task(snap, t) {
            let id = d.id;
            rows.push(
                row(ElementId::Name(format!("mentioned-page-{id}").into()), false)
                    .child(super::docs::page_mark(style::mute()))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(d.title.clone())))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shell.update(cx, |sh, cx| sh.go(View::Doc(id), cx));
                    }))
                    .into_any_element(),
            );
        }
        for other in chat::mentioned_in_notes(snap, t) {
            let id = other.id;
            rows.push(
                row(ElementId::Name(format!("mentioned-task-{id}").into()), false)
                    .child(style::kind_mark(other.kind))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(format!(
                        "{} {}",
                        query::task_ref(snap, other),
                        other.title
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
                .mt_2()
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

    fn change(&self, op: Op, cx: &mut Context<Self>) {
        self.shell.update(cx, |sh, cx| {
            sh.change(op, cx);
        });
    }

    fn patch(&self, patch: TaskPatch, cx: &mut Context<Self>) {
        self.change(Op::UpdateTask { id: self.task, patch }, cx);
    }

    /// The title as typed, when it is an edit to save: typed here, not empty, and not the item's.
    fn typed_title(&self, t: &TaskRecord, cx: &gpui_kit::App) -> Option<String> {
        let value = self.title.read(cx).value().to_string();
        (value != self.title_shown && !value.trim().is_empty() && value.trim() != t.title).then_some(value)
    }

    /// The notes as typed, as stored, when they are an edit to save: typed here, and not the item's.
    fn typed_notes(&self, t: &TaskRecord, cx: &gpui_kit::App) -> Option<String> {
        Some(self.notes_source(cx)).filter(|notes| *notes != self.notes_shown && *notes != t.notes)
    }

    /// The due date as typed, when it is an edit to save (`Some(None)` clears it), or why it isn't
    /// a date.
    fn typed_due(&self, t: &TaskRecord, cx: &gpui_kit::App) -> Result<Option<Option<NaiveDate>>, String> {
        let typed = self.due.read(cx).value().to_string();
        if typed == self.due_shown {
            return Ok(None);
        }
        let value = typed.trim();
        let date = if value.is_empty() {
            None
        } else {
            ob_shared::rules::text::validate_date(value).map_err(|e| e.message)?;
            Some(NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|e| e.to_string())?)
        };
        Ok((date != t.due_date).then_some(date))
    }

    fn save_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, t, editable)) = task(&self.ui, self.task, cx) else { return };
        if !editable {
            return;
        }
        match self.typed_title(&t, cx) {
            Some(title) => {
                self.title_shown = title.clone();
                self.patch(TaskPatch { title: Some(title), ..Default::default() }, cx);
            }
            // Emptied: the title comes back.
            None if self.title.read(cx).value().trim().is_empty() => {
                self.title.update(cx, |s, cx| s.set_value(t.title.clone(), window, cx));
                self.title_shown = t.title.clone();
            }
            None => {}
        }
    }

    fn save_notes(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some((_, t, editable)) = task(&self.ui, self.task, cx) else { return };
        if let Some(notes) = self.typed_notes(&t, cx).filter(|_| editable) {
            self.notes_shown = notes.clone();
            self.patch(
                TaskPatch { notes: Some(notes), notes_version: Some(self.notes_base), ..Default::default() },
                cx,
            );
        }
    }

    fn save_due(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some((_, t, editable)) = task(&self.ui, self.task, cx) else { return };
        match self.typed_due(&t, cx) {
            Err(message) => self.due_error = Some(message),
            Ok(change) => {
                self.due_error = None;
                if let Some(date) = change.filter(|_| editable) {
                    self.due_shown = self.due.read(cx).value().to_string();
                    self.patch(TaskPatch { due_date: Some(date), ..Default::default() }, cx);
                }
            }
        }
        cx.notify();
    }

    /// For a sheet that is closing, what its fields hold that isn't saved, as one change: the
    /// fields go with the sheet before they can say they were left. A due date that isn't one
    /// comes back as why instead.
    pub fn unsaved(&self, cx: &gpui_kit::App) -> (Option<Op>, Option<String>) {
        let Some((_, t, true)) = task(&self.ui, self.task, cx) else { return (None, None) };
        let notes = self.typed_notes(&t, cx);
        let (due_date, why) = match self.typed_due(&t, cx) {
            Ok(due) => (due, None),
            Err(why) => (None, Some(why)),
        };
        let patch = TaskPatch {
            title: self.typed_title(&t, cx),
            notes_version: notes.as_ref().map(|_| self.notes_base),
            notes,
            due_date,
            ..Default::default()
        };
        let op = (patch != TaskPatch::default()).then_some(Op::UpdateTask { id: self.task, patch });
        (op, why)
    }

    fn toggle(&mut self, prop: Prop, cx: &mut Context<Self>) {
        self.open = if self.open == Some(prop) { None } else { Some(prop) };
        cx.notify();
    }

    fn choose(&mut self, prop: Prop, value: Choice, cx: &mut Context<Self>) {
        let Some((snap, t, _)) = task(&self.ui, self.task, cx) else { return };
        let op = match value {
            Choice::Lane(lane) => {
                if lane == t.lane_id {
                    None
                } else {
                    // To the top of the chosen lane, like the board's status change.
                    Some(Op::MoveTask { id: t.id, lane_id: lane, after: None, before: None })
                }
            }
            Choice::Assignee(a) => {
                Some(Op::UpdateTask { id: t.id, patch: TaskPatch { assignee_id: Some(a), ..Default::default() } })
            }
            Choice::Priority(p) => {
                Some(Op::UpdateTask { id: t.id, patch: TaskPatch { priority: Some(p), ..Default::default() } })
            }
            Choice::Kind(k) => {
                Some(Op::UpdateTask { id: t.id, patch: TaskPatch { kind: Some(k), ..Default::default() } })
            }
            Choice::Module(m) => {
                Some(Op::UpdateTask { id: t.id, patch: TaskPatch { module_id: Some(m), ..Default::default() } })
            }
            Choice::Label(l) => {
                let mut ids = t.label_ids.clone();
                if let Some(i) = ids.iter().position(|x| *x == l) {
                    ids.remove(i);
                } else {
                    ids.push(l);
                }
                // Keep the project's label order.
                let order: Vec<Uuid> = query::labels(&snap, t.project_id).iter().map(|x| x.id).collect();
                ids.sort_by_key(|x| order.iter().position(|o| o == x));
                Some(Op::UpdateTask { id: t.id, patch: TaskPatch { label_ids: Some(ids), ..Default::default() } })
            }
        };
        if prop != Prop::Labels {
            self.open = None;
        }
        if let Some(op) = op {
            self.change(op, cx);
        }
        cx.notify();
    }
}

#[derive(Clone, Copy)]
enum Choice {
    Lane(Uuid),
    Assignee(Option<Uuid>),
    Priority(Priority),
    Kind(TaskKind),
    Module(Option<Uuid>),
    Label(Uuid),
}

impl Focusable for TaskSheet {
    fn focus_handle(&self, _: &gpui_kit::App) -> FocusHandle {
        self.focus.clone()
    }
}

fn prop_row(name: &'static str, value: AnyElement) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_h(px(30.))
        .child(div().w(px(84.)).flex_none().text_color(style::mute()).text_size(px(12.)).child(name))
        .child(value)
}

impl Render for TaskSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((snap, t, editable)) = task(&self.ui, self.task, cx) else {
            return sheet_frame(420.)
                .child(style::note("This work item is gone, or you no longer have access."))
                .into_any_element();
        };
        let project = snap.projects.get(&t.project_id).cloned();
        let pinned = query::pin_of(&snap, t.id).is_some();
        let archived = t.archived_at.is_some();
        let writable = self.ui.read(cx).store.writable();

        // Options for the open picker.
        let options: Vec<(String, String, bool, Choice)> = match self.open {
            None => vec![],
            Some(Prop::Status) => query::lanes(&snap, t.project_id)
                .into_iter()
                .map(|l| (format!("opt-lane-{}", l.id), l.name.clone(), l.id == t.lane_id, Choice::Lane(l.id)))
                .collect(),
            Some(Prop::Assignee) => {
                let mut v = vec![(
                    "opt-assignee-none".to_string(),
                    "None".to_string(),
                    t.assignee_id.is_none(),
                    Choice::Assignee(None),
                )];
                let assignable = query::assignable(&snap, t.project_id);
                // Someone who can no longer be assigned stays shown while they are.
                let current =
                    t.assignee_id.filter(|a| !assignable.iter().any(|p| p.id == *a)).and_then(|a| snap.people.get(&a));
                v.extend(assignable.into_iter().chain(current).map(|p| {
                    (
                        format!("opt-assignee-{}", p.id),
                        p.name.clone(),
                        t.assignee_id == Some(p.id),
                        Choice::Assignee(Some(p.id)),
                    )
                }));
                v
            }
            Some(Prop::Priority) => Priority::ALL
                .iter()
                .rev()
                .map(|p| {
                    (
                        format!("opt-priority-{}", p.as_str()),
                        p.display().to_string(),
                        t.priority == *p,
                        Choice::Priority(*p),
                    )
                })
                .collect(),
            Some(Prop::Type) => TaskKind::ALL
                .iter()
                .map(|k| (format!("opt-kind-{}", k.as_str()), k.display().to_string(), t.kind == *k, Choice::Kind(*k)))
                .collect(),
            Some(Prop::Module) => {
                let mut v = vec![(
                    "opt-module-none".to_string(),
                    "No module".to_string(),
                    t.module_id.is_none(),
                    Choice::Module(None),
                )];
                v.extend(query::modules(&snap, t.project_id).into_iter().map(|m| {
                    (
                        format!("opt-module-{}", m.id),
                        m.name.clone(),
                        t.module_id == Some(m.id),
                        Choice::Module(Some(m.id)),
                    )
                }));
                v
            }
            Some(Prop::Labels) => query::labels(&snap, t.project_id)
                .into_iter()
                .map(|l| {
                    (format!("opt-label-{}", l.id), l.name.clone(), t.label_ids.contains(&l.id), Choice::Label(l.id))
                })
                .collect(),
        };
        let open = self.open;
        let picker = |prop: Prop, text: String, cx: &mut Context<Self>| -> AnyElement {
            let id = ElementId::Name(format!("prop-{prop:?}").into());
            let mut el = div()
                .id(id)
                .test_support()
                .flex_1()
                .min_w(px(0.))
                .px_2()
                .h(px(28.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .border_1()
                .border_color(style::line())
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(text)));
            if editable {
                el = el
                    .cursor_pointer()
                    .hover(|s| s.bg(style::hover()))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(prop, cx)));
            } else {
                el = el.opacity(0.7);
            }
            el.into_any_element()
        };
        let list = |cx: &mut Context<Self>| -> AnyElement {
            let prop = open.expect("a picker is open");
            div()
                .id("picker")
                .test_support()
                .max_h(px(220.))
                .overflow_y_scroll()
                .p_1()
                .rounded(px(8.))
                .border_1()
                .border_color(style::line())
                .bg(style::bg())
                .when(options.is_empty(), |d| d.child(style::note("No labels in this project").p_2()))
                .children(options.iter().map(|(id, text, on, choice)| {
                    let choice = *choice;
                    row(ElementId::Name(id.clone().into()), *on)
                        .when(prop == Prop::Labels, |d| d.child(div().w(px(14.)).child(if *on { "✓" } else { "" })))
                        .child(label(text.clone()))
                        .on_click(cx.listener(move |this, _, _, cx| this.choose(prop, choice, cx)))
                }))
                .into_any_element()
        };

        let lane_name = snap.lanes.get(&t.lane_id).map(|l| l.name.clone()).unwrap_or_default();
        let assignee = t.assignee_id.and_then(|a| snap.people.get(&a)).map(|p| p.name.clone()).unwrap_or("None".into());
        let module =
            t.module_id.and_then(|m| snap.modules.get(&m)).map(|m| m.name.clone()).unwrap_or("No module".into());
        let labels: Vec<String> =
            t.label_ids.iter().filter_map(|l| snap.labels.get(l)).map(|l| l.name.clone()).collect();
        let creator =
            t.created_by.and_then(|c| snap.people.get(&c)).map(|p| p.name.clone()).unwrap_or("Unknown".into());
        let key = snap.projects.get(&t.project_id).map(|p| p.key.clone()).unwrap_or_default();

        let mut props = div().w(px(300.)).flex_none().flex().flex_col().gap_1();
        for (prop, name, value) in [
            (Prop::Status, "Status", lane_name),
            (Prop::Assignee, "Assignee", assignee),
            (Prop::Priority, "Priority", t.priority.display().to_string()),
            (Prop::Type, "Type", t.kind.display().to_string()),
            (Prop::Module, "Module", module),
            (Prop::Labels, "Labels", if labels.is_empty() { "No labels".to_string() } else { labels.join(", ") }),
        ] {
            props = props.child(prop_row(name, picker(prop, value, cx)));
            if open == Some(prop) {
                props = props.child(list(cx));
            }
        }
        props =
            props
                .child(prop_row(
                    "Due",
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .child(if editable {
                            field(&self.due).into_any_element()
                        } else {
                            style::note(t.due_date.map(|d| d.to_string()).unwrap_or("None".into())).into_any_element()
                        })
                        .when_some(self.due_error.clone(), |d, e| d.child(style::note(e).text_color(style::red())))
                        .into_any_element(),
                ))
                .child(prop_row(
                    "Created by",
                    div().id("task-created-by").test_support().child(label(creator)).into_any_element(),
                ))
                .child(
                    div().id("assignee-note").test_support().mt_2().text_size(px(12.)).text_color(style::mute()).child(
                        wrapped(format!("One assignee per work item. Only people who can edit {key} are listed.")),
                    ),
                )
                .child(div().flex().gap_2().mt_2().when(
                    editable || (writable && archived && query::level(&snap, t.project_id) >= Level::Edit),
                    |d| {
                        d.child(
                            button("task-archive", if archived { "Restore" } else { "Archive" }, Look::Plain, true)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let id = this.task;
                                    this.shell.update(cx, |sh, cx| sh.toggle_archived(id, cx));
                                })),
                        )
                    },
                ));

        let history: Vec<AnyElement> = self
            .history
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(|h| {
                let who =
                    h.actor_id.and_then(|a| snap.people.get(&a)).map(|p| p.name.clone()).unwrap_or("Someone".into());
                let field_name = if h.field == "created" { "Created".to_string() } else { capitalize(&h.field) };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .py_1()
                    .border_b_1()
                    .border_color(style::line())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().font_weight(gpui_kit::FontWeight::SEMIBOLD).child(field_name))
                            .child(style::note("by"))
                            .child(div().min_w(px(0.)).text_color(style::mute()).child(label(who)))
                            .child(div().flex_1())
                            .child(style::note(h.at.format("%b %-d, %H:%M").to_string())),
                    )
                    .when(h.field == "created", |d| {
                        d.child(div().flex().gap_1().child(style::note("In")).child(label(h.new_value.clone())))
                    })
                    .when(h.field != "created" && h.field != "archived", |d| {
                        d.child(div().text_color(style::faint()).child(wrapped(history_value(&h.field, &h.old_value))))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child("↳")
                                    .child(div().flex_1().child(wrapped(history_value(&h.field, &h.new_value)))),
                            )
                    })
                    .into_any_element()
            })
            .collect();

        let notes_editor = editable.then(|| self.notes_editor(&snap, cx));
        let notes_view = (!t.notes.is_empty()).then(|| {
            let view = markdown_view_in(&t.notes, &Reader(&snap));
            let probes = view.probes();
            let shell = self.shell.clone();
            div()
                .id("task-notes")
                .test_support()
                .p_3()
                .rounded(px(8.))
                .bg(style::panel())
                .border_1()
                .border_color(style::line())
                .child(view)
                .on_click(move |ev, _, cx| {
                    if let Some(target) = link_at(&probes, ev.position()) {
                        open_target(&shell, &target, cx);
                    }
                })
        });
        let mentioned = self.mentioned_in(&snap, &t, cx);

        let left = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap_2()
            .when(!editable, |d| {
                d.child(style::note(if writable {
                    "You can view this project. Ask a project manager for edit access."
                } else {
                    "Offline: read-only."
                }))
            })
            .child(if editable {
                div().text_size(px(18.)).child(field(&self.title)).into_any_element()
            } else {
                div()
                    .text_size(px(18.))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(label(t.title.clone()))
                    .into_any_element()
            })
            .child(style::note("Notes"))
            .when_some(notes_editor, |d, editor| {
                d.child(editor).child(style::note(
                    "Saved when you leave the field. Edits by the same person within 60 s fold into one history entry.",
                ))
            })
            .when_some(notes_view, |d, view| d.child(view))
            .when(t.notes.is_empty() && !editable, |d| d.child(style::note("No notes.")))
            .when_some(mentioned, |d, m| d.child(m))
            .child(style::heading("History").mt_2())
            .when(self.history.is_none(), |d| d.child(style::note("Loading…")))
            .children(history);

        sheet_frame(900.)
            .id("task-sheet")
            .test_support()
            .h(px(640.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(style::kind_mark(t.kind))
                    .child(div().text_size(px(12.)).text_color(style::faint()).child(query::task_ref(&snap, &t)))
                    .when_some(project, |d, p| {
                        d.child(div().min_w(px(0.)).text_color(style::mute()).child(label(p.name)))
                    })
                    .when(archived, |d| d.child(style::chip().child("Archived")))
                    .child(div().flex_1())
                    .child(button("task-pin", if pinned { "Unpin" } else { "Pin" }, Look::Plain, writable).on_click(
                        cx.listener(|this, _, _, cx| {
                            let id = this.task;
                            this.shell.update(cx, |sh, cx| sh.toggle_pin(id, cx));
                        }),
                    ))
                    .child(button("task-close", "Close", Look::Ghost, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx));
                        },
                    ))),
            )
            .child(
                div()
                    .id("task-body")
                    .test_support()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .flex()
                    .gap_5()
                    .child(left)
                    .child(props),
            )
            .into_any_element()
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// A value in the history as people read it: "None" for nothing, and people and pages mentioned
/// in the notes by name, as the notes editor shows them.
fn history_value(field: &str, value: &str) -> String {
    match (field, value) {
        (_, "") => "None".into(),
        ("notes", notes) => ob_shared::chat::plain_text(notes),
        (_, value) => value.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::history_value;
    use ob_shared::chat::person_mention;
    use uuid::Uuid;

    #[test]
    fn history_shows_people_in_notes_by_name_and_nothing_as_none() {
        let lina = person_mention(Uuid::from_u128(7), "Lina Saleh");
        assert_eq!(history_value("notes", &format!("Ask {lina} first")), "Ask @Lina Saleh first");
        assert_eq!(history_value("notes", ""), "None");
        assert_eq!(history_value("title", "Header"), "Header");
        assert_eq!(history_value("due_date", ""), "None");
    }
}
