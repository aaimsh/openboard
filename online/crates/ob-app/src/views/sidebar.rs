//! The sidebar: workspace, search, Home, Assigned to me, Pinned, the projects (archived ones
//! after, dimmed), channels and direct messages (unread ones bold, with a count, or an @ count in
//! red when they mention the person), the workspace's pages (Docs), the owner's and admins'
//! Workspace section (Members, Invites, Audit log), and the signed-in person with the connection
//! state, who opens their Account. Settings is beside the workspace's name.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder as _, px,
};
use ob_client::store::Conn;
use ob_client::{chat, query};
use ob_shared::model::{ChannelKind, Visibility, WorkspaceRole};
use uuid::Uuid;

use super::shell::Shell;
use super::style::{self, row};
use crate::state::nav::{Tab, View};
use crate::text::label;

fn section(title: &'static str) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .px(px(8.))
        .pt(px(14.))
        .pb(px(4.))
        .text_size(px(11.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(style::mute())
        .child(title)
}

fn grow_label(text: String) -> gpui_kit::Div {
    div().flex_1().min_w(px(0.)).overflow_hidden().child(label(text))
}

/// The sidebar's width.
pub const WIDTH: f32 = 248.;

/// A section's "+" button, which runs `action`.
fn plus(id: &'static str, action: fn() -> Box<dyn gpui_kit::Action>, cx: &mut Context<Shell>) -> impl IntoElement {
    div()
        .id(id)
        .test_support()
        .px_1()
        .cursor_pointer()
        .child("+")
        .on_click(cx.listener(move |_, _, window, cx| window.dispatch_action(action(), cx)))
}

/// What a channel's row shows.
struct ChannelItem {
    id: Uuid,
    kind: ChannelKind,
    title: String,
    unread: i64,
    mentions: usize,
    /// For a direct message: whether the other person is online.
    online: Option<bool>,
}

/// A round mark: green when the person is online, a ring when not.
pub fn presence(online: bool) -> impl IntoElement {
    div()
        .flex_none()
        .size(px(8.))
        .rounded_full()
        .border_1()
        .border_color(if online { style::ok() } else { style::faint() })
        .when(online, |d| d.bg(style::ok()))
}

/// A count of unread messages, or of the ones that mention the person (red, with @).
fn badge(channel: Uuid, unread: i64, mentions: usize) -> Option<impl IntoElement> {
    let (id, text, color) = if mentions > 0 {
        (format!("mentions-{channel}"), format!("@{mentions}"), style::red())
    } else if unread > 0 {
        (format!("unread-{channel}"), unread.to_string(), style::accent())
    } else {
        return None;
    };
    Some(
        div()
            .id(ElementId::Name(id.into()))
            .test_support()
            .flex_none()
            .px(px(6.))
            .h(px(17.))
            .rounded(px(9.))
            .bg(color)
            .text_color(style::hex(0xffffff))
            .text_size(px(11.))
            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            .flex()
            .items_center()
            .child(text),
    )
}

fn channel_row(on: bool, item: ChannelItem, cx: &mut Context<Shell>) -> AnyElement {
    let id = item.id;
    let mark: AnyElement = match item.online {
        Some(online) => div().w(px(16.)).flex().justify_center().child(presence(online)).into_any_element(),
        None => super::chat::channel_mark(item.kind, style::mute()).into_any_element(),
    };
    row(ElementId::Name(format!("nav-channel-{id}").into()), on)
        .child(mark)
        .child(grow_label(item.title).when(item.unread > 0, |d| d.font_weight(gpui_kit::FontWeight::BOLD)))
        .when_some(badge(id, item.unread, item.mentions), |d, b| d.child(b))
        .on_click(cx.listener(move |this, _, _, cx| this.go(View::Channel(id), cx)))
        .into_any_element()
}

/// The sidebar; `backdrop` is the open project's theme, drawn behind it.
pub fn view(shell: &mut Shell, backdrop: Option<AnyElement>, cx: &mut Context<Shell>) -> AnyElement {
    let ui = shell.ui.read(cx);
    let snap = ui.store.shown().expect("loaded");
    let current = ui.view();
    let conn = ui.store.conn().clone();
    let me = query::me(snap).cloned();
    let (active, archived) = query::projects(snap);
    let assigned = query::assigned_to_me(snap).len();
    let pinned = query::pinned(snap).len();
    let guest = query::my_role(snap) == Some(WorkspaceRole::Guest);
    let staff = query::my_role(snap).is_some_and(WorkspaceRole::is_staff);
    let active_people = query::active_count(snap);
    let open_invites = query::open_invites(snap, chrono::Utc::now()).len();
    let workspace = snap.workspace.name.clone();
    let can_create_channel = chat::can_create_channel(snap);
    let can_create_page = ob_client::docs::can_create(snap, None, None);
    let item = |c: &ob_shared::records::ChannelRecord| {
        let (unread, mentions) = chat::unread(snap, c.id);
        let online = (c.kind == ChannelKind::Dm)
            .then(|| chat::dm_other(snap, c.id).is_some_and(|p| !p.deactivated && ui.store.is_online(p.id)));
        ChannelItem { id: c.id, kind: c.kind, title: chat::title(snap, c), unread, mentions, online }
    };
    let (named, dms) = chat::sidebar(snap);
    let named: Vec<ChannelItem> = named.into_iter().map(item).collect();
    let dms: Vec<ChannelItem> = dms.into_iter().map(item).collect();
    let pages = super::docs::sidebar_rows(snap, current, cx);

    let nav_item = |id: &'static str, text: &'static str, view: View, n: Option<usize>, cx: &mut Context<Shell>| {
        row(id, current == view)
            .child(div().flex_1().child(text))
            .when_some(n, |d, n| d.child(style::count(n)))
            .on_click(cx.listener(move |this, _, _, cx| this.go(view, cx)))
    };

    let mut projects: Vec<AnyElement> = Vec::new();
    for p in active.iter().chain(archived.iter()) {
        let id = p.id;
        let on = current.project() == Some(id);
        let item = row(ElementId::Name(format!("nav-project-{id}").into()), on)
            .when(p.archived_at.is_some(), |d| d.opacity(0.6))
            .child(super::look::glyph(p, &ui.theme_of(p), 18.))
            .child(grow_label(p.name.clone()))
            .when(p.visibility == Visibility::Private, |d| d.child(style::note("private")))
            .when(p.archived_at.is_some(), |d| d.child(style::note("archived")))
            .on_click(cx.listener(move |this, _, _, cx| this.go(View::Project { id, tab: Tab::Board }, cx)));
        projects.push(item.into_any_element());
    }
    if projects.is_empty() {
        projects.push(style::note("No projects you can see.").px(px(8.)).into_any_element());
    }
    let channels: Vec<AnyElement> =
        named.into_iter().map(|c| channel_row(current == View::Channel(c.id), c, cx)).collect();
    let mut direct: Vec<AnyElement> =
        dms.into_iter().map(|c| channel_row(current == View::Channel(c.id), c, cx)).collect();
    if direct.is_empty() {
        direct.push(style::note("None yet.").px(px(8.)).into_any_element());
    }

    let (dot, state) = match conn {
        Conn::Live => (style::ok(), "Connected"),
        Conn::Connecting => (style::faint(), "Connecting"),
        Conn::Offline { .. } => (style::warn(), "Offline"),
        Conn::SignedOut => (style::red(), "Signed out"),
    };

    div()
        .id("sidebar")
        .test_support()
        .w(px(WIDTH))
        .flex_none()
        .h_full()
        .flex()
        .flex_col()
        .relative()
        .bg(style::side())
        .border_r_1()
        .border_color(style::line())
        .when_some(backdrop, |d, b| d.child(b))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .pt_3()
                .pb_2()
                .child(super::look::letter_glyph(&workspace, "indigo", 26.))
                .child(grow_label(workspace).font_weight(gpui_kit::FontWeight::SEMIBOLD))
                // How the app looks and works on this computer (also ⌘, and the command bar).
                .child(
                    style::button("nav-settings", "Settings", style::Look::Ghost, true)
                        .when(current == View::Settings, |d| d.bg(style::selected()))
                        .on_click(cx.listener(|this, _, _, cx| this.go(View::Settings, cx))),
                ),
        )
        .child(
            div()
                .id("nav-search")
                .test_support()
                .mx(px(10.))
                .mb(px(6.))
                .flex()
                .items_center()
                .gap_2()
                .px(px(8.))
                .h(px(30.))
                .rounded(px(8.))
                .border_1()
                .border_color(style::line())
                .bg(style::bg())
                .text_color(style::mute())
                .cursor_pointer()
                .child(div().flex_1().child("Search"))
                .child(style::chip().child(super::palette::shortcut("secondary-k")))
                .on_click(
                    cx.listener(|_, _, window, cx| window.dispatch_action(Box::new(super::actions::OpenPalette), cx)),
                ),
        )
        .child(
            div()
                .id("sidebar-scroll")
                .test_support()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .px(px(8.))
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(nav_item("nav-home", "Home", View::Home, None, cx))
                .child(nav_item("nav-assigned", "Assigned to me", View::Assigned, Some(assigned), cx))
                .child(nav_item("nav-pinned", "Pinned", View::Pinned, Some(pinned), cx))
                .child(section("Projects").when(!guest, |d| {
                    d.child(div().flex_1()).child(
                        div().id("nav-new-project").px_1().cursor_pointer().child("+").on_click(cx.listener(
                            |_, _, window, cx| window.dispatch_action(Box::new(super::actions::NewProject), cx),
                        )),
                    )
                }))
                .children(projects)
                .child(section("Channels").when(can_create_channel, |d| {
                    d.child(div().flex_1()).child(plus("nav-new-channel", || Box::new(super::actions::NewChannel), cx))
                }))
                .children(channels)
                .child(section("Direct messages").child(div().flex_1()).child(plus(
                    "nav-new-dm",
                    || Box::new(super::actions::NewDirectMessage),
                    cx,
                )))
                .children(direct)
                .child(section("Docs").when(can_create_page, |d| {
                    d.child(div().flex_1()).child(
                        div()
                            .id("nav-new-page")
                            .test_support()
                            .px_1()
                            .cursor_pointer()
                            .child("+")
                            .on_click(cx.listener(|this, _, _, cx| this.new_page(None, cx))),
                    )
                }))
                .children(pages)
                .when(staff, |d| {
                    d.child(section("Workspace"))
                        .child(nav_item("nav-members", "Members", View::Members, Some(active_people), cx))
                        .child(nav_item("nav-invites", "Invites", View::Invites, Some(open_invites), cx))
                        .child(nav_item("nav-audit", "Audit log", View::Audit, None, cx))
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .p_3()
                .border_t_1()
                .border_color(style::line())
                .when_some(me, |d, me| {
                    // The person opens their Account.
                    d.child(
                        div()
                            .id("nav-account")
                            .test_support()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .items_center()
                            .gap_2()
                            .p_1()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .when(current == View::Account, |d| d.bg(style::selected()))
                            .hover(|s| s.bg(style::hover()))
                            .child(style::avatar(&me, 26.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .child(div().overflow_hidden().child(label(me.name.clone())))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .text_size(px(11.))
                                            .text_color(style::mute())
                                            .child(div().size(px(7.)).rounded_full().bg(dot))
                                            .child(format!("{state} · {}", me.role.as_str())),
                                    ),
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.go(View::Account, cx))),
                    )
                })
                .child(style::button("sign-out", "Sign out", style::Look::Ghost, true).on_click(
                    cx.listener(|_, _, window, cx| window.dispatch_action(Box::new(super::actions::SignOut), cx)),
                )),
        )
        .into_any_element()
}
