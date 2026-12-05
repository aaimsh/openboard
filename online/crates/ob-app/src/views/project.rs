//! A project: its header and tabs (Board, Docs, Archive, Labels and modules, Members & access). The board's drag picks
//! "before or after" the card under the pointer and asks for a move by anchors, never by index
//! (design rule 4).
use gpui_kit::{
    AnyElement, AppContext, Context, DragMoveEvent, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, TestSupportExt as _, Window, component::input::InputState, div,
    prelude::FluentBuilder as _, px,
};
use ob_client::ops::Op;
use ob_client::query::{self, AssigneeFilter, Filter};
use ob_shared::access::Level;
use ob_shared::model::{Priority, Visibility};
use ob_shared::records::{Snapshot, TaskRecord};
use uuid::Uuid;

use super::content::task_row;
use super::shell::{Dropdown, Shell};
use super::style::{self, Look, button, row};
use crate::state::nav::{Tab, View};
use crate::state::overlay::Overlay;
use crate::text::{field, label};

#[derive(Clone)]
pub struct DraggedCard {
    pub id: Uuid,
    pub title: String,
}

struct DragPreview(String);

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(240.))
            .p_2()
            .bg(style::bg())
            .border_1()
            .border_color(style::accent())
            .rounded(px(8.))
            .shadow_md()
            .font_family(crate::text::fonts::FAMILY)
            .text_size(px(13.))
            .child(label(self.0.clone()))
    }
}

/// The inputs of the Labels and modules tab.
pub struct StructureInputs {
    project: Uuid,
    label: Entity<InputState>,
    module: Entity<InputState>,
    /// The label or module being renamed, with its field.
    rename: Option<(Uuid, Entity<InputState>)>,
}

pub fn view(shell: &mut Shell, id: Uuid, tab: Tab, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let ui = shell.ui.read(cx);
    let writable = ui.store.writable();
    let snap = ui.store.shown().expect("loaded").clone();
    let Some(p) = snap.projects.get(&id).cloned() else { return div().into_any_element() };
    let level = query::level(&snap, id);
    let editable = writable && level >= Level::Edit;
    let manage = writable && level >= Level::Manage;

    let tabs = div().flex().gap_1().children(Tab::ALL.iter().map(|t| {
        let t = *t;
        button(
            ElementId::Name(format!("tab-{t:?}").into()),
            t.title(),
            if t == tab { Look::Plain } else { Look::Ghost },
            true,
        )
        .when(t == tab, |d| d.bg(style::selected()))
        .on_click(cx.listener(move |this, _, _, cx| this.go(View::Project { id, tab: t }, cx)))
    }));
    let archived = p.archived_at.is_some();
    // The project's own channel, which follows its access.
    let channel = snap.channels.values().find(|c| c.project_id == Some(id)).map(|c| (c.id, c.name.clone()));
    let header = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .px_5()
        .py_3()
        .border_b_1()
        .border_color(style::line())
        .child(style::project_glyph(&p.key, &p.color, 26.))
        .child(
            div()
                .min_w(px(0.))
                .text_size(px(20.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(label(p.name.clone())),
        )
        .child(style::chip().child(label(p.key.clone())))
        .child(style::chip().child(match p.visibility {
            Visibility::Private => "Private",
            Visibility::Open => "Open to all members",
        }))
        .when(archived, |d| d.child(style::chip().child("Archived: read-only")))
        .child(style::tag(level.as_str(), format!("You can {}", level.as_str())))
        .child(div().flex_1())
        .child(tabs)
        .when_some(channel, |d, (channel, name)| {
            d.child(
                style::button_label("project-channel", format!("#{name}"), Look::Plain, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.go(View::Channel(channel), cx))),
            )
        })
        .when(manage, |d| {
            d.child(
                button("project-archive", if archived { "Unarchive" } else { "Archive project" }, Look::Plain, true)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let op = if archived { Op::UnarchiveProject { id } } else { Op::ArchiveProject { id } };
                        this.change(op, cx);
                    })),
            )
        })
        .child(
            button("new-task", "+ New work item", Look::Primary, editable)
                .on_click(cx.listener(|this, _, _, cx| this.new_task(None, cx))),
        );

    let body = match tab {
        Tab::Board => board(shell, &snap, id, editable, cx),
        Tab::Docs => super::docs::project_tab(&snap, id, writable, cx),
        Tab::Archive => archive(shell, &snap, id, editable, cx),
        Tab::LabelsAndModules => structure(shell, &snap, id, editable, window, cx),
        Tab::Access => super::access::tab(shell, &snap, id, writable, cx),
    };
    div().size_full().flex().flex_col().child(header).child(div().flex_1().min_h(px(0.)).child(body)).into_any_element()
}

