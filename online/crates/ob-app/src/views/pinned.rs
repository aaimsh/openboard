//! Pinned: the person's pins, by project in the workspace's order (the Mac app keeps them per
//! project, in each project's sidebar page). A pin dragged among its project's pins moves there;
//! Unpin removes one.
use chrono::NaiveDate;
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder as _, px,
};
use ob_client::ops::Op;
use ob_client::query::{self, Filter, Pinned};
use ob_shared::records::{ModuleRecord, PinRecord, ProjectRecord, Snapshot};
use uuid::Uuid;

use super::content::{page, task_row};
use super::look;
use super::reorder::{self, DraggedRow, Hint, List};
use super::shell::Shell;
use super::style::{self, Look, button, row};
use crate::state::nav::{Tab, View};
use crate::text::label;

pub fn view(shell: &mut Shell, snap: &Snapshot, today: NaiveDate, cx: &mut Context<Shell>) -> AnyElement {
    let ui = shell.ui.read(cx);
    let writable = ui.store.writable();
    let groups = query::pinned_by_project(snap);
    let themes: Vec<_> = groups.iter().map(|(p, _)| ui.theme_of(p)).collect();
    let mut body: Vec<AnyElement> = Vec::new();
    if groups.is_empty() {
        body.push(
            div()
                .id("pinned-empty")
                .test_support()
                .p_5()
                .rounded(px(10.))
                .border_1()
                .border_color(style::line())
                .text_color(style::mute())
                .child("Nothing pinned. Open a work item and choose Pin, or pin a module from Labels and modules.")
                .into_any_element(),
        );
    }
    let any = !groups.is_empty();
    let rows = Rows { today, writable, hint: shell.reorder };
    for ((project, pins), theme) in groups.into_iter().zip(themes) {
        body.push(group(snap, project, &theme, pins, rows, cx));
    }
    if any && writable {
        body.push(style::note("Drag a pin to change its place among its project's pins.").pt_2().into_any_element());
    }
    page("Pinned", Some("Pins are yours alone. Anyone who can view a project can pin from it."), body)
}

/// What every pin's row needs: the day, whether changes can be sent, and where a pin being dragged
/// would land.
#[derive(Clone, Copy)]
struct Rows {
    today: NaiveDate,
    writable: bool,
    hint: Option<Hint>,
}

/// One project's pins under its name; the drop target for them.
fn group(
    snap: &Snapshot,
    project: &ProjectRecord,
    theme: &ob_shared::records::Theme,
    pins: Vec<(&PinRecord, Pinned<'_>)>,
    rows: Rows,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let id = project.id;
    let list = List::Pins(id);
    let ids: Vec<Uuid> = pins.iter().map(|(p, _)| p.id).collect();
    let header = row(ElementId::Name(format!("pinned-open-{id}").into()), false)
        .child(look::glyph(project, theme, 18.))
        .child(
            div().flex_1().min_w(px(0.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(label(project.name.clone())),
        )
        .when(project.archived_at.is_some(), |d| d.child(style::note("archived")))
        .on_click(cx.listener(move |this, _, _, cx| this.go(View::Project { id, tab: Tab::Board }, cx)));
    let pin_rows: Vec<AnyElement> =
        pins.into_iter().map(|(pin, item)| pin_row(snap, pin, item, (list, &ids), rows, cx)).collect();
    div()
        .id(ElementId::Name(format!("pinned-project-{id}").into()))
        .test_support()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p_1()
        .mt_2()
        .rounded(px(8.))
        .child(header)
        .children(pin_rows)
        .on_drop(cx.listener(move |this, dragged: &DraggedRow, _, cx| this.drop_row(list, dragged, cx)))
        .can_drop(move |dragged, _, _| dragged.downcast_ref::<DraggedRow>().is_some_and(|d| d.list == list))
        .drag_over::<DraggedRow>(move |s, d, _, _| if d.list == list { s.bg(style::selected()) } else { s })
        .into_any_element()
}

/// A pin's row; `(list, ids)` are its project's pins, in their order.
fn pin_row(
    snap: &Snapshot,
    pin: &PinRecord,
    item: Pinned<'_>,
    (list, ids): (List, &[Uuid]),
    Rows { today, writable, hint }: Rows,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let id = pin.id;
    let (inner, title) = match item {
        Pinned::Task(t) => (task_row(snap, t, today, "pinned-task", cx), t.title.clone()),
        Pinned::Module(m) => (module_row(m, cx), m.name.clone()),
    };
    let shell = cx.entity();
    div()
        .id(ElementId::Name(format!("pin-{id}").into()))
        .test_support()
        .relative()
        .children(reorder::marker(hint, list, id, cx))
        .flex()
        .items_center()
        .gap_1()
        .pl(px(18.))
        .child(div().flex_1().min_w(px(0.)).child(inner))
        .child(button(ElementId::Name(format!("unpin-{id}").into()), "Unpin", Look::Ghost, writable).on_click(
            cx.listener(move |this, _, _, cx| {
                this.change(Op::Unpin { pin_id: id }, cx);
            }),
        ))
        .when(writable, |d| {
            d.on_drag(DraggedRow { list, id, title }, reorder::preview).on_drag_move(reorder::tracker(
                list,
                ids.to_vec(),
                id,
                shell,
            ))
        })
        .into_any_element()
}

/// A pinned module: its project's board, filtered by it (as the Mac app's sidebar row does).
fn module_row(m: &ModuleRecord, cx: &mut Context<Shell>) -> AnyElement {
    let (id, project) = (m.id, m.project_id);
    row(ElementId::Name(format!("pinned-module-{id}").into()), false)
        .child(style::chip().child("Module"))
        .child(div().flex_1().min_w(px(0.)).child(label(m.name.clone())))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.ui.update(cx, |ui, cx| {
                ui.set_filter(project, Filter { module: Some(id), ..Filter::default() });
                cx.notify();
            });
            this.go(View::Project { id: project, tab: Tab::Board }, cx);
        }))
        .into_any_element()
}
