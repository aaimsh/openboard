//! A project's Overview: the Mac app's (its description; Open, In progress, Overdue and Done;
//! Progress by status; Due soon; Recently completed; each label's and module's done of total),
//! with the prototype's Per lane and Open work per person. A label or module opens the board
//! filtered by it.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px, relative, svg,
};
use ob_client::query::{self, Filter};
use ob_shared::model::TaskStatus;
use ob_shared::records::{ProjectRecord, Snapshot};
use uuid::Uuid;

use super::content::task_row;
use super::look;
use super::shell::Shell;
use super::style::{self, Look, button, hex};
use crate::icons::ui;
use crate::state::nav::{Tab, View};
use crate::text::{label, wrapped};

fn status_color(s: TaskStatus) -> Hsla {
    match s {
        TaskStatus::Backlog => hex(0x868e96).opacity(0.5),
        TaskStatus::Todo => hex(0x868e96),
        TaskStatus::Doing => style::warn(),
        TaskStatus::Done => style::ok(),
    }
}

fn status_title(s: TaskStatus) -> &'static str {
    match s {
        TaskStatus::Backlog => "Backlog",
        TaskStatus::Todo => "To do",
        TaskStatus::Doing => "In progress",
        TaskStatus::Done => "Done",
    }
}

fn icon(path: &'static str, color: Hsla) -> impl IntoElement {
    svg().path(path).size(px(15.)).flex_none().text_color(color)
}

/// A titled card, like the Mac app's.
fn card(
    id: &'static str,
    title: &'static str,
    symbol: &'static str,
) -> gpui_kit::base::ObservedElement<gpui_kit::Stateful<gpui_kit::Div>> {
    div()
        .id(id)
        .test_support()
        .flex_1()
        .min_w(px(300.))
        .p_4()
        .rounded(px(14.))
        .border_1()
        .border_color(style::line())
        .bg(style::panel())
        .flex()
        .flex_col()
        .gap_3()
        .child(div().flex().items_center().gap_2().child(icon(symbol, style::mute())).child(style::heading(title)))
}

/// A number with its name: Open, In progress, Overdue, Done.
fn stat(id: &'static str, title: &'static str, symbol: &'static str, tint: Hsla, n: usize) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .flex_1()
        .min_w(px(140.))
        .p(px(14.))
        .rounded(px(14.))
        .border_1()
        .border_color(style::line())
        .bg(style::panel())
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .text_size(px(12.))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(tint)
                .child(icon(symbol, tint))
                .child(title),
        )
        .child(
            div()
                .id(ElementId::Name(format!("{id}-{n}").into()))
                .test_support()
                .text_size(px(26.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(n.to_string()),
        )
        .into_any_element()
}

/// A thin bar, filled by `fraction` in `color`.
fn bar(fraction: f32, color: Hsla) -> impl IntoElement {
    div()
        .h(px(6.))
        .rounded_full()
        .bg(style::line())
        .child(div().h_full().rounded_full().w(relative(fraction.clamp(0., 1.))).bg(color))
}

/// A label's or module's row: name, done of all, its bar; it opens the board filtered by it.
/// A module's Pin or Unpin on its Overview row: the module, whether it is pinned, and whether the
/// connection lets it change.
type PinButton = (Uuid, bool, bool);

fn progress_row(
    id: String,
    dot: Option<Hsla>,
    name: String,
    (done, total): (usize, usize),
    (project, filter): (Uuid, Filter),
    pin: Option<PinButton>,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let fraction = if total == 0 { 0. } else { done as f32 / total as f32 };
    div()
        .id(ElementId::Name(id.into()))
        .test_support()
        .flex()
        .flex_col()
        .gap_1()
        .p_1()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|s| s.bg(style::hover()))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .when_some(dot, |d, c| d.child(div().flex_none().size(px(8.)).rounded_full().bg(c)))
                .child(div().flex_1().min_w(px(0.)).font_weight(gpui_kit::FontWeight::MEDIUM).child(label(name)))
                .when_some(pin, |d, (module, pinned, writable)| {
                    let text = if pinned { "Unpin" } else { "Pin" };
                    d.child(
                        button(ElementId::Name(format!("overview-pin-{module}").into()), text, Look::Ghost, writable)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                // Pinning stays on the Overview: the row under it opens the board.
                                cx.stop_propagation();
                                this.toggle_module_pin(module, cx);
                            })),
                    )
                })
                .child(style::note(format!("{done}/{total}"))),
        )
        .child(bar(fraction, style::ok()))
        .on_click(cx.listener(move |this, _, _, cx| {
            let filter = filter.clone();
            this.ui.update(cx, |ui, cx| {
                ui.set_filter(project, filter);
                cx.notify();
            });
            this.go(View::Project { id: project, tab: Tab::Board }, cx);
        }))
        .into_any_element()
}

/// "No labels yet." and a button to make some, for those who can.
fn empty_line(
    text: &'static str,
    id: &'static str,
    action: &'static str,
    editable: bool,
    project: Uuid,
    cx: &mut Context<Shell>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_1().text_color(style::mute()).child(text))
        .when(editable, |d| {
            d.child(button(id, SharedString::from(action), Look::Plain, true).on_click(cx.listener(
                move |this, _, _, cx| this.go(View::Project { id: project, tab: Tab::LabelsAndModules }, cx),
            )))
        })
        .into_any_element()
}

