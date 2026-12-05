//! Multi-line user text (a description, a chat line): each paragraph takes its direction from its
//! first strong letter, is broken into rows in reading order, and starts at the edge it reads from.
use gpui_bidi::paragraph::{RtlLayout, RtlText};
use gpui_kit::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};

use super::bidi::paragraphs;

/// Wrapped, multi-paragraph user text.
pub fn wrapped(text: impl Into<SharedString>) -> Wrapped {
    let text: SharedString = text.into();
    let paras = paragraphs(&text)
        .into_iter()
        .map(|(range, dir)| {
            let para = &text[range];
            // An empty paragraph keeps its line: a space shapes to one row of height.
            let para = if para.is_empty() { " " } else { para };
            RtlText::new(SharedString::from(para.to_string())).with_base_rtl(dir.is_rtl())
        })
        .collect();
    Wrapped { paras }
}

pub struct Wrapped {
    paras: Vec<RtlText>,
}

impl Wrapped {
    /// Each paragraph's layout handle, for hit-testing and tests.
    pub fn layouts(&self) -> Vec<RtlLayout> {
        self.paras.iter().map(|p| p.layout().clone()).collect()
    }
}

impl IntoElement for Wrapped {
    type Element = AnyElement;
    fn into_element(self) -> AnyElement {
        div().flex().flex_col().w_full().children(self.paras).into_any_element()
    }
}
