//! A text field for user text. The kit's input, with the vendored gpui-base patch that puts the
//! caret, clicks, selection and arrow keys right in Arabic (see vendor/README.md), in the bundled
//! font. A single-line field aligns to the edge its text reads from.
use gpui_kit::{
    Entity, Styled,
    component::input::{Input, InputState},
};

use super::fonts::FAMILY;

/// A single-line field over `state`.
pub fn field(state: &Entity<InputState>) -> Input {
    Input::new(state).font_family(FAMILY)
}
