//! A link people copy whole (an invite or reset link): always left to right, and broken anywhere
//! it must be so all of it shows, as the prototype's link boxes do (`word-break: break-all`).
use gpui_kit::{IntoElement, ParentElement, SharedString, Styled, div};

use super::bidi::strip_controls;

/// U+200E LEFT-TO-RIGHT MARK: a strong left-to-right character with no glyph.
const LRM: char = '\u{200E}';

pub fn link_text(text: impl Into<SharedString>) -> impl IntoElement {
    let text: SharedString = text.into();
    let clean = strip_controls(&text.replace('\n', " "));
    // Left-to-right text needs no reordering, so GPUI's own text lays it out: it wraps at the
    // line's end and breaks inside a word wider than the line.
    div().w_full().child(SharedString::from(format!("{LRM}{clean}")))
}
