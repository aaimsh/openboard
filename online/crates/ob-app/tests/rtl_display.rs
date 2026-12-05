//! The Arabic gate's display checks (D1–D8), through the five wrappers, on the platform's real
//! text system with the bundled font.
mod common;

use std::cell::RefCell;
use std::rc::Rc;

use common::{FONT, open_window, real_text_cx};
use gpui_bidi::paragraph::RtlLayout;
use gpui_kit::{
    AppContext, Context, IntoElement, ParentElement, Pixels, Render, Styled, TestAppContext, TextRun, Window, black,
    div, font, px, size, test::TestWindowExt,
};
use ob_app::text::{
    corpus, label,
    label::LabelProbe,
    markdown_view::{BlockProbe, markdown_view},
    wrapped,
};

#[derive(Default)]
struct Probes {
    label: Option<LabelProbe>,
    wrapped: Vec<RtlLayout>,
    markdown: Vec<BlockProbe>,
}

struct Display {
    label: String,
    label_width: Pixels,
    text: String,
    markdown: String,
    probes: Rc<RefCell<Probes>>,
}

impl Render for Display {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let l = label(self.label.clone());
        let w = wrapped(self.text.clone());
        let m = markdown_view(&self.markdown);
        *self.probes.borrow_mut() = Probes { label: Some(l.probe()), wrapped: w.layouts(), markdown: m.probes() };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .font_family(FONT)
            .text_size(px(16.))
            .child(div().w(self.label_width).child(l))
            .child(div().w(px(260.)).child(w))
            .child(div().w(px(360.)).child(m))
    }
}

struct Screen {
    cx: TestAppContext,
    probes: Rc<RefCell<Probes>>,
}

fn show(label_text: &str, label_width: f32, text: &str, markdown: &str) -> Screen {
    let mut cx = real_text_cx();
    cx.update(gpui_kit::init);
    let probes = Rc::new(RefCell::new(Probes::default()));
    let p = probes.clone();
    let (window, _) = open_window(&mut cx, size(px(720.), px(900.)), |_, cx| {
        cx.new(|_| Display {
            label: label_text.into(),
            label_width: px(label_width),
            text: text.into(),
            markdown: markdown.into(),
            probes: p,
        })
    });
    cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).unwrap();
    Screen { cx, probes }
}

fn x_of(layout: &RtlLayout, offset: usize) -> f32 {
    f32::from(layout.position_for_index(offset).expect("laid out").x)
}

fn y_of(layout: &RtlLayout, offset: usize) -> f32 {
    f32::from(layout.position_for_index(offset).expect("laid out").y)
}

#[test]
fn d1_letters_join() {
    let mut cx = real_text_cx();
    let window = cx.add_empty_window();
    window.update(|window, _| {
        let shape = |t: &str| {
            let run = TextRun {
                len: t.len(),
                font: font(FONT),
                color: black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(t.to_string().into(), px(16.), &[run], None);
            line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| g.id)).collect::<Vec<_>>()
        };
        // A joined word uses contextual forms: its glyphs differ from the letters alone.
        let word = shape("تصميم");
        let alone: Vec<_> = "تصميم".chars().flat_map(|c| shape(&c.to_string())).collect();
        let word: Vec<u32> = word.iter().map(|g| g.0).collect();
        let alone: Vec<u32> = alone.iter().map(|g| g.0).collect();
        let joined = word.iter().filter(|g| !alone.contains(g)).count();
        assert!(joined >= 3, "letters in a word take joined forms: {word:?} vs {alone:?}");
        // Lam-alef becomes one glyph.
        assert_eq!(shape("لا").len(), 1, "lam-alef is a ligature");
        // Tashkeel are drawn: marks add glyphs.
        assert!(shape(corpus::TASHKEEL).len() > shape("محمد يكتب الدرس").len(), "marks are drawn");
    });
}

#[test]
fn d2_direction_follows_the_first_strong_letter() {
    let text = format!("{}\n{}\n{}", corpus::PURE_ARABIC, corpus::ENGLISH_WITH_ARABIC, corpus::ARABIC_DIGITS);
    let s = show("x", 200., &text, "");
    let p = s.probes.borrow();
    let [ar, en, digits] = [&p.wrapped[0], &p.wrapped[1], &p.wrapped[2]];
    // An Arabic paragraph starts at the right, an English one at the left.
    assert!(x_of(ar, 0) > x_of(ar, corpus::PURE_ARABIC.len()), "Arabic reads from the right");
    assert!(x_of(en, 0) < x_of(en, corpus::ENGLISH_WITH_ARABIC.len()), "English reads from the left");
    assert!(x_of(digits, 0) > x_of(digits, corpus::ARABIC_DIGITS.len()));
    let _ = &s.cx;
}

