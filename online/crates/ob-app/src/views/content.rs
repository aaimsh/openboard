//! Home, Assigned to me, Pinned and Not found, and the task row they share.
use chrono::Timelike;
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder as _, px,
};
use ob_client::query::{self, Pinned};
use ob_shared::model::WorkspaceRole;
use ob_shared::records::{Snapshot, TaskRecord};
use uuid::Uuid;

use super::shell::Shell;
use super::style::{self, row};
use crate::state::nav::{Tab, View};
use crate::state::overlay::Overlay;
use crate::text::label;

/// One work item as a row: type, id, title, project key, due date, assignee.
pub fn task_row(
    snap: &Snapshot,
    t: &TaskRecord,
    today: chrono::NaiveDate,
    prefix: &str,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let id = t.id;
    let project = snap.projects.get(&t.project_id);
    let overdue = query::is_overdue(snap, t, today);
    row(ElementId::Name(format!("{prefix}-{id}").into()), false)
        .child(style::kind_mark(t.kind))
        .child(div().flex_none().text_size(px(12.)).text_color(style::faint()).child(query::task_ref(snap, t)))
        // The title takes its own width, so an Arabic title stays next to its id.
        .child(div().flex_shrink(1.).min_w(px(0.)).overflow_hidden().child(label(t.title.clone())))
        .child(div().flex_1())
        .when_some(project, |d, p| d.child(style::chip().child(label(p.key.clone()))))
        .when_some(t.due_date, |d, due| {
            d.child(style::chip().when(overdue, |c| c.text_color(style::red())).child(style::short_date(due)))
        })
        .when_some(t.assignee_id.and_then(|a| snap.people.get(&a)), |d, p| d.child(style::avatar(p, 20.)))
        .on_click(cx.listener(move |this, _, _, cx| this.open(Overlay::Task(id), cx)))
        .into_any_element()
}

fn page(title: &'static str, subtitle: Option<&'static str>, body: Vec<AnyElement>) -> AnyElement {
    div()
        .id("page")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_3()
                .px_5()
                .pt_4()
                .pb_2()
                .child(div().text_size(px(20.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(title))
                .when_some(subtitle, |d, s| d.child(style::note(s))),
        )
        .child(div().px_5().pb_5().flex().flex_col().gap(px(2.)).children(body))
        .into_any_element()
}

fn empty(text: &'static str) -> AnyElement {
    div()
        .p_5()
        .rounded(px(10.))
        .border_1()
        .border_color(style::line())
        .text_color(style::mute())
        .child(text)
        .into_any_element()
}

pub fn view(shell: &mut Shell, view: View, cx: &mut Context<Shell>) -> AnyElement {
    let today = shell.today(cx);
    let snap = shell.ui.read(cx).store.shown().expect("loaded").clone();
    match view {
        View::Home => home(&snap, today, cx),
        View::Assigned => {
            let rows: Vec<AnyElement> =
                query::assigned_to_me(&snap).into_iter().map(|t| task_row(&snap, t, today, "row", cx)).collect();
            let body = if rows.is_empty() { vec![empty("Nothing is assigned to you.")] } else { rows };
            page("Assigned to me", Some("Open work in projects you can see."), body)
        }
        View::Pinned => {
            let mut rows = Vec::new();
            for (_, item) in query::pinned(&snap) {
                match item {
                    Pinned::Task(t) => rows.push(task_row(&snap, t, today, "row", cx)),
                    Pinned::Module(m) => {
                        let project = m.project_id;
                        rows.push(
                            row(ElementId::Name(format!("pin-module-{}", m.id).into()), false)
                                .child(style::note("Module"))
                                .child(div().flex_1().min_w(px(0.)).child(label(m.name.clone())))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.go(View::Project { id: project, tab: Tab::LabelsAndModules }, cx)
                                }))
                                .into_any_element(),
                        )
                    }
                }
            }
            let body =
                if rows.is_empty() { vec![empty("Nothing pinned. Open a work item and choose Pin.")] } else { rows };
            page("Pinned", Some("Pins are yours alone. Anyone who can view a project can pin from it."), body)
        }
        // Projects and the people screens are drawn by their own modules.
        View::NotFound
        | View::Project { .. }
        | View::Members
        | View::Invites
        | View::Audit
        | View::Account
        | View::Settings
        | View::Channel(_)
        | View::Doc(_) => page(
            "Not found",
            None,
            vec![
                empty(
                    "This doesn't exist, or you don't have access. The server answers the same way in both cases, so hidden projects, channels and pages can't be discovered by guessing links.",
                ),
                style::button("go-home", "Go to Home", style::Look::Plain, true)
                    .mt_3()
                    .on_click(cx.listener(|this, _, _, cx| this.go(View::Home, cx)))
                    .into_any_element(),
            ],
        ),
    }
}

