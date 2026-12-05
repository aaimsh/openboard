//! A single line of user text: a task title on a card, a project or channel name in the sidebar.
//! It takes its direction from its first strong letter, sits at the edge it reads from, and when
//! it does not fit it is cut at the end of its reading order, so the beginning always shows.
use std::cell::RefCell;
use std::rc::Rc;

use gpui_bidi::paragraph::{Row, layout_rows, paint_row};
use gpui_kit::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels, Point,
    SharedString, Size, TextRun, Window, px,
};

use super::bidi::{Dir, paragraph_dir, strip_controls};

/// One line of user text.
pub fn label(text: impl Into<SharedString>) -> UserLabel {
    let text: SharedString = text.into();
    // A title is one line: line breaks become spaces, and pasted direction overrides go.
    let clean = strip_controls(&text.replace('\n', " "));
    UserLabel { dir: paragraph_dir(&clean), text: clean.into(), laid: Rc::default() }
}

/// One line that always reads left to right, whatever its letters: an email address or a link.
/// A left-to-right mark in front makes the line's direction left to right, so an address with an
/// Arabic name keeps "@example.com" after the name.
pub fn label_ltr(text: impl Into<SharedString>) -> UserLabel {
    let text: SharedString = text.into();
    let clean = strip_controls(&text.replace('\n', " "));
    UserLabel { dir: Dir::Ltr, text: format!("{LRM}{clean}").into(), laid: Rc::default() }
}

/// U+200E LEFT-TO-RIGHT MARK: a strong left-to-right character with no glyph.
const LRM: char = '\u{200E}';

pub struct UserLabel {
    text: SharedString,
    dir: Dir,
    laid: Rc<RefCell<Option<Laid>>>,
}

struct Laid {
    row: Row,
    shown: SharedString,
    line_height: Pixels,
    width: Option<Pixels>,
}

impl UserLabel {
    /// A handle that reports what was shown after layout. For tests.
    pub fn probe(&self) -> LabelProbe {
        LabelProbe(self.laid.clone())
    }
}

#[derive(Clone)]
pub struct LabelProbe(Rc<RefCell<Option<Laid>>>);

impl LabelProbe {
    pub fn shown(&self) -> Option<String> {
        self.0.borrow().as_ref().map(|l| l.shown.to_string())
    }

    /// Where a caret before byte `offset` of the shown text sits, from the line's left edge.
    pub fn x_of(&self, offset: usize) -> Option<f32> {
        self.0.borrow().as_ref().map(|l| l.row.map.x_for_index(offset))
    }
}

fn shape(text: &str, style: &TextRun, font_size: Pixels, window: &Window) -> Row {
    let run = TextRun { len: text.len(), ..style.clone() };
    layout_rows(text, &[run], None, font_size, window).pop().expect("one row")
}

/// The longest beginning of `text` that, with an ellipsis, fits `width`.
fn fit(text: &str, width: Pixels, style: &TextRun, font_size: Pixels, window: &Window) -> (String, Row) {
    let full = shape(text, style, font_size, window);
    if full.width <= width {
        return (text.to_string(), full);
    }
    // Cut points: after each letter with its marks.
    let cuts: Vec<usize> = text
        .char_indices()
        .filter(|(_, c)| unicode_bidi::bidi_class(*c) != unicode_bidi::BidiClass::NSM)
        .map(|(i, _)| i)
        .skip(1)
        .collect();
    let candidate = |n: usize| format!("{}…", text[..cuts[n]].trim_end());
    let (mut lo, mut hi) = (0usize, cuts.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if shape(&candidate(mid - 1), style, font_size, window).width <= width { lo = mid } else { hi = mid - 1 }
    }
    let shown = if lo == 0 { "…".to_string() } else { candidate(lo - 1) };
    let row = shape(&shown, style, font_size, window);
    (shown, row)
}

impl Element for UserLabel {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, ()) {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = window.pixel_snap(style.line_height.to_pixels(font_size.into(), window.rem_size()));
        let run = style.to_run(self.text.len());
        let text = self.text.clone();
        let laid = self.laid.clone();
        let id = window.request_measured_layout(Default::default(), move |known, available, window, _| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            if let Some(l) = laid.borrow().as_ref()
                && l.width == width
            {
                return Size { width: l.row.width.min(width.unwrap_or(l.row.width)), height: l.line_height };
            }
            let (shown, row) = match width {
                Some(w) => fit(&text, w, &run, font_size, window),
                None => (text.to_string(), shape(&text, &run, font_size, window)),
            };
            let size = Size { width: row.width, height: line_height };
            *laid.borrow_mut() = Some(Laid { row, shown: shown.into(), line_height, width });
            size
        });
        (id, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let laid = self.laid.borrow();
        let Some(l) = laid.as_ref() else { return };
        // Start at the edge the text reads from.
        let x = if self.dir.is_rtl() { bounds.right() - l.row.width } else { bounds.left() };
        paint_row(&l.row, Point { x: x.max(bounds.left() - px(0.)), y: bounds.top() }, l.line_height, window, cx);
    }
}