pub fn view(
    shell: &mut Shell,
    snap: &Snapshot,
    p: &ProjectRecord,
    editable: bool,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let today = shell.today(cx);
    let theme = shell.ui.read(cx).theme_of(p);
    let writable = shell.ui.read(cx).store.writable();
    let first_color = look::colors(&p.color, &theme)[0];
    let project = p.id;
    let o = query::overview(snap, project, today);
    let total = o.total.max(1) as f32;

    let header = div().flex().items_start().gap(px(14.)).child(look::glyph(p, &theme, 48.)).child(
        div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_size(px(20.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(label(p.name.clone())))
            .child(div().text_color(style::mute()).child(if p.notes.trim().is_empty() {
                label("No description yet.").into_any_element()
            } else {
                wrapped(p.notes.clone()).into_any_element()
            })),
    );

    let stats = div()
        .flex()
        .flex_wrap()
        .gap_3()
        .child(stat("stat-open", "Open", ui::OPEN, style::mute(), o.open))
        .child(stat("stat-in-progress", "In progress", ui::IN_PROGRESS, style::warn(), o.in_progress))
        .child(stat("stat-overdue", "Overdue", ui::OVERDUE, style::red(), o.overdue))
        .child(stat("stat-done", "Done", ui::DONE, style::ok(), o.done));

    let segments = o.by_status.iter().filter(|(_, n)| *n > 0).map(|(s, n)| {
        div()
            .id(ElementId::Name(format!("progress-{}", s.as_str()).into()))
            .test_support()
            .h_full()
            .w(relative(*n as f32 / total))
            .bg(status_color(*s))
    });
    let legend = o.by_status.iter().map(|(s, n)| {
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().size(px(8.)).rounded_full().bg(status_color(*s)))
            .child(style::note(format!("{} {n}", status_title(*s))))
    });
    let progress = card("overview-progress", "Progress", ui::PROGRESS)
        .child(div().h(px(10.)).rounded_full().overflow_hidden().flex().gap(px(2.)).children(segments))
        .child(
            div().flex().flex_wrap().items_center().gap_4().children(legend).child(div().flex_1()).child(
                div()
                    .id(ElementId::Name(format!("overview-percent-{}", o.percent_done).into()))
                    .test_support()
                    .text_size(px(12.))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(format!("{}% done", o.percent_done)),
            ),
        );

    let rows = |list: &[&ob_shared::records::TaskRecord], prefix: &str, cx: &mut Context<Shell>| -> Vec<AnyElement> {
        list.iter().map(|t| task_row(snap, t, today, prefix, cx)).collect()
    };
    let due = rows(&o.due_soon, "due-soon", cx);
    let recent = rows(&o.recently_completed, "recently-done", cx);
    let list_card = |id, title, symbol, rows: Vec<AnyElement>, empty: &'static str| {
        card(id, title, symbol)
            .gap_1()
            .when(rows.is_empty(), |d| d.child(style::note(empty)))
            .children(rows)
            .into_any_element()
    };

    let lanes = card("overview-lanes", "Per lane", ui::LANES).children(o.per_lane.iter().map(|(lane, n)| {
        div()
            .id(ElementId::Name(format!("overview-lane-{}", lane.id).into()))
            .test_support()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .text_size(px(13.))
                    .child(div().flex_1().min_w(px(0.)).child(label(lane.name.clone())))
                    .child(n.to_string()),
            )
            .child(bar(*n as f32 / total, first_color))
    }));
    let people = card("overview-people", "Open work per person", ui::PEOPLE)
        .gap_1()
        .children(o.per_person.iter().map(|(person, n)| {
            div()
                .id(ElementId::Name(format!("overview-person-{}", person.id).into()))
                .test_support()
                .flex()
                .items_center()
                .gap_2()
                .py_1()
                .child(style::avatar(person, 22.))
                .child(div().flex_1().min_w(px(0.)).child(label(person.name.clone())))
                .child(style::count(*n))
        }))
        .child(style::note("Only people who can edit this project can be assigned."));

    let labels: Vec<AnyElement> = o
        .labels
        .iter()
        .map(|(l, done, all)| {
            let filter = Filter { label: Some(l.id), ..Filter::default() };
            let dot = Some(style::named(&l.color));
            let id = format!("overview-label-{}", l.id);
            progress_row(id, dot, l.name.clone(), (*done, *all), (project, filter), None, cx)
        })
        .collect();
    let modules: Vec<AnyElement> = o
        .modules
        .iter()
        .map(|(m, done, all)| {
            let filter = Filter { module: Some(m.id), ..Filter::default() };
            let pin = Some((m.id, query::pin_of(snap, m.id).is_some(), writable));
            let id = format!("overview-module-{}", m.id);
            progress_row(id, None, m.name.clone(), (*done, *all), (project, filter), pin, cx)
        })
        .collect();
    let labels_card = card("overview-labels", "Labels", ui::LABELS).map(|d| {
        if labels.is_empty() {
            d.child(empty_line("No labels yet.", "overview-add-labels", "Add Labels…", editable, project, cx))
        } else {
            d.children(labels)
        }
    });
    let modules_card = card("overview-modules", "Modules", ui::MODULES).map(|d| {
        if modules.is_empty() {
            d.child(empty_line("No modules yet.", "overview-add-module", "New Module…", editable, project, cx))
        } else {
            d.children(modules)
        }
    });

    let pair = |a: AnyElement, b: AnyElement| div().flex().flex_wrap().items_start().gap_4().child(a).child(b);
    div()
        .id("overview")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .max_w(px(1100.))
                .p(px(24.))
                .flex()
                .flex_col()
                .gap(px(20.))
                .child(header)
                .child(stats)
                .child(progress)
                .child(pair(
                    list_card("overview-due-soon", "Due soon", ui::CALENDAR, due, "Nothing due in the next 7 days."),
                    list_card("overview-recent", "Recently completed", ui::DONE, recent, "Nothing finished yet."),
                ))
                .child(pair(lanes.into_any_element(), people.into_any_element()))
                .child(pair(labels_card.into_any_element(), modules_card.into_any_element())),
        )
        .into_any_element()
}
