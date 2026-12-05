//! The look, from the prototype: neutral window greys (light, or the prototype's dark ones), an
//! accent (indigo, the prototype's, unless Settings picks another), the bundled font, and the small
//! shared pieces (buttons, chips, avatars, type and priority marks). User text inside them goes
//! through the text wrappers.
use std::cell::Cell;

use gpui_kit::{
    AnyElement, App, ElementId, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful, Styled,
    TestSupportExt as _, Window, WindowAppearance, div, prelude::FluentBuilder as _, px, rgb,
};
use ob_shared::model::{Priority, TaskKind};
use ob_shared::records::PersonRecord;

use crate::state::settings::{Accent, Settings};
use crate::text::label;

pub fn hex(v: u32) -> Hsla {
    rgb(v).into()
}

/// How everything drawn on this thread (the window's) looks.
#[derive(Clone, Copy)]
struct Drawing {
    dark: bool,
    accent: Accent,
    /// Drawn over a project's theme (the sidebar): grey text and lines are the text color, partly
    /// transparent, so they show on any color.
    tinted: bool,
}

thread_local! {
    static LOOK: Cell<Drawing> = const { Cell::new(Drawing { dark: false, accent: Accent::Indigo, tinted: false }) };
}

/// The look last given to the kit's theme, which belongs to the app (not to a thread).
struct KitLook(bool, Accent);
impl gpui_kit::Global for KitLook {}

/// Draws dark or light, with `accent`, from now on.
pub fn set_look(dark: bool, accent: Accent) {
    LOOK.with(|l| l.set(Drawing { dark, accent, tinted: false }));
}

/// Builds what `f` makes in the dark or light look (the theme editor), then goes back.
pub fn with_dark<R>(dark: bool, f: impl FnOnce() -> R) -> R {
    let saved = LOOK.with(|l| l.get());
    LOOK.with(|l| l.set(Drawing { dark, ..saved }));
    let out = f();
    LOOK.with(|l| l.set(saved));
    out
}

/// Builds the sidebar: dark or light (a project theme can say which), and `tinted` when the
/// project's theme is behind it.
pub fn with_side<R>(dark: bool, tinted: bool, f: impl FnOnce() -> R) -> R {
    let saved = LOOK.with(|l| l.get());
    LOOK.with(|l| l.set(Drawing { dark, tinted, ..saved }));
    let out = f();
    LOOK.with(|l| l.set(saved));
    out
}

pub fn is_dark() -> bool {
    LOOK.with(|l| l.get().dark)
}

pub fn accent_choice() -> Accent {
    LOOK.with(|l| l.get().accent)
}

/// Whether the system draws this window dark.
pub fn system_dark(window: &Window) -> bool {
    matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// Takes the settings' appearance and accent: the app's colors, and the kit's fields with them.
/// Cheap when nothing changed, so every frame may call it.
pub fn apply_look(settings: &Settings, window: &Window, cx: &mut App) {
    let dark = settings.appearance.dark(system_dark(window));
    set_look(dark, settings.accent);
    if cx.try_global::<KitLook>().is_some_and(|k| (k.0, k.1) == (dark, settings.accent)) {
        return;
    }
    cx.set_global(KitLook(dark, settings.accent));
    use gpui_kit::component::theme::{Theme, ThemeMode};
    let mode = if dark { ThemeMode::Dark } else { ThemeMode::Light };
    if Theme::global(cx).mode != mode {
        Theme::change(mode, None, cx);
    }
    Theme::update(cx, |t| {
        t.background = bg();
        t.popover = bg();
        t.foreground = ink();
        t.muted_foreground = mute();
        t.border = line();
        t.input = line();
        t.ring = accent();
        t.primary = accent();
    });
}

fn pick(light: u32, dark: u32) -> Hsla {
    hex(if is_dark() { dark } else { light })
}

/// `a` moved toward `b` by `t` (0 is `a`, 1 is `b`), channel by channel.
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let (x, y) = (((a >> shift) & 0xff) as f32, ((b >> shift) & 0xff) as f32);
        ((x + (y - x) * t).round() as u32).min(255) << shift
    };
    channel(16) | channel(8) | channel(0)
}

pub fn bg() -> Hsla {
    pick(0xffffff, 0x1c1c1f)
}
pub fn side() -> Hsla {
    pick(0xf3f3f5, 0x232327)
}
pub fn panel() -> Hsla {
    pick(0xfafafb, 0x26262a)
}
pub fn ink() -> Hsla {
    pick(0x18181b, 0xececf1)
}
/// Grey text, lines and hover: the prototype's greys, or over a project's theme the text color
/// partly transparent (as the Mac app's secondary and tertiary styles), which shows on any color.
fn grey(light: u32, dark: u32, over_theme: f32) -> Hsla {
    if LOOK.with(|l| l.get().tinted) { ink().opacity(over_theme) } else { pick(light, dark) }
}