fn filter_button(shell: &Shell, which: Dropdown, text: String, active: bool, cx: &mut Context<Shell>) -> AnyElement {
    let open = shell.dropdown == Some(which);
    button(ElementId::Name(format!("filter-{which:?}").into()), "", Look::Plain, true)
        .when(active, |d| d.bg(style::selected()))
        .child(div().max_w(px(160.)).overflow_hidden().child(label(text)))
        .child(style::note(if open { "▴" } else { "▾" }))
        .on_click(cx.listener(move |this, _, _, cx| this.toggle_dropdown(which, cx)))
        .into_any_element()
}

/// The options of a filter dropdown: (element id, text, filter it sets).
fn filter_options(snap: &Snapshot, project: Uuid, which: Dropdown, current: &Filter) -> Vec<(String, String, Filter)> {
    let mut out = Vec::new();
    match which {
        Dropdown::Assignee => {
            let mut opts = vec![
                (AssigneeFilter::Anyone, "Anyone".to_string()),
                (AssigneeFilter::Me, "Me".into()),
                (AssigneeFilter::Unassigned, "Unassigned".into()),
            ];
            opts.extend(
                query::assignable(snap, project).into_iter().map(|p| (AssigneeFilter::Person(p.id), p.name.clone())),
            );
            for (i, (a, text)) in opts.into_iter().enumerate() {
                out.push((format!("opt-assignee-{i}"), text, Filter { assignee: a, ..current.clone() }));
            }
        }
        Dropdown::Label => {
            out.push(("opt-label-any".into(), "Any label".into(), Filter { label: None, ..current.clone() }));
            for l in query::labels(snap, project) {
                out.push((
                    format!("opt-label-{}", l.id),
                    l.name.clone(),
                    Filter { label: Some(l.id), ..current.clone() },
                ));
            }
        }
        Dropdown::Module => {
            out.push(("opt-module-any".into(), "Any module".into(), Filter { module: None, ..current.clone() }));
            for m in query::modules(snap, project) {
                out.push((
                    format!("opt-module-{}", m.id),
                    m.name.clone(),
                    Filter { module: Some(m.id), ..current.clone() },
                ));
            }
        }
        Dropdown::Role(_) | Dropdown::ProjectRole(_) | Dropdown::AddPerson | Dropdown::AddRole => {}
        Dropdown::Priority => {
            out.push(("opt-priority-any".into(), "Any priority".into(), Filter { priority: None, ..current.clone() }));
            for p in Priority::ALL.iter().rev() {
                out.push((
                    format!("opt-priority-{}", p.as_str()),
                    p.display().into(),
                    Filter { priority: Some(*p), ..current.clone() },
                ));
            }
        }
    }
    out
}

