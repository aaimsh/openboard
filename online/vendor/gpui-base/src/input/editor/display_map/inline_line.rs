//! A visual row whose offsets remain in source UTF-8 bytes.
use gpui::{App, Pixels, Point, ShapedLine, SharedString, TextAlign, Window, point, px};
use std::ops::Range;

pub(crate) struct InlineFragment {
    pub(crate) range: Range<usize>,
    pub(crate) x: Pixels,
    pub(crate) width: Pixels,
    pub(crate) text: Option<ShapedLine>,
}

pub(crate) struct InputLine {
    pub(crate) len: usize,
    pub(crate) width: Pixels,
    pub(crate) text: SharedString,
    content: Content,
    /// OpenBoard patch: the visual map of a shaped row that holds right-to-left text. GPUI's
    /// lookups assume offset and x grow together, which reordered glyphs break, so caret,
    /// hit-testing and selection go through this map instead. `None` for rows with no RTL text,
    /// which keep GPUI's own lookups.
    bidi: Option<Box<gpui_bidi::VisualMap>>,
}
// A shaped row is boxed: `ShapedLine` keeps its decoration runs inline, kilobytes
// per row, and a long wrapped line lays out tens of thousands of unshaped rows
// that would otherwise each be that large. Only shaped rows near the viewport
// pay the allocation.
enum Content {
    Text(Box<ShapedLine>),
    Inline(Vec<InlineFragment>),
}
impl From<ShapedLine> for InputLine {
    fn from(line: ShapedLine) -> Self {
        let bidi = has_rtl(&line.text).then(|| Box::new(gpui_bidi::shaped::map_of(&line, line.len)));
        Self {
            len: line.len,
            width: line.width,
            text: line.text.clone(),
            content: Content::Text(Box::new(line)),
            bidi,
        }
    }
}

/// Whether `text` holds a right-to-left letter (Hebrew, Arabic and their presentation forms).
pub(crate) fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            unicode_bidi::bidi_class(c),
            unicode_bidi::BidiClass::R | unicode_bidi::BidiClass::AL
        )
    })
}
impl InputLine {
    pub(crate) fn inline(text: SharedString, fragments: Vec<InlineFragment>) -> Self {
        let width = fragments.last().map_or(px(0.), |f| f.x + f.width);
        Self {
            len: text.len(),
            text,
            width,
            content: Content::Inline(fragments),
            bidi: None,
        }
    }
    /// A row away from the viewport, keeping its length without being shaped.
    ///
    /// It has no glyphs and no width: it is never painted where it can be seen, and only its
    /// length is needed to place the rows after it.
    pub(crate) fn unshaped(len: usize) -> Self {
        Self {
            len,
            width: px(0.),
            text: SharedString::default(),
            content: Content::Inline(Vec::new()),
            bidi: None,
        }
    }
    /// The visual map of this row, when it holds right-to-left text.
    pub(crate) fn bidi(&self) -> Option<&gpui_bidi::VisualMap> {
        self.bidi.as_deref()
    }

    /// The `(start x, end x)` stretches that show the row-local byte range `range`. A range across
    /// a direction change can need more than one.
    pub(crate) fn rects_for_range(&self, range: std::ops::Range<usize>) -> Vec<(Pixels, Pixels)> {
        match &self.bidi {
            Some(map) => map
                .rects_for_range(range)
                .into_iter()
                .map(|(a, b)| (px(a), px(b)))
                .collect(),
            None => vec![(self.x_for_index(range.start), self.x_for_index(range.end))],
        }
    }

    pub(crate) fn x_for_index(&self, ix: usize) -> Pixels {
        if let Some(map) = &self.bidi {
            return px(map.x_for_index(ix));
        }
        match &self.content {
            Content::Text(line) => line.x_for_index(ix),
            Content::Inline(fragments) => {
                for f in fragments {
                    if ix < f.range.end {
                        return f.x
                            + f.text.as_ref().map_or(
                                if ix <= f.range.start { px(0.) } else { f.width },
                                |line| line.x_for_index(ix.saturating_sub(f.range.start)),
                            );
                    }
                }
                self.width
            }
        }
    }
    pub(crate) fn closest_index_for_x(&self, x: Pixels) -> usize {
        if let Some(map) = &self.bidi {
            return map.index_for_x(f32::from(x));
        }
        match &self.content {
            Content::Text(line) => line.closest_index_for_x(x),
            Content::Inline(fragments) => {
                for f in fragments {
                    if x <= f.x + f.width {
                        return f.text.as_ref().map_or(
                            if x - f.x < f.width / 2. {
                                f.range.start
                            } else {
                                f.range.end
                            },
                            |line| f.range.start + line.closest_index_for_x(x - f.x),
                        );
                    }
                }
                self.len
            }
        }
    }
    pub(crate) fn index_for_x(&self, x: Pixels) -> Option<usize> {
        if let Some(map) = &self.bidi {
            return (x >= px(0.) && x <= self.width).then(|| map.index_for_x(f32::from(x)));
        }
        match &self.content {
            Content::Text(line) => line.index_for_x(x),
            Content::Inline(_) => {
                (x >= px(0.) && x <= self.width).then(|| self.closest_index_for_x(x))
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_pass(pos, height, align, width, false, window, cx);
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_background(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.paint_pass(pos, height, align, width, true, window, cx);
    }
    #[allow(clippy::too_many_arguments)]
    fn paint_pass(
        &self,
        pos: Point<Pixels>,
        height: Pixels,
        align: TextAlign,
        width: Option<Pixels>,
        background: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let paint = |line: &ShapedLine, pos, align, width, window: &mut Window, cx: &mut App| {
            if background {
                let _ = line.paint_background(pos, height, align, width, window, cx);
            } else {
                let _ = line.paint(pos, height, align, width, window, cx);
            }
        };
        match &self.content {
            Content::Text(line) => paint(line, pos, align, width, window, cx),
            Content::Inline(fragments) => {
                let remaining = (width.unwrap_or(self.width) - self.width).max(px(0.));
                let offset = match align {
                    TextAlign::Right => remaining,
                    TextAlign::Center => remaining / 2.,
                    _ => px(0.),
                };
                for f in fragments {
                    if let Some(line) = &f.text {
                        paint(
                            line,
                            pos + point(offset + f.x, px(0.)),
                            TextAlign::Left,
                            None,
                            window,
                            cx,
                        );
                    }
                }
            }
        }
    }
}