pub fn mute() -> Hsla {
    grey(0x6b6b76, 0x9d9da8, 0.66)
}
pub fn faint() -> Hsla {
    grey(0xa1a1aa, 0x6b6b74, 0.42)
}
pub fn line() -> Hsla {
    grey(0xe4e4e8, 0x36363c, 0.1)
}
pub fn hover() -> Hsla {
    grey(0xe9e9ee, 0x303036, 0.07)
}

/// An accent's color, the same in light and dark.
pub fn accent_rgb(a: Accent) -> u32 {
    match a {
        Accent::Indigo => 0x5b54e8,
        Accent::Blue => 0x1c7ed6,
        Accent::Purple => 0x9c36b5,
        Accent::Pink => 0xd6336c,
        Accent::Red => 0xe03131,
        Accent::Orange => 0xe8590c,
        Accent::Green => 0x2f9e44,
        Accent::Teal => 0x0c8599,
        Accent::Graphite => 0x868e96,
    }
}

pub fn accent() -> Hsla {
    hex(accent_rgb(accent_choice()))
}

/// A selected row's background: the accent, faint (the prototype's `--sel` for indigo).
pub fn selected() -> Hsla {
    match accent_choice() {
        Accent::Indigo => pick(0xe2e1fb, 0x35345a),
        a => pick(mix(accent_rgb(a), 0xffffff, 0.82), mix(accent_rgb(a), 0x1c1c1f, 0.63)),
    }
}

/// Text in the accent on a light or dark ground: links, mentions (the prototype's `--acc-ink`).
pub fn accent_ink() -> Hsla {
    match accent_choice() {
        Accent::Indigo => pick(0x4a43d4, 0xa5a1ff),
        a => pick(mix(accent_rgb(a), 0x000000, 0.15), mix(accent_rgb(a), 0xffffff, 0.45)),
    }
}

pub fn red() -> Hsla {
    hex(0xe03131)
}
pub fn warn() -> Hsla {
    hex(0xd9480f)
}
pub fn ok() -> Hsla {
    hex(0x2f9e44)
}

/// The connection banner: its background and text.
pub fn banner() -> (Hsla, Hsla) {
    if is_dark() { (hex(0x3b2410), hex(0xffd8a8)) } else { (warn().opacity(0.12), warn()) }
}

/// A message that mentions the reader (the prototype's `.msg.mine-m`).
pub fn mentions_me_bg() -> Hsla {
    pick(0xfff8f0, 0x2e2418)
}

/// "You are editing": its background and text (the prototype's `.lease.mine`).
pub fn lease_mine() -> (Hsla, Hsla) {
    (pick(0xebfbee, 0x1d3323), pick(0x2b8a3e, 0x8ce99a))
}

/// A project or label color by its stored name.
pub fn named(color: &str) -> Hsla {
    hex(match color {
        "indigo" => 0x5f3dc4,
        "blue" => 0x1c7ed6,
        "teal" => 0x0c8599,
        "green" => 0x2f9e44,
        "yellow" => 0xf59f00,
        "orange" => 0xe8590c,
        "red" => 0xe03131,
        "pink" => 0xd6336c,
        "purple" => 0x9c36b5,
        s if s.starts_with('#') && s.len() == 7 => u32::from_str_radix(&s[1..], 16).unwrap_or(0x868e96),
        _ => 0x868e96,
    })
}

pub const LABEL_COLORS: [&str; 9] = ["indigo", "blue", "teal", "green", "yellow", "orange", "red", "pink", "purple"];

pub fn kind_color(kind: TaskKind) -> Hsla {
    hex(match kind {
        TaskKind::Task => 0x1c7ed6,
        TaskKind::Feature => 0x5f3dc4,
        TaskKind::Improvement => 0x2f9e44,
        TaskKind::Bug => 0xe03131,
    })
}

/// The small colored square that marks a work item's type.
pub fn kind_mark(kind: TaskKind) -> impl IntoElement {
    let c = kind_color(kind);
    let glyph = match kind {
        TaskKind::Task => "✓",
        TaskKind::Feature => "✦",
        TaskKind::Improvement => "↗",
        TaskKind::Bug => "●",
    };
    div()
        .flex_none()
        .size(px(18.))
        .rounded(px(5.))
        .bg(c.opacity(0.14))
        .text_color(c)
        .text_size(px(11.))
        .flex()
        .items_center()
        .justify_center()
        .child(glyph)
}

/// Priority as the Mac app's signal bars, with its color.
pub fn priority_mark(p: Priority) -> (&'static str, Hsla) {
    match p {
        Priority::Urgent => ("!!", hex(0xe03131)),
        Priority::High => ("▮▮▮", hex(0xe8590c)),
        Priority::Medium => ("▮▮", hex(0xf08c00)),
        Priority::Low => ("▮", hex(0x1c7ed6)),
        Priority::NoPriority => ("–", hex(0xadb5bd)),
    }
}