fn filter_bar(
    shell: &Shell,
    snap: &Snapshot,
    project: Uuid,
    f: &Filter,
    editable: bool,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let assignee = match f.assignee {
        AssigneeFilter::Anyone => "Assignee: anyone".to_string(),
        AssigneeFilter::Me => "Assignee: me".into(),
        AssigneeFilter::Unassigned => "Unassigned".into(),
        AssigneeFilter::Person(p) => snap.people.get(&p).map(|x| x.name.clone()).unwrap_or_default(),
    };
    let label_text = f.label.and_then(|l| snap.labels.get(&l)).map(|l| l.name.clone()).unwrap_or("Label".into());
    let module_text = f.module.and_then(|m| snap.modules.get(&m)).map(|m| m.name.clone()).unwrap_or("Module".into());
    let priority_text = f.priority.map(|p| p.display().to_string()).unwrap_or("Priority".into());
    let dropdown = shell.dropdown.filter(|d| d.is_filter()).map(|which| {
        let options = filter_options(snap, project, which, f);
        div()
            .id("dropdown")
            .test_support()
            .absolute()
            .top(px(36.))
            .left(px(20.))
            .w(px(240.))
            .max_h(px(320.))
            .overflow_y_scroll()
            .p_1()
            .rounded(px(8.))
            .bg(style::bg())
            .border_1()
            .border_color(style::line())
            .shadow_lg()
            .children(options.into_iter().map(|(id, text, filter)| {
                let selected = filter == *f;
                row(ElementId::Name(id.into()), selected).child(label(text)).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let filter = filter.clone();
                        this.dropdown = None;
                        this.ui.update(cx, |ui, cx| {
                            ui.set_filter(project, filter);
                            cx.notify();
                        });
                    },
                ))
            }))
    });
    div()
        .relative()
        .flex()
        .items_center()
        .gap_2()
        .px_5()
        .py_2()
        .text_size(px(13.))
        .child(filter_button(shell, Dropdown::Assignee, assignee, f.assignee != AssigneeFilter::Anyone, cx))
        .child(filter_button(shell, Dropdown::Label, label_text, f.label.is_some(), cx))
        .child(filter_button(shell, Dropdown::Module, module_text, f.module.is_some(), cx))
        .child(filter_button(shell, Dropdown::Priority, priority_text, f.priority.is_some(), cx))
        .when(!f.is_empty(), |d| {
            d.child(button("filter-clear", "Clear filters", Look::Ghost, true).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.ui.update(cx, |ui, cx| {
                        ui.set_filter(project, Filter::default());
                        cx.notify();
                    })
                },
            )))
        })
        .child(style::note(if editable { "Drag cards between lanes." } else { "View only: cards can't be dragged." }))
        .when_some(dropdown, |d, dd| d.child(dd))
        .into_any_element()
}

fn card(
    snap: &Snapshot,
    t: &TaskRecord,
    today: chrono::NaiveDate,
    editable: bool,
    lane: Uuid,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let id = t.id;
    let overdue = query::is_overdue(snap, t, today);
    let (pri, pri_color) = style::priority_mark(t.priority);
    let shell = cx.entity();
    let labels: Vec<AnyElement> = t
        .label_ids
        .iter()
        .filter_map(|l| snap.labels.get(l))
        .map(|l| {
            style::chip()
                .child(div().size(px(7.)).rounded_full().bg(style::named(&l.color)))
                .child(label(l.name.clone()))
                .into_any_element()
        })
        .collect();
    let el = div()
        .id(ElementId::Name(format!("card-{id}").into()))
        .test_support()
        .p_2()
        .flex()
        .flex_col()
        .gap_1()
        .rounded(px(8.))
        .border_1()
        .border_color(style::line())
        .bg(style::bg())
        .cursor_pointer()
        .hover(|s| s.border_color(style::faint()))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(style::kind_mark(t.kind))
                .child(div().flex_1().text_size(px(11.)).text_color(style::faint()).child(query::task_ref(snap, t)))
                .when_some(t.assignee_id.and_then(|a| snap.people.get(&a)), |d, p| d.child(style::avatar(p, 20.))),
        )
        .child(div().text_size(px(13.)).overflow_hidden().child(label(t.title.clone())))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .when(t.priority != Priority::NoPriority, |d| d.child(style::chip().text_color(pri_color).child(pri)))
                .children(labels)
                .when_some(t.due_date, |d, due| {
                    d.child(style::chip().when(overdue, |c| c.text_color(style::red())).child(style::short_date(due)))
                })
                .when(!t.notes.is_empty(), |d| d.child(style::chip().child("notes"))),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.open(Overlay::Task(id), cx)));
    if !editable {
        return el.into_any_element();
    }
    el.on_drag(DraggedCard { id, title: t.title.clone() }, |d, _, _, cx| cx.new(|_| DragPreview(d.title.clone())))
        .on_drag_move(move |e: &DragMoveEvent<DraggedCard>, _, cx| {
            if !e.bounds.contains(&e.event.position) {
                return;
            }
            let dragged = e.drag(cx).id;
            if dragged == id {
                return;
            }
            let below = e.event.position.y >= e.bounds.center().y;
            shell.update(cx, |sh, cx| {
                let snap = sh.ui.read(cx).store.shown().cloned();
                let filter = sh.ui.read(cx).filter(snap.as_ref().map(|s| s.tasks[&id].project_id).unwrap_or_default());
                if let Some(snap) = snap {
                    sh.drag_hint = Some(anchors(&snap, lane, &filter, dragged, id, below));
                }
            });
        })
        .into_any_element()
}

