//! Manage Projects (the Mac app's sheet, ⌥⌘P): every project the person can see, the active ones
//! first. Anyone but a guest drags the active ones into a new order, which is the workspace's;
//! each project's managers archive, restore and delete it (after asking).
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder as _, px, svg,
};
use ob_client::ops::Op;
use ob_client::query;
use ob_shared::access::Level;
use ob_shared::model::WorkspaceRole;
use ob_shared::records::{ProjectRecord, Snapshot};
use uuid::Uuid;

use super::look;
use super::reorder::{self, DraggedRow, Hint, List};
use super::shell::{Shell, sheet_frame};
use super::style::{self, Look, button};
use crate::icons;
use crate::text::label;

/// `hint` is where a project being dragged would land.
pub fn sheet(snap: &Snapshot, hint: Option<Hint>, writable: bool, cx: &mut Context<Shell>) -> AnyElement {
    let (active, archived) = query::projects(snap);
    let movable = writable && query::my_role(snap) != Some(WorkspaceRole::Guest);
    let ids: Vec<Uuid> = active.iter().map(|p| p.id).collect();
    let active_rows: Vec<AnyElement> =
        active.iter().map(|p| project_row(snap, p, movable.then_some(&ids), hint, writable, cx)).collect();
    let archived_rows: Vec<AnyElement> =
        archived.iter().map(|p| project_row(snap, p, None, None, writable, cx)).collect();
    let list = List::Projects;
    let active_part = div()
        .id("manage-active")
        .test_support()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p_1()
        .rounded(px(8.))
        .when(active_rows.is_empty(), |d| d.child(style::note("No projects.").p_1()))
        .children(active_rows)
        .on_drop(cx.listener(move |this, dragged: &DraggedRow, _, cx| this.drop_row(list, dragged, cx)))
        .can_drop(move |dragged, _, _| dragged.downcast_ref::<DraggedRow>().is_some_and(|d| d.list == list))
        .drag_over::<DraggedRow>(move |s, d, _, _| if d.list == list { s.bg(style::selected()) } else { s });
    let archived_part = div()
        .id("manage-archived")
        .test_support()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p_1()
        .when(archived_rows.is_empty(), |d| {
            d.child(
                div()
                    .id("manage-archived-empty")
                    .test_support()
                    .p_1()
                    .text_size(px(12.))
                    .text_color(style::mute())
                    .child("Archived projects show here. They are read-only until a manager restores them."),
            )
        })
        .children(archived_rows);
    sheet_frame(480.)
        .id("manage-projects")
        .test_support()
        .child(div().text_size(px(16.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Manage Projects"))
        .child(
            div()
                .id("manage-list")
                .max_h(px(440.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_2()
                .child(style::heading("Active"))
                .child(active_part)
                .child(style::heading("Archived"))
                .child(archived_part),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(div().flex_1().min_w(px(0.)).child(style::note(if movable {
                    "Drag projects to change their order. The order is the workspace's: everyone sees it."
                } else {
                    "Guests can't change the order of projects."
                })))
                .child(
                    button("manage-done", "Done", Look::Primary, true)
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                ),
        )
        .into_any_element()
}

/// A project's row: icon, name and key, and for its managers Archive or Restore and Delete.
/// `order` is the active projects' order when this one can be dragged.
fn project_row(
    snap: &Snapshot,
    p: &ProjectRecord,
    order: Option<&Vec<Uuid>>,
    hint: Option<Hint>,
    writable: bool,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let id = p.id;
    let archived = p.archived_at.is_some();
    let manager = query::level(snap, id) >= Level::Manage;
    let shell = cx.entity();
    div()
        .id(ElementId::Name(format!("manage-project-{id}").into()))
        .test_support()
        .relative()
        .children(reorder::marker(hint, List::Projects, id, cx))
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(px(6.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .items_center()
                .gap_2()
                // Archived ones show faded, as in the sidebar.
                .when(archived, |d| d.opacity(0.6))
                .child(look::glyph(p, &p.theme, 22.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .child(label(p.name.clone()))
                        .child(div().text_size(px(11.)).text_color(style::faint()).child(label(p.key.clone()))),
                ),
        )
        .when(manager, |d| {
            let (key, text, op) = if archived {
                ("manage-restore", "Restore", Op::UnarchiveProject { id })
            } else {
                ("manage-archive", "Archive", Op::ArchiveProject { id })
            };
            d.child(button(ElementId::Name(format!("{key}-{id}").into()), text, Look::Plain, writable).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.change(op.clone(), cx);
                }),
            ))
            .child(
                button(ElementId::Name(format!("manage-delete-{id}").into()), "", Look::Plain, writable)
                    .w(px(28.))
                    .px_0()
                    .child(svg().path(icons::ui::TRASH).size(px(14.)).text_color(style::red()))
                    .on_click(cx.listener(move |this, _, _, cx| this.ask_delete_project(id, true, cx))),
            )
        })
        .when_some(order, |d, ids| {
            d.cursor_grab()
                .hover(|s| s.bg(style::hover()))
                .on_drag(DraggedRow { list: List::Projects, id, title: p.name.clone() }, reorder::preview)
                .on_drag_move(reorder::tracker(List::Projects, ids.clone(), id, shell))
        })
        .into_any_element()
}

/// "Delete …?", asked before a project goes, with everything in it, for everyone.
pub fn delete_dialog(
    snap: &Snapshot,
    id: Uuid,
    from_manage: bool,
    writable: bool,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let name = snap.projects.get(&id).map(|p| p.name.clone()).unwrap_or_default();
    sheet_frame(440.)
        .id("delete-project")
        .test_support()
        .child(
            div()
                .text_size(px(16.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(label(format!("Delete “{name}”?"))),
        )
        .child(div().id("delete-project-note").test_support().text_size(px(13.)).child(
            "Its lanes, labels, modules, work items, pages and channel are deleted too, for everyone. You can't undo this. Archive it instead to keep it, read-only.",
        ))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    button("delete-project-cancel", "Cancel", Look::Ghost, true)
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                )
                .child(button("delete-project-confirm", "Delete Project", Look::Danger, writable).on_click(
                    cx.listener(move |this, _, window, cx| this.delete_project(id, from_manage, window, cx)),
                )),
        )
        .into_any_element()
}