/// A round avatar with the person's initials, in their color.
pub fn avatar(p: &PersonRecord, size: f32) -> impl IntoElement {
    avatar_of(&p.name, &p.color, p.deactivated, size)
}

/// An avatar from a name and a color, for someone who isn't a record yet (an invite's sender).
pub fn avatar_of(name: &str, color: &str, faded: bool, size: f32) -> impl IntoElement {
    let initials = ob_client::query::initials(name);
    div()
        .flex_none()
        .size(px(size))
        .rounded_full()
        .bg(named(color))
        .when(faded, |d| d.opacity(0.45))
        .text_color(hex(0xffffff))
        .text_size(px(size * 0.42))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .child(label(initials))
}

/// A project's glyph: its key's first letter on its color.
pub fn project_glyph(key: &str, color: &str, size: f32) -> impl IntoElement {
    let first: String = key.chars().take(1).collect();
    div()
        .flex_none()
        .size(px(size))
        .rounded(px(size * 0.28))
        .bg(named(color))
        .text_color(hex(0xffffff))
        .text_size(px(size * 0.5))
        .font_weight(gpui_kit::FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(label(first))
}

/// A bordered chip around anything.
pub fn chip() -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .px(px(6.))
        .h(px(20.))
        .border_1()
        .border_color(line())
        .rounded(px(5.))
        .text_size(px(11.))
        .text_color(mute())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    Primary,
    Ghost,
    Danger,
}

/// A clickable element: a `Stateful<Div>` that the kit's test support can also find.
pub type Clickable = gpui_kit::base::ObservedElement<Stateful<gpui_kit::Div>>;

/// A button with the app's own wording (never user text: that goes in through `label`).
pub fn button(id: impl Into<ElementId>, text: impl Into<SharedString>, look: Look, enabled: bool) -> Clickable {
    let text: SharedString = text.into();
    button_frame(id, look, enabled).child(text)
}

/// A button whose words include user text ("Join Acme Studio"): shown through `label`, so a name
/// in Arabic reads right.
pub fn button_label(id: impl Into<ElementId>, text: impl Into<SharedString>, look: Look, enabled: bool) -> Clickable {
    button_frame(id, look, enabled).child(label(text))
}

fn button_frame(id: impl Into<ElementId>, look: Look, enabled: bool) -> Clickable {
    let (bg_c, fg, border) = match look {
        Look::Primary => (accent(), hex(0xffffff), accent()),
        Look::Plain => (bg(), ink(), line()),
        Look::Ghost => (Hsla::transparent_black(), ink(), Hsla::transparent_black()),
        Look::Danger => (bg(), red(), line()),
    };
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap_1()
        .h(px(28.))
        .px(px(10.))
        .rounded(px(7.))
        .border_1()
        .border_color(border)
        .bg(bg_c)
        .text_color(fg)
        .text_size(px(13.))
        .when(!enabled, |d| d.opacity(0.45))
        .when(enabled, |d| d.cursor_pointer().hover(|s| s.opacity(0.85)))
}

/// A clickable row (sidebar items, list rows, picker options).
pub fn row(id: impl Into<ElementId>, on: bool) -> Clickable {
    div()
        .id(id)
        .test_support()
        .flex()
        .items_center()
        .gap_2()
        .px(px(8.))
        .min_h(px(28.))
        .rounded(px(6.))
        .cursor_pointer()
        .when(on, |d| d.bg(selected()))
        .when(!on, |d| d.hover(|s| s.bg(hover())))
}

/// A small grey count.
pub fn count(n: usize) -> impl IntoElement {
    div().flex_none().text_size(px(11.)).text_color(faint()).child(n.to_string())
}

/// Muted text in the app's own words.
pub fn note(text: impl Into<SharedString>) -> gpui_kit::Div {
    div().text_size(px(12.)).text_color(mute()).child(text.into())
}

