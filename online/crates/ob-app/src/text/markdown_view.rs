//! Formatted Markdown (task notes, chat messages, doc pages). Each block takes its own direction;
//! in a right-to-left block the list marker, checkbox and quote bar sit on the right, and bold,
//! links and code keep their style inside a right-to-left row.
use gpui_bidi::paragraph::{RtlLayout, RtlText};
use gpui_kit::{
    AnyElement, FontStyle, FontWeight, HighlightStyle, Hsla, IntoElement, ParentElement, SharedString,
    StrikethroughStyle, Styled, UnderlineStyle, div, hsla, prelude::FluentBuilder as _, px, rems,
};

use super::bidi::Dir;
use super::markdown::{Block, BlockKind, Inline, Marker, parse};

/// Colors the view uses. The app passes its theme's; tests use the defaults.
#[derive(Clone, Copy)]
pub struct MarkdownColors {
    pub link: Hsla,
    pub code_background: Hsla,
    pub quote_bar: Hsla,
    pub muted: Hsla,
}

impl Default for MarkdownColors {
    fn default() -> Self {
        Self {
            link: hsla(0.6, 0.8, 0.45, 1.0),
            code_background: hsla(0.0, 0.0, 0.5, 0.15),
            quote_bar: hsla(0.0, 0.0, 0.6, 1.0),
            muted: hsla(0.0, 0.0, 0.45, 1.0),
        }
    }
}

/// Formatted Markdown.
pub fn markdown_view(source: &str) -> MarkdownView {
    markdown_view_with(source, MarkdownColors::default())
}

pub fn markdown_view_with(source: &str, colors: MarkdownColors) -> MarkdownView {
    let mut probes = Vec::new();
    let blocks = parse(source).into_iter().map(|b| block(b, colors, &mut probes)).collect();
    MarkdownView { blocks, probes }
}

/// Where a block's parts were laid out: its marker (for list items), its text, and its quote bar.
#[derive(Clone)]
pub struct BlockProbe {
    pub rtl: bool,
    pub marker: Option<RtlLayout>,
    /// The marker as drawn (`•`, `☐`, `1.`).
    pub marker_text: Option<String>,
    pub body: RtlLayout,
    pub quote_bar: Option<std::rc::Rc<std::cell::Cell<Option<gpui_kit::Bounds<gpui_kit::Pixels>>>>>,
}

pub struct MarkdownView {
    blocks: Vec<AnyElement>,
    probes: Vec<BlockProbe>,
}

impl MarkdownView {
    /// The layout handles of each block, for hit-testing links and for tests.
    pub fn probes(&self) -> Vec<BlockProbe> {
        self.probes.clone()
    }
}

impl IntoElement for MarkdownView {
    type Element = AnyElement;
    fn into_element(self) -> AnyElement {
        div().flex().flex_col().gap(px(6.)).w_full().children(self.blocks).into_any_element()
    }
}

fn highlights(inline: &Inline, colors: MarkdownColors) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let mut out: Vec<(std::ops::Range<usize>, HighlightStyle)> = inline
        .spans
        .iter()
        .map(|(range, span)| {
            let mut h = HighlightStyle::default();
            if span.bold {
                h.font_weight = Some(FontWeight::BOLD);
            }
            if span.italic {
                h.font_style = Some(FontStyle::Italic);
            }
            if span.code {
                h.background_color = Some(colors.code_background);
            }
            if span.strike {
                h.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: None });
            }
            if span.link {
                h.color = Some(colors.link);
                h.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(colors.link), wavy: false });
            }
            (range.clone(), h)
        })
        .collect();
    out.sort_by_key(|(r, _)| r.start);
    out
}

fn text(inline: Inline, dir: Dir, colors: MarkdownColors) -> RtlText {
    let hl = highlights(&inline, colors);
    let links = inline.links.iter().map(|(r, _)| r.clone()).collect();
    let text = if inline.text.is_empty() { " ".to_string() } else { inline.text };
    RtlText::new(SharedString::from(text)).with_base_rtl(dir.is_rtl()).with_highlights(hl).with_pointer_ranges(links)
}

