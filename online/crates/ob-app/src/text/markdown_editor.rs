//! The Markdown editor for notes and doc pages: the kit's text area with the bidi patch, in the
//! bundled font. Each paragraph aligns to the edge it reads from. (The formatted live preview of
//! the Mac app's editor is built on this in M5.)
use gpui_kit::{
    Entity, Styled,
    component::input::{Textarea, TextareaState},
};

use super::fonts::FAMILY;

pub fn markdown_editor(state: &Entity<TextareaState>) -> Textarea {
    Textarea::new(state).font_family(FAMILY)
}