pub fn heading(text: impl Into<SharedString>) -> gpui_kit::Div {
    div().text_size(px(13.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(ink()).child(text.into())
}

/// An element made from a list of children (helper for `children` with mixed element types).
pub fn any(e: impl IntoElement) -> AnyElement {
    e.into_any_element()
}

/// Short dates like the prototype's: "Dec 5".
pub fn short_date(d: chrono::NaiveDate) -> String {
    d.format("%b %-d").to_string()
}

/// How long ago, like the prototype: "just now", "5m ago", "3h ago", then the date.
pub fn ago(at: chrono::DateTime<chrono::Utc>, now: chrono::DateTime<chrono::Utc>) -> String {
    let minutes = ((now - at).num_seconds() as f64 / 60.).round() as i64;
    if minutes < 1 {
        "just now".into()
    } else if minutes < 60 {
        format!("{minutes}m ago")
    } else if minutes < 1440 {
        format!("{}h ago", (minutes as f64 / 60.).round() as i64)
    } else {
        short_date(at.with_timezone(&chrono::Local).date_naive())
    }
}

/// A choice of one, in the app's own words: a ring, filled when chosen.
pub fn radio(id: impl Into<ElementId>, text: impl Into<SharedString>, on: bool, enabled: bool) -> Clickable {
    let text: SharedString = text.into();
    div()
        .id(id)
        .test_support()
        .flex()
        .items_center()
        .gap_2()
        .min_h(px(26.))
        .when(enabled, |d| d.cursor_pointer())
        .when(!enabled, |d| d.opacity(0.55))
        .child(
            div()
                .flex_none()
                .size(px(14.))
                .rounded_full()
                .border_1()
                .border_color(if on { accent() } else { faint() })
                .flex()
                .items_center()
                .justify_center()
                .when(on, |d| d.child(div().size(px(7.)).rounded_full().bg(accent()))),
        )
        .child(text)
}

/// A checkbox. Its text is added by the caller (user text goes in through `label`).
pub fn checkbox(id: impl Into<ElementId>, on: bool, enabled: bool) -> Clickable {
    div()
        .id(id)
        .test_support()
        .flex()
        .items_center()
        .gap_2()
        .min_h(px(26.))
        .when(enabled, |d| d.cursor_pointer())
        .when(!enabled, |d| d.opacity(0.55))
        .child(
            div()
                .flex_none()
                .size(px(14.))
                .rounded(px(3.))
                .border_1()
                .border_color(if on { accent() } else { faint() })
                .when(on, |d| d.bg(accent()))
                .flex()
                .items_center()
                .justify_center()
                .text_color(hex(0xffffff))
                .text_size(px(10.))
                .when(on, |d| d.child("✓")),
        )
}

/// A table column's width: fixed, or a share of the room left (at least `min`).
#[derive(Clone, Copy, Debug)]
pub enum Col {
    Fixed(f32),
    Grow(f32),
}

/// A table cell of `col`'s width.
pub fn cell(col: Col) -> gpui_kit::Div {
    let d = match col {
        Col::Fixed(w) => div().flex_none().w(px(w)),
        Col::Grow(min) => div().flex_1().min_w(px(min)),
    };
    d.flex().items_center().gap_2()
}

/// A table's header row, in the app's own words.
pub fn table_head(cols: &[(Col, &'static str)]) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_2()
        .h(px(30.))
        .border_b_1()
        .border_color(line())
        .text_size(px(12.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(mute())
        .children(cols.iter().map(|(c, t)| cell(*c).child(*t)))
}

/// A table row; the caller adds one `cell` per column.
pub fn table_row(id: impl Into<ElementId>) -> Clickable {
    div()
        .id(id)
        .test_support()
        .flex()
        .items_center()
        .gap_3()
        .px_2()
        .py(px(6.))
        .min_h(px(40.))
        .border_b_1()
        .border_color(line())
}

/// A role or access level as a small tag in its own colour, as the prototype shows them. `kind`
/// is the role or level ("owner", "guest", "manage", "none"...) and picks the colour.
pub fn tag(kind: &str, text: impl Into<SharedString>) -> gpui_kit::Div {
    let (back, fore) = match kind {
        "owner" => (hex(0xf3d9fa), hex(0x862e9c)),
        "admin" | "edit" => (hex(0xdbe4ff), hex(0x364fc7)),
        "guest" => (hex(0xfff3bf), hex(0x8a6100)),
        "manage" => (hex(0xd3f9d8), hex(0x2b8a3e)),
        "none" => (hex(0xffe3e3), hex(0xc92a2a)),
        _ => (side(), mute()),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .px(px(6.))
        .h(px(18.))
        .rounded(px(4.))
        .bg(back)
        .text_color(fore)
        .text_size(px(11.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(text.into())
}

/// A role or level under its own name ("member", "edit").
pub fn role_chip(kind: &'static str) -> gpui_kit::Div {
    tag(kind, kind)
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone, Utc};

    use super::ago;

    #[test]
    fn times_read_like_the_prototype() {
        let now = Utc.with_ymd_and_hms(2026, 12, 5, 12, 0, 0).unwrap();
        assert_eq!(ago(now - Duration::seconds(20), now), "just now");
        assert_eq!(ago(now - Duration::minutes(5), now), "5m ago");
        assert_eq!(ago(now - Duration::minutes(59), now), "59m ago");
        assert_eq!(ago(now - Duration::minutes(150), now), "3h ago");
        let old = now - Duration::days(3);
        assert_eq!(ago(old, now), old.with_timezone(&chrono::Local).format("%b %-d").to_string());
    }
}
