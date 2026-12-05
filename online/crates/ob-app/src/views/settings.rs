//! Settings (⌘,): how the app looks and works on this computer, in the Mac app's groups (General,
//! Appearance, Board), and the board's Display menu, which changes the same settings from the
//! board. Each change shows at once and is kept in `settings.json`.
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, prelude::FluentBuilder as _, px,
};
use ob_client::query::{self, DoneWindow};
use ob_shared::model::WorkspaceRole;

use super::shell::Shell;
use super::style::{self, Look, button};
use crate::state::settings::{
    Accent, Appearance, CardField, Density, Launch, Layout, NewItems, ProjectThemes, Settings,
};

impl Shell {
    /// Changes a setting and shows it.
    pub fn set_setting(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            ui.set_settings(change);
            cx.notify();
        });
    }

    /// Kanban or List.
    pub fn toggle_layout(&mut self, cx: &mut Context<Self>) {
        self.set_setting(
            |s| {
                s.layout = match s.layout {
                    Layout::Kanban => Layout::List,
                    Layout::List => Layout::Kanban,
                }
            },
            cx,
        );
    }
}

/// A choice of one among `options`, each with its id suffix and title.
fn choices<T: Copy + PartialEq + 'static>(
    prefix: &'static str,
    options: &[(T, &'static str, &'static str)],
    current: T,
    set: fn(&mut Settings, T),
    cx: &mut Context<Shell>,
) -> gpui_kit::Div {
    div().flex().flex_wrap().gap_x_4().gap_y_1().children(options.iter().map(|&(value, key, title)| {
        style::radio(ElementId::Name(format!("{prefix}-{key}").into()), title, value == current, true)
            .on_click(cx.listener(move |this, _, _, cx| this.set_setting(move |s| set(s, value), cx)))
    }))
}

fn card_toggles(prefix: &'static str, s: &Settings, cx: &mut Context<Shell>) -> Vec<AnyElement> {
    CardField::ALL
        .iter()
        .map(|&f| {
            let on = s.card.get(f);
            style::checkbox(ElementId::Name(format!("{prefix}-card-{}", f.key()).into()), on, true)
                .child(f.title())
                .on_click(cx.listener(move |this, _, _, cx| this.set_setting(move |s| s.card.set(f, !on), cx)))
                .into_any_element()
        })
        .collect()
}

fn backlog_toggle(id: &'static str, text: &'static str, s: &Settings, cx: &mut Context<Shell>) -> AnyElement {
    let on = s.backlog_column;
    style::checkbox(id, on, true)
        .child(text)
        .on_click(cx.listener(move |this, _, _, cx| this.set_setting(move |s| s.backlog_column = !on, cx)))
        .into_any_element()
}

fn layouts() -> Vec<(Layout, &'static str, &'static str)> {
    Layout::ALL.iter().map(|l| (*l, l.key(), l.title())).collect()
}

fn densities() -> Vec<(Density, &'static str, &'static str)> {
    Density::ALL.iter().map(|d| (*d, d.key(), d.title())).collect()
}

fn done_windows() -> Vec<(DoneWindow, &'static str, &'static str)> {
    DoneWindow::ALL
        .iter()
        .map(|w| {
            let key = match w {
                DoneWindow::Week => "week",
                DoneWindow::Month => "month",
                DoneWindow::All => "all",
            };
            (*w, key, w.title())
        })
        .collect()
}

/// A setting's row: its name on the left, its controls on the right, a note under them.
fn setting(name: &'static str, control: impl IntoElement, note: Option<&'static str>) -> AnyElement {
    div()
        .flex()
        .gap_4()
        .py(px(10.))
        .border_b_1()
        .border_color(style::line())
        .child(div().w(px(200.)).flex_none().pt(px(3.)).text_color(style::ink()).child(name))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap_1()
                .child(control)
                .when_some(note, |d, n| d.child(style::note(n))),
        )
        .into_any_element()
}

fn group(title: &'static str, rows: Vec<AnyElement>) -> AnyElement {
    div().flex().flex_col().child(div().pt_5().pb_1().child(style::heading(title))).children(rows).into_any_element()
}

