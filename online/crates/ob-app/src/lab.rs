//! The Arabic lab: the gate's corpus through the five wrappers and the patched fields, for the
//! screenshot test and for checking with real keyboards (`cargo run -p ob-app --example rtl_lab`).
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window,
    component::input::{InputState, TextareaState},
    div, px,
};

use crate::text::{corpus, field, fonts, label, markdown_editor, markdown_view::markdown_view, wrapped};

pub struct RtlLab {
    pub input: Entity<InputState>,
    pub english: Entity<InputState>,
    pub textarea: Entity<TextareaState>,
}

impl RtlLab {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            input: cx.new(|cx| InputState::new(window, cx).default_value(corpus::ARABIC_WITH_ID)),
            english: cx.new(|cx| InputState::new(window, cx).default_value(corpus::ENGLISH_WITH_ARABIC)),
            textarea: cx.new(|cx| TextareaState::new(window, cx).default_value(corpus::MARKDOWN)),
        }
    }
}

fn heading(text: &'static str) -> impl IntoElement {
    div().text_size(px(12.)).text_color(gpui_kit::hsla(0., 0., 0.45, 1.)).child(text)
}

impl Render for RtlLab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let samples = corpus::SAMPLES.iter().map(|s| div().w(px(300.)).child(label(s.text)));
        div()
            .size_full()
            .bg(gpui_kit::white())
            .text_color(gpui_kit::black())
            .font_family(fonts::FAMILY)
            .text_size(px(15.))
            .p_4()
            .flex()
            .gap_6()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(320.))
                    .child(heading("Labels (one line, cut at the end of reading)"))
                    .children(samples)
                    .child(div().w(px(110.)).child(label(corpus::PURE_ARABIC)))
                    .child(heading("Wrapped text"))
                    .child(div().w(px(300.)).child(wrapped(corpus::LONG_PARAGRAPH)))
                    .child(heading("Fields: type, click, select, arrows"))
                    .child(field(&self.input))
                    .child(field(&self.english))
                    .child(markdown_editor(&self.textarea).h(px(160.))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .w(px(340.))
                    .child(heading("Markdown view"))
                    .child(markdown_view(corpus::MARKDOWN)),
            )
    }
}