/// The anchors for dropping `dragged` before or after `target` in `lane`, among the cards shown.
pub fn anchors(
    snap: &Snapshot,
    lane: Uuid,
    filter: &Filter,
    dragged: Uuid,
    target: Uuid,
    below: bool,
) -> (Uuid, Option<Uuid>, Option<Uuid>) {
    let project = snap.lanes.get(&lane).map(|l| l.project_id).unwrap_or_default();
    let board = query::board(snap, project, filter, None);
    let cards: Vec<Uuid> = board
        .iter()
        .find(|l| l.lane.id == lane)
        .map(|l| l.cards.iter().map(|c| c.id).filter(|c| *c != dragged).collect())
        .unwrap_or_default();
    let Some(i) = cards.iter().position(|c| *c == target) else { return (lane, None, None) };
    if below {
        (lane, Some(cards[i]), cards.get(i + 1).copied())
    } else {
        (lane, i.checked_sub(1).map(|j| cards[j]), Some(cards[i]))
    }
}

fn board(shell: &mut Shell, snap: &Snapshot, project: Uuid, editable: bool, cx: &mut Context<Shell>) -> AnyElement {
    let today = shell.today(cx);
    let filter = shell.ui.read(cx).filter(project);
    let bar = filter_bar(shell, snap, project, &filter, editable, cx);
    let lanes = query::board(snap, project, &filter, None);
    let lane_views: Vec<AnyElement> = lanes
        .iter()
        .map(|lv| {
            let lane = lv.lane.id;
            let cards: Vec<AnyElement> = lv.cards.iter().map(|t| card(snap, t, today, editable, lane, cx)).collect();
            div()
                .id(ElementId::Name(format!("lane-{lane}").into()))
                .test_support()
                .w(px(272.))
                .flex_none()
                .h_full()
                .flex()
                .flex_col()
                .gap_2()
                .p_2()
                .rounded(px(10.))
                .bg(style::panel())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_1()
                        .child(
                            div()
                                .min_w(px(0.))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_size(px(13.))
                                .child(label(lv.lane.name.clone())),
                        )
                        .when(lv.lane.name.trim() != lv.lane.status.display(), |d| {
                            d.child(style::note(lv.lane.status.display()))
                        })
                        .child(div().flex_1())
                        .child(style::count(lv.total)),
                )
                .when(editable, |d| {
                    d.on_drop(cx.listener(move |this, dragged: &DraggedCard, _, cx| this.drop_card(lane, dragged, cx)))
                        .drag_over::<DraggedCard>(|s, _, _, _| s.bg(style::selected()))
                })
                .child(
                    div()
                        .id(ElementId::Name(format!("lane-cards-{lane}").into()))
                        .test_support()
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(cards),
                )
                .when(editable, |d| {
                    d.child(
                        button(ElementId::Name(format!("add-{lane}").into()), "+ Add work item", Look::Ghost, true)
                            .on_click(cx.listener(move |this, _, _, cx| this.new_task(Some(lane), cx))),
                    )
                })
                .into_any_element()
        })
        .collect();
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(bar)
        .child(
            div()
                .id("board")
                .test_support()
                .flex_1()
                .min_h(px(0.))
                .overflow_x_scroll()
                .flex()
                .gap_3()
                .px_5()
                .pb_4()
                .children(lane_views),
        )
        .into_any_element()
}

impl Shell {
    /// A card was dropped on `lane`: move it after or before the card the pointer was on, or to
    /// the bottom when dropped on the lane's empty space.
    pub fn drop_card(&mut self, lane: Uuid, dragged: &DraggedCard, cx: &mut Context<Self>) {
        let hint = self.drag_hint.take();
        let Some(snap) = self.ui.read(cx).store.shown().cloned() else { return };
        let (after, before) = match hint {
            Some((l, after, before)) if l == lane => (after, before),
            _ => {
                let project = snap.lanes.get(&lane).map(|l| l.project_id).unwrap_or_default();
                let filter = self.ui.read(cx).filter(project);
                let last = query::board(&snap, project, &filter, None)
                    .into_iter()
                    .find(|l| l.lane.id == lane)
                    .and_then(|l| l.cards.iter().rev().find(|c| c.id != dragged.id).map(|c| c.id));
                (last, None)
            }
        };
        self.change(Op::MoveTask { id: dragged.id, lane_id: lane, after, before }, cx);
    }
}