#[test]
fn d3_wrapped_rows_read_top_to_bottom() {
    let s = show("x", 200., corpus::LONG_PARAGRAPH, "");
    let p = s.probes.borrow();
    let l = &p.wrapped[0];
    let words: Vec<usize> = corpus::LONG_PARAGRAPH.match_indices(' ').map(|(i, _)| i + 1).collect();
    let ys: Vec<f32> = words.iter().map(|&o| y_of(l, o)).collect();
    let rows = {
        let mut r = ys.clone();
        r.dedup();
        r.len()
    };
    assert!(rows >= 3, "wraps to 3+ rows");
    assert!(ys.windows(2).all(|w| w[1] >= w[0]), "each later word is on the same row or below");
    // The first word is on the top row, at its right end.
    assert!(y_of(l, 0) < y_of(l, corpus::LONG_PARAGRAPH.len()));
}

#[test]
fn d4_latin_ids_and_numbers_keep_their_order() {
    let s = show("x", 200., corpus::ARABIC_WITH_ID, "");
    let p = s.probes.borrow();
    let l = &p.wrapped[0];
    let text = corpus::ARABIC_WITH_ID;
    for word in ["WEB-12", "https://example.com/a?b=1"] {
        let at = text.find(word).unwrap();
        // Each character's box, left edge.
        let xs: Vec<f32> = (at..at + word.len())
            .filter(|i| text.is_char_boundary(*i))
            .map(|i| f32::from(l.rects_for_range(i..i + 1)[0].left()))
            .collect();
        if y_of(l, at) != y_of(l, at + word.len() - 1) {
            continue;
        }
        assert!(xs.windows(2).all(|w| w[1] > w[0]), "{word} reads left to right inside Arabic: {xs:?}");
    }
    // The Arabic around it still reads right to left.
    assert!(x_of(l, 0) > x_of(l, text.find("على").unwrap()));
}

#[test]
fn d6_truncation_keeps_the_beginning() {
    let s = show(corpus::PURE_ARABIC, 70., "", "");
    let shown = s.probes.borrow().label.as_ref().unwrap().shown().unwrap();
    assert!(shown.ends_with('…'), "{shown}");
    let kept = shown.trim_end_matches('…');
    assert!(!kept.is_empty() && corpus::PURE_ARABIC.starts_with(kept), "kept {kept:?}");
    let s = show(corpus::ENGLISH_WITH_ARABIC, 90., "", "");
    let shown = s.probes.borrow().label.as_ref().unwrap().shown().unwrap();
    assert!(corpus::ENGLISH_WITH_ARABIC.starts_with(shown.trim_end_matches('…')), "{shown}");
    // A label that fits is untouched.
    let s = show(corpus::PURE_ARABIC, 400., "", "");
    assert_eq!(s.probes.borrow().label.as_ref().unwrap().shown().unwrap(), corpus::PURE_ARABIC);
}

/// Where the glyphs of `range` sit: the middle of their rectangles.
fn center_of(layout: &RtlLayout, range: std::ops::Range<usize>) -> f32 {
    let rects = layout.rects_for_range(range);
    assert!(!rects.is_empty(), "laid out");
    let left = rects.iter().map(|r| f32::from(r.origin.x)).fold(f32::MAX, f32::min);
    let right = rects.iter().map(|r| f32::from(r.origin.x + r.size.width)).fold(f32::MIN, f32::max);
    (left + right) / 2.
}

#[test]
fn d7_a_numbered_item_reads_its_number_first() {
    // Right to left, the number comes first and its period after it, on its left (".1", as a
    // browser draws an RTL list); left to right it is "1.".
    let s = show("x", 200., "", &format!("{}\n\n1. First item", corpus::MARKDOWN));
    let p = s.probes.borrow();
    let (mut rtl, mut ltr) = (0, 0);
    for b in &p.markdown {
        let (Some(marker), Some(text)) = (&b.marker, &b.marker_text) else { continue };
        let Some(digit) = text.find(|c: char| c.is_ascii_digit()) else { continue };
        let period = text.find('.').expect("a period");
        let (dx, px_) = (center_of(marker, digit..digit + 1), center_of(marker, period..period + 1));
        if b.rtl {
            assert!(dx > px_, "an Arabic item's number is right of its period ({text:?})");
            rtl += 1;
        } else {
            assert!(dx < px_, "an English item's number is left of its period ({text:?})");
            ltr += 1;
        }
    }
    assert_eq!((rtl, ltr), (2, 1), "both Arabic items and the English one were checked");
}

#[test]
fn d7_list_markers_and_quote_bars_sit_on_the_reading_side() {
    let s = show("x", 200., "", &format!("{}\n\n- English item\n\n> English quote", corpus::MARKDOWN));
    let p = s.probes.borrow();
    let mut items = 0;
    let mut quotes = 0;
    for b in &p.markdown {
        if let Some(marker) = &b.marker {
            let mx = x_of(marker, 0);
            let bx = x_of(&b.body, 0);
            if b.rtl {
                assert!(mx > bx, "an Arabic item's marker is right of its text");
            } else {
                assert!(mx < bx, "an English item's marker is left of its text");
            }
            items += 1;
        }
        if let Some(bar) = &b.quote_bar {
            let bar = bar.get().expect("bar painted");
            let bx = x_of(&b.body, 0);
            if b.rtl {
                assert!(f32::from(bar.left()) > bx, "an Arabic quote's bar is on the right");
            } else {
                assert!(f32::from(bar.right()) < bx, "an English quote's bar is on the left");
            }
            quotes += 1;
        }
    }
    assert!(items >= 7 && quotes == 2, "{items} items, {quotes} quotes");
}