fn marker_text(marker: &Marker) -> &'static str {
    match marker {
        Marker::Bullet => "•",
        Marker::Task(false) => "☐",
        Marker::Task(true) => "☑",
        Marker::Number(_) => "",
    }
}

fn block(b: Block, colors: MarkdownColors, probes: &mut Vec<BlockProbe>) -> AnyElement {
    let rtl = b.dir.is_rtl();
    let body_text = text(b.inline.clone(), b.dir, colors);
    let mut probe =
        BlockProbe { rtl, marker: None, marker_text: None, body: body_text.layout().clone(), quote_bar: None };
    let mut body_text = Some(body_text);
    let mut take = || body_text.take().expect("one body");
    let body: AnyElement = match b.kind {
        BlockKind::Heading(level) => {
            let size = match level {
                1 => rems(1.5),
                2 => rems(1.3),
                3 => rems(1.15),
                _ => rems(1.0),
            };
            div().w_full().text_size(size).font_weight(FontWeight::SEMIBOLD).child(take()).into_any_element()
        }
        BlockKind::Paragraph => div().w_full().child(take()).into_any_element(),
        BlockKind::Item { marker, depth } => {
            let label = match &marker {
                // Written in the order it shows: a right-to-left item reads its number first, so
                // the period sits on its left (".1", as a browser draws an RTL list). Digits and a
                // period have no direction of their own, so every platform lays this out as given.
                Marker::Number(n) if rtl => format!(".{n}"),
                Marker::Number(n) => format!("{n}."),
                m => marker_text(m).to_string(),
            };
            let done = matches!(marker, Marker::Task(true));
            probe.marker_text = Some(label.clone());
            let marker_el = RtlText::new(SharedString::from(label)).with_base_rtl(rtl);
            probe.marker = Some(marker_el.layout().clone());
            // The marker sits on the side the item reads from.
            div()
                .w_full()
                .flex()
                .when(rtl, |d| d.flex_row_reverse())
                .gap(px(6.))
                .when(rtl, |d| d.pr(px(16. * (depth.saturating_sub(1)) as f32)))
                .when(!rtl, |d| d.pl(px(16. * (depth.saturating_sub(1)) as f32)))
                .child(div().flex_none().min_w(px(14.)).text_color(colors.muted).child(marker_el))
                .child(div().flex_1().min_w_0().when(done, |d| d.text_color(colors.muted)).child(take()))
                .into_any_element()
        }
        BlockKind::Code { .. } => div()
            .w_full()
            .p(px(8.))
            .rounded(px(6.))
            .bg(colors.code_background)
            .font_family("monospace")
            .child(super::wrapped::wrapped(b.inline.text))
            .into_any_element(),
        BlockKind::Rule => div().w_full().h(px(1.)).bg(colors.quote_bar).into_any_element(),
    };
    if b.quote == 0 {
        probes.push(probe);
        return body;
    }
    // The quote bar on the side the quote reads from.
    let bar_bounds = std::rc::Rc::new(std::cell::Cell::new(None));
    probe.quote_bar = Some(bar_bounds.clone());
    probes.push(probe);
    let bar = div()
        .flex_none()
        .w(px(3.))
        .rounded(px(2.))
        .bg(colors.quote_bar)
        .h_full()
        .min_h(px(18.))
        .child(gpui_kit::canvas(move |bounds, _, _| bar_bounds.set(Some(bounds)), |_, _, _, _| {}).size_full());
    div()
        .w_full()
        .flex()
        .when(rtl, |d| d.flex_row_reverse())
        .gap(px(8.))
        .child(bar)
        .child(div().flex_1().min_w_0().text_color(colors.muted).child(body))
        .into_any_element()
}