fn archive(shell: &mut Shell, snap: &Snapshot, project: Uuid, editable: bool, cx: &mut Context<Shell>) -> AnyElement {
    let today = shell.today(cx);
    let rows: Vec<AnyElement> = query::archived_tasks(snap, project)
        .into_iter()
        .map(|t| {
            let id = t.id;
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w(px(0.)).child(task_row(snap, t, today, "archived", cx)))
                .when(editable, |d| {
                    d.child(
                        button(ElementId::Name(format!("restore-{id}").into()), "Restore", Look::Plain, true).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.change(Op::RestoreTask { id }, cx);
                            }),
                        ),
                    )
                })
                .into_any_element()
        })
        .collect();
    div()
        .id("archive")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .flex()
        .flex_col()
        .gap_1()
        .child(style::note("Archived work items are hidden from the board and from search. Restoring puts one back in its lane, with its history."))
        .when(rows.is_empty(), |d| d.child(style::note("Nothing archived.").py_3()))
        .children(rows)
        .into_any_element()
}

fn structure(
    shell: &mut Shell,
    snap: &Snapshot,
    project: Uuid,
    editable: bool,
    window: &mut Window,
    cx: &mut Context<Shell>,
) -> AnyElement {
    if shell.structure.as_ref().is_none_or(|s| s.project != project) {
        shell.structure = Some(StructureInputs {
            project,
            label: cx.new(|cx| InputState::new(window, cx).placeholder("New label")),
            module: cx.new(|cx| InputState::new(window, cx).placeholder("New module")),
            rename: None,
        });
    }
    let inputs = shell.structure.as_ref().expect("made above");
    let (label_in, module_in) = (inputs.label.clone(), inputs.module.clone());
    let rename = inputs.rename.clone();

    let name_or_field = |id: Uuid, name: String| -> AnyElement {
        match &rename {
            Some((r, input)) if *r == id => div().flex_1().child(field(input)).into_any_element(),
            _ => div().flex_1().min_w(px(0.)).child(label(name)).into_any_element(),
        }
    };
    let labels: Vec<AnyElement> = query::labels(snap, project)
        .into_iter()
        .map(|l| {
            let (id, name, color) = (l.id, l.name.clone(), l.color.clone());
            let renaming = rename.as_ref().is_some_and(|(r, _)| *r == id);
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_h(px(32.))
                .child(
                    div()
                        .id(ElementId::Name(format!("label-color-{id}").into()))
                        .test_support()
                        .size(px(12.))
                        .rounded_full()
                        .bg(style::named(&color))
                        .when(editable, |d| {
                            let (name, color) = (name.clone(), color.clone());
                            d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                                let i = style::LABEL_COLORS.iter().position(|c| *c == color).map_or(0, |i| i + 1);
                                let next = style::LABEL_COLORS[i % style::LABEL_COLORS.len()].to_string();
                                this.change(Op::UpdateLabel { id, name: name.clone(), color: next }, cx);
                            }))
                        }),
                )
                .child(name_or_field(id, name.clone()))
                .when(editable, |d| d.child(rename_buttons(id, renaming, Kind::Label(color.clone()), cx)))
                .into_any_element()
        })
        .collect();
    let modules: Vec<AnyElement> = query::modules(snap, project)
        .into_iter()
        .map(|m| {
            let (id, name, description) = (m.id, m.name.clone(), m.description.clone());
            let renaming = rename.as_ref().is_some_and(|(r, _)| *r == id);
            let open = snap.tasks.values().filter(|t| t.module_id == Some(id) && query::is_open(snap, t)).count();
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_h(px(32.))
                .child(name_or_field(id, name))
                .child(style::note(format!("{open} open")))
                .when(editable, |d| d.child(rename_buttons(id, renaming, Kind::Module(description), cx)))
                .into_any_element()
        })
        .collect();
    let add_row = |which: &'static str, input: Entity<InputState>, cx: &mut Context<Shell>| {
        div().flex().gap_2().items_center().child(div().flex_1().child(field(&input))).child(
            button(ElementId::Name(format!("add-{which}").into()), "Add", Look::Plain, true).on_click(cx.listener(
                move |this, _, window, cx| {
                    let name = input.read(cx).value().trim().to_string();
                    if name.is_empty() {
                        return;
                    }
                    let id = Uuid::new_v4();
                    let op = if which == "label" {
                        let n = query::labels(this.ui.read(cx).store.shown().expect("loaded"), project).len();
                        Op::CreateLabel {
                            id,
                            project_id: project,
                            name,
                            color: style::LABEL_COLORS[n % style::LABEL_COLORS.len()].into(),
                        }
                    } else {
                        Op::CreateModule { id, project_id: project, name, description: String::new() }
                    };
                    if this.change(op, cx) {
                        input.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                },
            )),
        )
    };
    let column = |title: &'static str, note: &'static str, items: Vec<AnyElement>| {
        div()
            .flex_1()
            .min_w(px(280.))
            .p_4()
            .rounded(px(10.))
            .border_1()
            .border_color(style::line())
            .flex()
            .flex_col()
            .gap_1()
            .child(style::heading(title))
            .child(style::note(note))
            .when(items.is_empty(), |d| d.child(style::note("None yet.").py_2()))
            .children(items)
    };
    let mut left = column("Labels", "Click a label's dot to change its color.", labels);
    let mut right = column("Modules", "Group work items into modules; each item has at most one.", modules);
    if editable {
        left = left.child(add_row("label", label_in, cx));
        right = right.child(add_row("module", module_in, cx));
    }
    div()
        .id("structure")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .flex()
        .flex_wrap()
        .gap_4()
        .child(left)
        .child(right)
        .into_any_element()
}

