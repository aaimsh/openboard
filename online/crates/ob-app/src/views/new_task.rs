//! The new work item sheet. The app makes the item's id, so a retry after a dropped connection
//! can't create it twice. Return in the title creates it.
use chrono::NaiveDate;
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
    component::input::{InputEvent, InputState, TextareaState},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::ops::{NewTask, Op};
use ob_client::query;
use ob_shared::model::{Priority, TaskKind, TaskStatus};
use uuid::Uuid;

use super::shell::{Shell, sheet_frame};
use super::style::{self, Look, button, row};
use crate::state::ui::Ui;
use crate::text::{field, label, markdown_editor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Lane,
    Kind,
    Priority,
    Assignee,
}

/// A picker option: key, shown text, chosen, and what picking it does.
type Choice = (String, String, bool, Box<dyn Fn(&mut NewTaskSheet)>);

pub struct NewTaskSheet {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub project: Uuid,
    pub title: Entity<InputState>,
    pub notes: Entity<TextareaState>,
    pub due: Entity<InputState>,
    pub lane: Option<Uuid>,
    pub kind: TaskKind,
    pub priority: Priority,
    pub assignee: Option<Uuid>,
    open: Option<Pick>,
    error: Option<String>,
}

impl NewTaskSheet {
    pub fn new(
        shell: Entity<Shell>,
        ui: Entity<Ui>,
        project: Uuid,
        lane: Option<Uuid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = cx.new(|cx| InputState::new(window, cx).placeholder("Title"));
        let notes = cx.new(|cx| TextareaState::new(window, cx).placeholder("Notes (Markdown)"));
        let due = cx.new(|cx| InputState::new(window, cx).placeholder("Due: YYYY-MM-DD"));
        cx.subscribe_in(&title, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.create(window, cx);
            }
        })
        .detach();
        // Without a lane, the first To Do lane (else the backlog), as the server does.
        let lane = lane.or_else(|| {
            let ui = ui.read(cx);
            let snap = ui.store.shown()?;
            let lanes = query::lanes(snap, project);
            lanes.iter().find(|l| l.status == TaskStatus::Todo).or_else(|| lanes.first()).map(|l| l.id)
        });
        Self {
            shell,
            ui,
            project,
            title,
            notes,
            due,
            lane,
            kind: TaskKind::Task,
            priority: Priority::NoPriority,
            assignee: None,
            open: None,
            error: None,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.title.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.title.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.error = Some("A work item needs a title.".into());
            cx.notify();
            return;
        }
        let due_text = self.due.read(cx).value().trim().to_string();
        let due_date = if due_text.is_empty() {
            None
        } else {
            match ob_shared::rules::text::validate_date(&due_text)
                .ok()
                .and_then(|_| NaiveDate::parse_from_str(&due_text, "%Y-%m-%d").ok())
            {
                Some(d) => Some(d),
                None => {
                    self.error = Some("Due dates are YYYY-MM-DD.".into());
                    cx.notify();
                    return;
                }
            }
        };
        let Some(lane) = self.lane else { return };
        let op = Op::CreateTask(NewTask {
            id: Uuid::new_v4(),
            project_id: self.project,
            lane_id: lane,
            title,
            notes: self.notes.read(cx).value().to_string(),
            kind: self.kind,
            priority: self.priority,
            due_date,
            module_id: None,
            label_ids: vec![],
            assignee_id: self.assignee,
            on_top: self.ui.read(cx).settings.new_items.on_top(),
        });
        self.shell.update(cx, |sh, cx| {
            if sh.change(op, cx) {
                sh.close_overlay(window, cx);
            }
        });
    }
}