#[test]
fn table_columns_run_from_the_side_the_table_reads_from() {
    let s = show(
        "x",
        200.,
        "",
        "| Page | Owner |\n|---|---|\n| About | رامي |\n\n| الصفحة | المسؤول |\n|---|---|\n| من نحن | Rami |",
    );
    let p = s.probes.borrow();
    // One probe per cell, header first: Page, Owner, About, رامي; الصفحة, المسؤول, من نحن, Rami.
    let cells: Vec<(f32, bool)> = p.markdown.iter().map(|b| (x_of(&b.body, 0), b.rtl)).collect();
    assert_eq!(cells.len(), 8, "{} probes", cells.len());
    let x = |n: usize| cells[n].0;
    assert!(x(0) < x(1), "an English table's first column is on the left");
    assert!(x(4) > x(5), "an Arabic table's first column is on the right");
    assert!(x(6) > x(7));
    let rtl: Vec<bool> = cells.iter().map(|c| c.1).collect();
    assert_eq!(rtl, [false, false, false, true, true, true, true, false], "each cell reads its own way");
}

#[test]
fn d8_the_bundled_font_is_used() {
    let mut cx = real_text_cx();
    let window = cx.add_empty_window();
    window.update(|window, _| {
        let ts = window.text_system();
        let id = ts.resolve_font(&font(FONT));
        let text = corpus::ARABIC_WITH_ID;
        let run = TextRun {
            len: text.len(),
            font: font(FONT),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = ts.shape_line(text.into(), px(16.), &[run], None);
        assert!(
            line.runs.iter().all(|r| r.font_id == id),
            "every glyph, Arabic and Latin, comes from the bundled font"
        );
    });
}

#[test]
fn d9_harakat_sit_above_their_letters() {
    // Shapers give a mark's vertical offset; a platform that reads it with the wrong sign draws
    // fatha, damma, shadda and sukun down inside the letters (seen on macOS: Core Text's offsets
    // point up, GPUI's point down).
    let mut cx = real_text_cx();
    let window = cx.add_empty_window();
    window.update(|window, _| {
        let text = corpus::TASHKEEL;
        let run = TextRun {
            len: text.len(),
            font: font(FONT),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window.text_system().shape_line(text.into(), px(16.), &[run], None);
        let ys: Vec<f32> = line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| f32::from(g.position.y))).collect();
        let highest = ys.iter().copied().fold(f32::INFINITY, f32::min);
        let lowest = ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(highest < -2.0, "marks are raised above the baseline (highest offset {highest}, all {ys:?})");
        assert!(lowest < 1.5, "no mark in this line sinks below its letter (lowest offset {lowest}, all {ys:?})");
    });
}

/// An email address or link reads left to right even when its name is Arabic: the domain stays
/// after the name, as the prototype's `dir="ltr"` shows it.
#[test]
fn an_email_reads_left_to_right_whatever_its_letters() {
    struct Email {
        ltr: bool,
        probe: Rc<RefCell<Option<LabelProbe>>>,
    }
    impl Render for Email {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let text = "نورة.الحربي@acme.test";
            let l = if self.ltr { ob_app::text::label_ltr(text) } else { label(text) };
            *self.probe.borrow_mut() = Some(l.probe());
            div().size_full().p_4().font_family(FONT).text_size(px(16.)).child(div().w(px(400.)).child(l))
        }
    }
    for ltr in [false, true] {
        let mut cx = real_text_cx();
        cx.update(gpui_kit::init);
        let probe = Rc::new(RefCell::new(None));
        let p = probe.clone();
        let (window, _) = open_window(&mut cx, size(px(480.), px(120.)), |_, cx| cx.new(|_| Email { ltr, probe: p }));
        cx.update_window(window.into(), |_, window, cx| window.render_frame(cx)).unwrap();
        let probe = probe.borrow().clone().expect("drawn");
        let shown = probe.shown().unwrap();
        let name = shown.find('ن').unwrap();
        let domain_end = shown.rfind('t').unwrap();
        let (name_x, domain_x) = (probe.x_of(name).unwrap(), probe.x_of(domain_end).unwrap());
        if ltr {
            assert!(domain_x > name_x, "the domain follows the name on the right: {domain_x} > {name_x}");
        } else {
            assert!(domain_x < name_x, "plain user text takes the Arabic direction: {domain_x} < {name_x}");
        }
    }
}