#[derive(Clone)]
enum Kind {
    Label(String),
    Module(String),
}

fn rename_buttons(id: Uuid, renaming: bool, kind: Kind, cx: &mut Context<Shell>) -> AnyElement {
    if renaming {
        let kind2 = kind.clone();
        return div()
            .flex()
            .gap_1()
            .child(button(ElementId::Name(format!("rename-save-{id}").into()), "Save", Look::Primary, true).on_click(
                cx.listener(move |this, _, _, cx| {
                    let Some((_, input)) = this.structure.as_mut().and_then(|s| s.rename.take()) else { return };
                    let name = input.read(cx).value().trim().to_string();
                    if name.is_empty() {
                        return;
                    }
                    let op = match &kind2 {
                        Kind::Label(color) => Op::UpdateLabel { id, name, color: color.clone() },
                        Kind::Module(description) => Op::UpdateModule { id, name, description: description.clone() },
                    };
                    this.change(op, cx);
                }),
            ))
            .child(button(ElementId::Name(format!("rename-cancel-{id}").into()), "Cancel", Look::Ghost, true).on_click(
                cx.listener(move |this, _, _, cx| {
                    if let Some(s) = this.structure.as_mut() {
                        s.rename = None;
                    }
                    cx.notify();
                }),
            ))
            .into_any_element();
    }
    div()
        .flex()
        .gap_1()
        .child(button(ElementId::Name(format!("rename-{id}").into()), "Rename", Look::Ghost, true).on_click(
            cx.listener(move |this, _, window, cx| {
                let Some(snap) = this.ui.read(cx).store.shown() else { return };
                let current = snap
                    .labels
                    .get(&id)
                    .map(|l| l.name.clone())
                    .or_else(|| snap.modules.get(&id).map(|m| m.name.clone()))
                    .unwrap_or_default();
                let input = cx.new(|cx| InputState::new(window, cx).default_value(current));
                input.update(cx, |s, cx| s.focus(window, cx));
                if let Some(s) = this.structure.as_mut() {
                    s.rename = Some((id, input));
                }
                cx.notify();
            }),
        ))
        .child(button(ElementId::Name(format!("delete-{id}").into()), "Delete", Look::Danger, true).on_click(
            cx.listener(move |this, _, _, cx| {
                let op = match kind {
                    Kind::Label(_) => Op::DeleteLabel { id },
                    Kind::Module(_) => Op::DeleteModule { id },
                };
                this.change(op, cx);
            }),
        ))
        .into_any_element()
}