fn accent_swatch(a: Accent, current: Accent, cx: &mut Context<Shell>) -> AnyElement {
    let on = a == current;
    div()
        .id(ElementId::Name(format!("settings-accent-{}", a.key()).into()))
        .test_support()
        .size(px(24.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .border_2()
        .border_color(if on { style::ink() } else { gpui_kit::transparent_black() })
        .cursor_pointer()
        .child(div().size(px(16.)).rounded_full().bg(style::hex(style::accent_rgb(a))))
        .on_click(cx.listener(move |this, _, _, cx| this.set_setting(move |s| s.accent = a, cx)))
        .into_any_element()
}

/// The Settings screen.
pub fn view(shell: &mut Shell, cx: &mut Context<Shell>) -> AnyElement {
    let s = shell.ui.read(cx).settings.clone();
    let staff = shell.ui.read(cx).store.shown().and_then(query::my_role).is_some_and(WorkspaceRole::is_staff);
    let launch: Vec<_> = Launch::ALL.iter().map(|l| (*l, l.key(), l.title())).collect();
    let new_items: Vec<_> = NewItems::ALL.iter().map(|n| (*n, n.key(), n.title())).collect();
    let appearance: Vec<_> = Appearance::ALL.iter().map(|a| (*a, a.key(), a.title())).collect();
    let themes: Vec<_> = ProjectThemes::ALL.iter().map(|t| (*t, t.key(), t.title())).collect();
    let general = group(
        "General",
        vec![
            setting("Open at launch", choices("settings-launch", &launch, s.launch, |s, v| s.launch = v, cx), None),
            setting(
                "Add new work items to the",
                choices("settings-new", &new_items, s.new_items, |s, v| s.new_items = v, cx),
                None,
            ),
        ],
    );
    let accents: Vec<AnyElement> = Accent::ALL.iter().map(|a| accent_swatch(*a, s.accent, cx)).collect();
    let appearance = group(
        "Appearance",
        vec![
            setting(
                "Theme",
                choices("settings-appearance", &appearance, s.appearance, |s, v| s.appearance = v, cx),
                Some("System follows this computer's light or dark mode."),
            ),
            setting("Accent color", div().flex().gap_1().children(accents), None),
            setting(
                "Card density",
                choices("settings-density", &densities(), s.density, |s, v| s.density = v, cx),
                None,
            ),
            setting(
                "Project themes",
                choices("settings-themes", &themes, s.project_themes, |s, v| s.project_themes = v, cx),
                Some("Each project's colors, intensity and grain are set in its Project Settings."),
            ),
        ],
    );
    let board = group(
        "Board",
        vec![
            setting("Layout", choices("settings-layout", &layouts(), s.layout, |s, v| s.layout = v, cx), None),
            setting(
                "Show on cards",
                div().flex().flex_wrap().gap_x_4().children(card_toggles("settings", &s, cx)),
                None,
            ),
            setting(
                "Backlog",
                backlog_toggle("settings-backlog", "Show the Backlog as the first Kanban column", &s, cx),
                None,
            ),
            setting(
                "Done lanes show",
                choices("settings-done", &done_windows(), s.done_window, |s, v| s.done_window = v, cx),
                Some("Older finished work items stay in the workspace; they are only hidden from the board."),
            ),
        ],
    );
    div()
        .id("settings")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .child(
            div()
                .max_w(px(760.))
                .px_5()
                .pt_4()
                .pb_5()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap_3()
                        .child(div().text_size(px(20.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Settings"))
                        .child(style::note("On this computer only.")),
                )
                .child(general)
                .child(appearance)
                .child(board)
                // The Mac app's Data tab: what reaches the whole workspace, so its owner and admins.
                .when(staff, |d| {
                    d.child(group(
                        "Data",
                        vec![setting(
                            "Import",
                            // In a row, so the button keeps its own width.
                            div().flex().child(
                                button("settings-import", "Import…", Look::Plain, true)
                                    .on_click(cx.listener(|this, _, _, cx| this.import_file(cx))),
                            ),
                            Some(
                                "An export file from OpenBoard for Mac or another workspace: merged into this workspace, or replacing every project in it, for everyone.",
                            ),
                        )],
                    ))
                }),
        )
        .into_any_element()
}

/// The board's Display menu: the layout, what cards show, the backlog column, density and the
/// done window (the Mac app's `DisplayMenu`).
pub fn display_menu(shell: &mut Shell, cx: &mut Context<Shell>) -> AnyElement {
    let s = shell.ui.read(cx).settings.clone();
    let part = |title: &'static str, body: AnyElement| {
        div().flex().flex_col().gap_1().child(style::note(title)).child(body).into_any_element()
    };
    div()
        .id("display-menu")
        .test_support()
        .w(px(280.))
        .p_3()
        .flex()
        .flex_col()
        .gap_3()
        .rounded(px(10.))
        .bg(style::bg())
        .border_1()
        .border_color(style::line())
        .shadow_lg()
        .text_size(px(13.))
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(part(
            "Layout",
            choices("display-layout", &layouts(), s.layout, |s, v| s.layout = v, cx).into_any_element(),
        ))
        .child(part(
            "Show on cards",
            div().flex().flex_col().children(card_toggles("display", &s, cx)).into_any_element(),
        ))
        .child(backlog_toggle("display-backlog", "Backlog column", &s, cx))
        .child(part(
            "Density",
            choices("display-density", &densities(), s.density, |s, v| s.density = v, cx).into_any_element(),
        ))
        .child(part(
            "Done lanes show",
            choices("display-done", &done_windows(), s.done_window, |s, v| s.done_window = v, cx).into_any_element(),
        ))
        .into_any_element()
}

/// The Display button on the board's bar.
pub fn display_button(open: bool, cx: &mut Context<Shell>) -> AnyElement {
    button("display", SharedString::from("Display"), Look::Plain, true)
        .when(open, |d| d.bg(style::selected()))
        .child(style::note(if open { "▴" } else { "▾" }))
        .on_click(cx.listener(|this, _, _, cx| this.toggle_dropdown(super::shell::Dropdown::Display, cx)))
        .into_any_element()
}