fn card(
    id: &'static str,
    title: &'static str,
    n: usize,
    rows: Vec<AnyElement>,
    empty_text: &'static str,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .flex_1()
        .min_w(px(280.))
        .p_3()
        .rounded(px(10.))
        .border_1()
        .border_color(style::line())
        .bg(style::panel())
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().flex().gap_2().items_center().child(style::heading(title)).child(style::count(n)))
        .when(rows.is_empty(), |d| d.child(style::note(empty_text).py_1()))
        .children(rows)
        .into_any_element()
}

fn home(snap: &Snapshot, today: chrono::NaiveDate, cx: &mut Context<Shell>) -> AnyElement {
    let h = query::home(snap, today);
    let me = query::me(snap);
    let first = me.map(|p| p.name.split_whitespace().next().unwrap_or_default().to_string()).unwrap_or_default();
    let hour = chrono::Local::now().hour();
    let greeting = if hour < 12 {
        "Good morning,"
    } else if hour < 18 {
        "Good afternoon,"
    } else {
        "Good evening,"
    };
    let rows = |list: &[&TaskRecord], prefix: &str, cx: &mut Context<Shell>| -> Vec<AnyElement> {
        list.iter().take(8).map(|t| task_row(snap, t, today, prefix, cx)).collect()
    };
    let assigned = rows(&h.assigned, "home-assigned", cx);
    let overdue = rows(&h.overdue, "home-overdue", cx);
    let week = rows(&h.due_this_week, "home-week", cx);
    let doing = rows(&h.in_progress, "home-doing", cx);
    let projects: Vec<AnyElement> = h
        .projects
        .iter()
        .map(|p| {
            let id: Uuid = p.project.id;
            div()
                .id(ElementId::Name(format!("home-project-{id}").into()))
                .test_support()
                .w(px(280.))
                .p_3()
                .rounded(px(10.))
                .border_1()
                .border_color(style::line())
                .cursor_pointer()
                .hover(|s| s.bg(style::hover()))
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(style::project_glyph(&p.project.key, &p.project.color, 22.))
                        .child(div().flex_1().min_w(px(0.)).child(label(p.project.name.clone())))
                        .child(style::role_chip(p.level.as_str())),
                )
                .child(
                    div().h(px(6.)).rounded_full().bg(style::line()).child(
                        div()
                            .h_full()
                            .rounded_full()
                            .w(gpui_kit::relative(p.percent as f32 / 100.))
                            .bg(style::named(&p.project.color)),
                    ),
                )
                .child(
                    div()
                        .flex()
                        .text_size(px(12.))
                        .text_color(style::mute())
                        .child(div().flex_1().child(format!("{} open", p.open)))
                        .child(format!("{}%", p.percent)),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.go(View::Project { id, tab: Tab::Board }, cx)))
                .into_any_element()
        })
        .collect();
    let guest = query::my_role(snap) == Some(WorkspaceRole::Guest);
    div()
        .id("home")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_baseline()
                .gap_2()
                .text_size(px(28.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(greeting)
                .child(label(first)),
        )
        .child(style::note(format!(
            "{}{}",
            today.format("%A, %B %-d, %Y"),
            if guest { " · You are a guest: you see only the projects you were added to." } else { "" }
        )))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(card(
                    "home-card-assigned",
                    "Assigned to me",
                    h.assigned.len(),
                    assigned,
                    "Nothing assigned to you.",
                ))
                .child(card("home-card-overdue", "Overdue", h.overdue.len(), overdue, "Nothing overdue."))
                .child(card("home-card-week", "Due this week", h.due_this_week.len(), week, "Nothing due this week."))
                .child(card("home-card-doing", "In progress", h.in_progress.len(), doing, "Nothing in progress.")),
        )
        .child(style::heading("Projects").mt_3())
        .child(div().flex().flex_wrap().gap_3().children(projects))
        .into_any_element()
}
