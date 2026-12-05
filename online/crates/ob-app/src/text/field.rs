//! A text field for user text. The kit's input, with the vendored gpui-base patch that puts the
//! caret, clicks, selection and arrow keys right in Arabic (see vendor/README.md), in the bundled
//! font. A single-line field aligns to the edge its text reads from.
use gpui_kit::{
    Entity, Font, FontWeight, Hsla, Pixels, Styled, TextRun, Window,
    component::input::{Input, InputState},
    font, px,
};

use super::fonts::FAMILY;

/// A single-line field over `state`.
pub fn field(state: &Entity<InputState>) -> Input {
    Input::new(state).font_family(FAMILY)
}

/// The room a single-line field takes inside, around its text: the kit's padding (10 on each
/// side), its border and the caret after the last letter.
pub const FIELD_ROOM: f32 = 28.;

/// How wide `text` is on one line in the bundled font at `size` and `weight`. A field asks for
/// this much (plus [`FIELD_ROOM`]) to show all of its text, so a narrow window moves what is
/// beside it instead of cutting the text.
pub fn text_width(text: &str, size: Pixels, weight: FontWeight, window: &Window) -> Pixels {
    let line = text.replace('\n', " ");
    if line.is_empty() {
        return px(0.);
    }
    let run = TextRun {
        len: line.len(),
        font: Font { weight, ..font(FAMILY) },
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(line.into(), size, &[run], None).width
}