impl Render for NewTaskSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown().cloned() else { return div().into_any_element() };
        let project_name = snap.projects.get(&self.project).map(|p| p.name.clone()).unwrap_or_default();
        let lanes = query::lanes(&snap, self.project);
        let people = query::assignable(&snap, self.project);
        let lane_name = self.lane.and_then(|l| snap.lanes.get(&l)).map(|l| l.name.clone()).unwrap_or_default();
        let assignee_name =
            self.assignee.and_then(|a| snap.people.get(&a)).map(|p| p.name.clone()).unwrap_or("None".into());
        let options: Vec<Choice> = match self.open {
            None => vec![],
            Some(Pick::Lane) => lanes
                .iter()
                .map(|l| {
                    let id = l.id;
                    (
                        format!("nt-lane-{id}"),
                        l.name.clone(),
                        self.lane == Some(id),
                        Box::new(move |s: &mut NewTaskSheet| s.lane = Some(id)) as Box<dyn Fn(&mut NewTaskSheet)>,
                    )
                })
                .collect(),
            Some(Pick::Kind) => TaskKind::ALL
                .iter()
                .map(|k| {
                    let k = *k;
                    (
                        format!("nt-kind-{}", k.as_str()),
                        k.display().to_string(),
                        self.kind == k,
                        Box::new(move |s: &mut NewTaskSheet| s.kind = k) as Box<dyn Fn(&mut NewTaskSheet)>,
                    )
                })
                .collect(),
            Some(Pick::Priority) => Priority::ALL
                .iter()
                .rev()
                .map(|p| {
                    let p = *p;
                    (
                        format!("nt-priority-{}", p.as_str()),
                        p.display().to_string(),
                        self.priority == p,
                        Box::new(move |s: &mut NewTaskSheet| s.priority = p) as Box<dyn Fn(&mut NewTaskSheet)>,
                    )
                })
                .collect(),
            Some(Pick::Assignee) => {
                let mut v: Vec<Choice> = vec![(
                    "nt-assignee-none".into(),
                    "None".into(),
                    self.assignee.is_none(),
                    Box::new(|s: &mut NewTaskSheet| s.assignee = None),
                )];
                for p in &people {
                    let id = p.id;
                    v.push((
                        format!("nt-assignee-{id}"),
                        p.name.clone(),
                        self.assignee == Some(id),
                        Box::new(move |s: &mut NewTaskSheet| s.assignee = Some(id)),
                    ));
                }
                v
            }
        };
        let chooser = |pick: Pick, name: &'static str, value: String, cx: &mut Context<Self>| -> AnyElement {
            div()
                .id(ElementId::Name(format!("nt-{pick:?}").into()))
                .test_support()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .h(px(28.))
                .rounded(px(6.))
                .border_1()
                .border_color(style::line())
                .cursor_pointer()
                .child(style::note(name))
                .child(div().max_w(px(160.)).overflow_hidden().child(label(value)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open = if this.open == Some(pick) { None } else { Some(pick) };
                    cx.notify();
                }))
                .into_any_element()
        };
        let list: Option<AnyElement> = (!options.is_empty()).then(|| {
            div()
                .id("nt-picker")
                .test_support()
                .max_h(px(200.))
                .overflow_y_scroll()
                .p_1()
                .rounded(px(8.))
                .border_1()
                .border_color(style::line())
                .children(options.into_iter().map(|(id, text, on, set)| {
                    row(ElementId::Name(id.into()), on).child(label(text)).on_click(cx.listener(
                        move |this, _, _, cx| {
                            set(this);
                            this.open = None;
                            cx.notify();
                        },
                    ))
                }))
                .into_any_element()
        });
        sheet_frame(620.)
            .id("new-task-sheet")
            .test_support()
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(style::heading("New work item in"))
                    .child(style::heading("").child(label(project_name))),
            )
            .child(div().text_size(px(16.)).child(field(&self.title)))
            .child(markdown_editor(&self.notes).h(px(120.)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(chooser(Pick::Lane, "Lane", lane_name, cx))
                    .child(chooser(Pick::Kind, "Type", self.kind.display().into(), cx))
                    .child(chooser(Pick::Priority, "Priority", self.priority.display().into(), cx))
                    .child(chooser(Pick::Assignee, "Assignee", assignee_name, cx))
                    .child(div().w(px(170.)).child(field(&self.due))),
            )
            .when_some(list, |d, l| d.child(l))
            .when_some(self.error.clone(), |d, e| d.child(style::note(e).text_color(style::red())))
            .child(style::note(
                "The app makes the new item's id itself, so a retry after a dropped connection can't create it twice.",
            ))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("nt-cancel", "Cancel", Look::Plain, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx));
                        },
                    )))
                    .child(
                        button("nt-create", "Create", Look::Primary, true)
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    ),
            )
            .into_any_element()
    }
}
