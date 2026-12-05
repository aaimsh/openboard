//! Every piece of user text is shown through these wrappers: [`label`] (and [`label_ltr`] for an
//! email), [`wrapped`], [`link_text`], [`field`], [`markdown_view`] and [`markdown_editor`]. The
//! right-to-left fixes live here, so no screen passes user text to a kit component directly;
//! `scripts/check-text-wrappers.sh` enforces it in CI.
pub mod bidi;
pub mod corpus;
pub mod field;
pub mod fonts;
pub mod label;
pub mod link;
pub mod markdown;
pub mod markdown_editor;
pub mod markdown_view;
pub mod wrapped;

pub use field::field;
pub use label::{label, label_ltr};
pub use link::link_text;
pub use markdown_editor::markdown_editor;
pub use markdown_view::markdown_view;
pub use wrapped::wrapped;

/// Registers the bundled font. Call once at startup, before any window opens.
pub fn init(cx: &mut gpui_kit::App) {
    let fonts = fonts::bundled().into_iter().map(std::borrow::Cow::Borrowed).collect();
    cx.text_system().add_fonts(fonts).expect("the bundled font loads");
}
