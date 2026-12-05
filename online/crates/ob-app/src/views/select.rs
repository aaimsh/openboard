//! A select: a button showing the current choice, whose options open under it. An open select is
//! the window's one overlay, like the board's filter dropdowns: opening one closes the rest, and
//! Esc closes it. The options are drawn after the rest of the window, so the rows below a select
//! never cover them.
use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    TestSupportExt as _, anchored, deferred, div, point, prelude::FluentBuilder as _, px,
};

use super::shell::{Dropdown, Shell};
use super::style::{self, Look, button, row};
use crate::text::label;

/// What choosing an option does.
pub type Pick = Rc<dyn Fn(&mut Shell, &mut Context<Shell>)>;

pub struct Opt {
    /// The option's element id.
    pub id: String,
    pub text: String,
    /// App wording shown after the text, apart from it ("guest" after a name), so a name in Arabic
    /// doesn't pull it to its left.
    pub detail: Option<String>,
    /// The current choice.
    pub on: bool,
    pub enabled: bool,
    pub pick: Pick,
}

impl Opt {
    pub fn new(
        id: impl Into<String>,
        text: impl Into<String>,
        on: bool,
        pick: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
    ) -> Self {
        Self { id: id.into(), text: text.into(), detail: None, on, enabled: true, pick: Rc::new(pick) }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

/// A select showing `text`, opened as `which`.
pub fn select(
    shell: &Shell,
    which: Dropdown,
    id: String,
    text: String,
    enabled: bool,
    opts: Vec<Opt>,
    cx: &mut Context<Shell>,
) -> AnyElement {
    select_with_detail(shell, which, id, text, None, enabled, opts, cx)
}

/// A select whose current choice has a detail after it, as its options may ([`Opt::detail`]).
#[allow(clippy::too_many_arguments)]
pub fn select_with_detail(
    shell: &Shell,
    which: Dropdown,
    id: String,
    text: String,
    detail: Option<String>,
    enabled: bool,
    opts: Vec<Opt>,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let open = enabled && shell.dropdown == Some(which);
    let detail_id = format!("{id}-detail");
    let trigger = button(ElementId::Name(id.into()), "", Look::Plain, enabled)
        .child(div().max_w(px(200.)).overflow_hidden().child(label(text)))
        .when_some(detail, |b, d| b.child(detail_text(detail_id, d)))
        .child(style::note(if open { "▴" } else { "▾" }))
        .when(enabled, |b| b.on_click(cx.listener(move |this, _, _, cx| this.toggle_dropdown(which, cx))));
    let menu = open.then(|| {
        let options = opts.into_iter().map(|o| {
            let pick = o.pick.clone();
            let detail_id = format!("{}-detail", o.id);
            row(ElementId::Name(o.id.into()), o.on)
                .when(!o.enabled, |d| d.opacity(0.45))
                .child(label(o.text))
                .when_some(o.detail, |d, t| d.child(detail_text(detail_id, t)))
                .when(o.enabled, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.dropdown = None;
                        pick(this, cx);
                        cx.notify();
                    }))
                })
        });
        // Under the button, or above it when there's no room below (GPUI flips the anchor), and
        // always inside the window.
        let options = div()
            .id("select-menu")
            .test_support()
            .min_w(px(170.))
            .max_h(px(300.))
            .overflow_y_scroll()
            .p_1()
            .rounded(px(8.))
            .bg(style::bg())
            .border_1()
            .border_color(style::line())
            .shadow_lg()
            .text_size(px(13.))
            .children(options);
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(deferred(anchored().offset(point(px(0.), px(32.))).child(options)).with_priority(1))
    });
    div().relative().flex_none().child(trigger).when_some(menu, |d, m| d.child(m)).into_any_element()
}

/// The detail after a choice, in its own element: the app's words, muted.
fn detail_text(id: String, text: String) -> impl IntoElement {
    div().id(ElementId::Name(id.into())).test_support().flex_none().text_color(style::mute()).child(format!("({text})"))
}
