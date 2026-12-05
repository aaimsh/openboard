//! The Arabic gate's editing checks (E1–E8), on the platform's real text system.
//!
//! These read caret and hit-testing back through the same `InputHandler` protocol the operating
//! system's input methods use, so they test what users get, independent of the font's metrics.
mod common;

use common::{open_window, real_text_cx};
use gpui_kit::{
    AppContext, Context, ElementId, ElementInputHandler, Entity, InputHandler, IntoElement, ParentElement, Pixels,
    Render, Styled, TestAppContext, Window, WindowHandle,
    base::Root,
    component::input::{Input, InputState, Textarea, TextareaState},
    div, point, px, size,
    test::TestWindowExt,
};
use ob_app::text::corpus;

struct Fields {
    input: Entity<InputState>,
    textarea: Entity<TextareaState>,
}

impl Render for Fields {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .font_family(common::FONT)
            .child(Input::new(&self.input).w(px(560.)))
            .child(Textarea::new(&self.textarea).w(px(260.)).h(px(200.)))
    }
}

const INPUT: usize = 0;
const TEXTAREA: usize = 1;

struct Lab {
    cx: TestAppContext,
    window: WindowHandle<Root>,
    fields: Entity<Fields>,
}

impl Lab {
    fn new() -> Self {
        let mut cx = real_text_cx();
        cx.update(gpui_kit::init);
        let (window, fields) = open_window(&mut cx, size(px(640.), px(480.)), |window, cx| {
            cx.new(|cx| Fields {
                input: cx.new(|cx| InputState::new(window, cx)),
                textarea: cx.new(|cx| TextareaState::new(window, cx)),
            })
        });
        Self { cx, window, fields }
    }

    fn id(&self, ix: usize) -> ElementId {
        self.cx.read(|cx| {
            let f = self.fields.read(cx);
            if ix == INPUT { ("input", f.input.entity_id()).into() } else { ("input", f.textarea.entity_id()).into() }
        })
    }

    fn with<R>(&mut self, f: impl FnOnce(&mut Window, &mut gpui_kit::App) -> R) -> R {
        self.cx.update_window(self.window.into(), |_, window, cx| f(window, cx)).unwrap()
    }

    /// An input handler over the field's state with the bounds its text was painted in: the same
    /// thing the platform's input methods talk to.
    fn handler(&mut self, ix: usize) -> impl Fn(&mut Window, &mut gpui_kit::App) -> Box<dyn InputHandler> + use<> {
        let fields = self.fields.clone();
        move |_window: &mut Window, cx: &mut gpui_kit::App| {
            let f = fields.read(cx);
            if ix == INPUT {
                let bounds = f.input.read(cx).text_bounds().expect("painted");
                Box::new(ElementInputHandler::new(bounds, f.input.clone())) as Box<dyn InputHandler>
            } else {
                let bounds = f.textarea.read(cx).text_bounds().expect("painted");
                Box::new(ElementInputHandler::new(bounds, f.textarea.clone()))
            }
        }
    }

    /// Focus a field and type `text` into it.
    fn type_into(&mut self, ix: usize, text: &str) {
        let id = self.id(ix);
        self.with(|window, cx| {
            window.click(id.clone(), cx);
            window.press(if cfg!(target_os = "macos") { "cmd-a" } else { "ctrl-a" }, cx);
            window.press("backspace", cx);
            window.input(text, cx);
            window.render_frame(cx);
        });
    }

    fn value(&mut self, ix: usize) -> String {
        let id = self.id(ix);
        self.with(|window, _| window.find(id).value().unwrap_or_default().to_string())
    }

    /// The caret's bounds at a UTF-8 offset, in window coordinates.
    fn caret(&mut self, ix: usize, text: &str, offset: usize) -> gpui_kit::Bounds<Pixels> {
        let u16 = text[..offset].encode_utf16().count();
        let handler = self.handler(ix);
        self.with(|window, cx| handler(window, cx).bounds_for_range(u16..u16, window, cx).expect("caret bounds"))
    }

    fn index_at(&mut self, ix: usize, text: &str, at: gpui_kit::Point<Pixels>) -> usize {
        let handler = self.handler(ix);
        let u16 = self.with(|window, cx| handler(window, cx).character_index_for_point(at, window, cx)).expect("hit");
        utf16_to_utf8(text, u16)
    }

    fn cursor(&mut self, ix: usize, text: &str) -> usize {
        let handler = self.handler(ix);
        let sel =
            self.with(|window, cx| handler(window, cx).selected_text_range(false, window, cx)).expect("selection");
        utf16_to_utf8(text, sel.range.end)
    }

    fn set_cursor(&mut self, ix: usize, text: &str, offset: usize) {
        let u16 = text[..offset].encode_utf16().count();
        let handler = self.handler(ix);
        self.with(|window, cx| {
            let mut h = handler(window, cx);
            // An empty composition placed at the offset moves the caret there.
            h.replace_and_mark_text_in_range(Some(u16..u16), "", Some(0..0), window, cx);
            h.unmark_text(window, cx);
            window.render_frame(cx);
        });
    }

    fn range_rects(&mut self, ix: usize, range: std::ops::Range<usize>) -> Vec<gpui_kit::Bounds<Pixels>> {
        let fields = self.fields.clone();
        self.cx.read(|cx| {
            let f = fields.read(cx);
            if ix == INPUT { f.input.read(cx).range_rects(range) } else { f.textarea.read(cx).range_rects(range) }
        })
    }

    fn press(&mut self, key: &str) {
        self.with(|window, cx| {
            window.press(key, cx);
            window.render_frame(cx);
        });
    }
}

fn utf16_to_utf8(text: &str, u16: usize) -> usize {
    let mut n = 0;
    for (i, c) in text.char_indices() {
        if n >= u16 {
            return i;
        }
        n += c.len_utf16();
    }
    text.len()
}

/// Caret stops: every char boundary that is not inside a grapheme (a letter and its marks).
/// Every letter boundary, ligatures (lam-alef, the font's shin-ra) included.
fn stops(text: &str) -> Vec<usize> {
    let mut v: Vec<usize> = text
        .char_indices()
        .filter(|(_, c)| unicode_bidi::bidi_class(*c) != unicode_bidi::BidiClass::NSM)
        .map(|(i, _)| i)
        .collect();
    v.push(text.len());
    v
}

#[test]
fn e1_typing_and_backspace_give_the_right_string() {
    let mut lab = Lab::new();
    for ix in [INPUT, TEXTAREA] {
        lab.type_into(ix, corpus::TASHKEEL);
        assert_eq!(lab.value(ix), corpus::TASHKEEL);
        lab.press("backspace");
        let mut expected = corpus::TASHKEEL.to_string();
        expected.pop();
        assert_eq!(lab.value(ix), expected, "Backspace removes the last character typed (a mark)");
    }
}

#[test]
fn e2_alignment_follows_the_first_letter() {
    let mut lab = Lab::new();
    for ix in [INPUT, TEXTAREA] {
        let field = lab.id(ix);
        let bounds = lab.with(|w, _| w.find(field.clone()).bounds());
        lab.type_into(ix, corpus::PURE_ARABIC);
        let start = lab.caret(ix, corpus::PURE_ARABIC, 0);
        assert!(
            start.origin.x > bounds.center().x,
            "field {ix}: an Arabic paragraph starts on the right ({start:?} in {bounds:?})"
        );
        lab.type_into(ix, corpus::ENGLISH_WITH_ARABIC);
        let start = lab.caret(ix, corpus::ENGLISH_WITH_ARABIC, 0);
        assert!(start.origin.x < bounds.center().x, "field {ix}: an English paragraph starts on the left");
    }
}

/// Mixed lines the editing checks run on: Arabic with an id, English with Arabic, Arabic ending
/// in an id, digits.
const MIXED: &[&str] = &["راجع WEB-12 اليوم", "Ship the تصميم page", "تم WEB-12", "المهمة ١٢٣ اليوم", "لا إله"];

/// Each stop's caret x on screen.
fn caret_xs(lab: &mut Lab, ix: usize, text: &str) -> Vec<(usize, f32)> {
    stops(text).into_iter().map(|o| (o, f32::from(lab.caret(ix, text, o).origin.x))).collect()
}

#[test]
fn e3_caret_sits_at_the_correct_edge() {
    let mut lab = Lab::new();
    let text = "راجع WEB-12 اليوم";
    for ix in [INPUT, TEXTAREA] {
        lab.type_into(ix, text);
        let xs = caret_xs(&mut lab, ix, text);
        let web = text.find("WEB").unwrap();
        let web_end = web + "WEB-12".len();
        for pair in xs.windows(2) {
            let ((a, xa), (b, xb)) = (pair[0], pair[1]);
            // An offset where the direction changes takes the paragraph's side (the strong
            // caret), so pairs that cross a change are checked by the uniqueness test below.
            if a > web && b < web_end {
                assert!(xb > xa, "field {ix}: inside WEB-12 the caret moves right ({a}:{xa} -> {b}:{xb})");
            } else if b <= web || a > web_end {
                assert!(xb < xa, "field {ix}: inside Arabic the caret moves left ({a}:{xa} -> {b}:{xb})");
            }
        }
        // The first offset of an Arabic paragraph is its right end; after the id the caret takes
        // the Arabic side (right of the id's last digit when typing on in Arabic).
        let right = xs.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert_eq!(xs[0].1, right, "field {ix}: offset 0 is the rightmost caret");
    }
    for text in MIXED {
        for ix in [INPUT, TEXTAREA] {
            lab.type_into(ix, text);
            let mut xs: Vec<f32> = caret_xs(&mut lab, ix, text).into_iter().map(|p| p.1).collect();
            xs.sort_by(f32::total_cmp);
            let n = xs.len();
            xs.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            assert_eq!(xs.len(), n, "field {ix}: every caret stop in {text:?} has its own place");
        }
    }
}

#[test]
fn e4_a_click_lands_in_the_clicked_letter() {
    let mut lab = Lab::new();
    for text in MIXED {
        for ix in [INPUT, TEXTAREA] {
            lab.type_into(ix, text);
            let xs = caret_xs(&mut lab, ix, text);
            let y = lab.caret(ix, text, 0);
            let y = y.origin.y + y.size.height / 2.;
            let mut sorted: Vec<f32> = xs.iter().map(|p| p.1).collect();
            sorted.sort_by(f32::total_cmp);
            for &(offset, x) in &xs {
                // Just inside each neighbouring letter, the click resolves to this caret place.
                for dx in [-1.0f32, 1.0] {
                    let probe = x + dx;
                    if probe < sorted[0] || probe > sorted[sorted.len() - 1] {
                        continue;
                    }
                    let hit = lab.index_at(ix, text, point(px(probe), y));
                    assert_eq!(hit, offset, "field {ix}: {text:?} hit at {probe} (caret {offset} at {x})");
                }
            }
            // A real mouse click a third of the way into each letter puts the caret on that
            // letter's nearer edge.
            let field = lab.id(ix);
            let origin = lab.with(|w, _| w.find(field.clone()).bounds().origin);
            for pair in sorted.windows(2) {
                let (left, right) = (pair[0], pair[1]);
                let probe = left + (right - left) / 3.;
                lab.with(|w, cx| {
                    w.click_at(field.clone(), point(px(probe) - origin.x, y - origin.y), cx);
                    w.render_frame(cx);
                });
                let at = lab.cursor(ix, text);
                let caret = f32::from(lab.caret(ix, text, at).origin.x);
                assert!(
                    (caret - left).abs() < 0.5,
                    "field {ix}: {text:?} click at {probe} put the caret at {caret}, not {left}"
                );
            }
        }
    }
}

#[test]
fn e6_left_and_right_move_visually() {
    let mut lab = Lab::new();
    for text in MIXED {
        for ix in [INPUT, TEXTAREA] {
            lab.type_into(ix, text);
            let mut xs = caret_xs(&mut lab, ix, text);
            xs.sort_by(|a, b| a.1.total_cmp(&b.1));
            // From the rightmost place, Left visits every place in order, then Right comes back.
            let (start, _) = *xs.last().unwrap();
            lab.set_cursor(ix, text, start);
            for k in (0..xs.len() - 1).rev() {
                lab.press("left");
                let at = lab.cursor(ix, text);
                assert_eq!(
                    at,
                    xs[k].0,
                    "field {ix}: {text:?} Left step {} should reach offset {} at x {}",
                    xs.len() - 1 - k,
                    xs[k].0,
                    xs[k].1
                );
            }
            for k in 1..xs.len() {
                lab.press("right");
                let at = lab.cursor(ix, text);
                assert_eq!(at, xs[k].0, "field {ix}: {text:?} Right should reach offset {}", xs[k].0);
            }
        }
    }
}

#[test]
fn e5_selection_covers_exactly_the_selected_glyphs() {
    let mut lab = Lab::new();
    let text = "راجع WEB-12 اليوم";
    for ix in [INPUT, TEXTAREA] {
        lab.type_into(ix, text);
        let x = |lab: &mut Lab, o: usize| f32::from(lab.caret(ix, text, o).origin.x);
        // A pure Arabic word: one stretch from its left edge to its right edge.
        let rects = lab.range_rects(ix, 0..8);
        assert_eq!(rects.len(), 1, "field {ix}: {rects:?}");
        let (l, r) = (f32::from(rects[0].left()), f32::from(rects[0].right()));
        assert!((r - x(&mut lab, 0)).abs() < 0.5 && (l - x(&mut lab, 8)).abs() < 0.5, "field {ix}: {l}..{r}");
        // "ع WE": logically one range, across a direction change, so two stretches: the Arabic
        // letter with the space after it, and the first two letters of the id.
        let web = text.find("WEB").unwrap();
        let mut rects = lab.range_rects(ix, 6..web + 2);
        assert_eq!(rects.len(), 2, "field {ix}: a split range shows as two stretches: {rects:?}");
        rects.sort_by(|a, b| a.left().partial_cmp(&b.left()).unwrap());
        let id_part = (f32::from(rects[0].left()), f32::from(rects[0].right()));
        let arabic_part = (f32::from(rects[1].left()), f32::from(rects[1].right()));
        let w_left = x(&mut lab, text.find(" اليوم").unwrap()); // left of W (strong caret of the space after the id)
        let b_left = x(&mut lab, web + 2);
        assert!(
            (id_part.0 - w_left).abs() < 0.5 && (id_part.1 - b_left).abs() < 0.5,
            "field {ix}: id part {id_part:?}"
        );
        let ain_right = x(&mut lab, 6);
        let space_left = x(&mut lab, web); // right of the id's last digit
        assert!(
            (arabic_part.1 - ain_right).abs() < 0.5 && (arabic_part.0 - space_left).abs() < 0.5,
            "field {ix}: Arabic part {arabic_part:?}, expected {space_left}..{ain_right}"
        );
    }
}

#[test]
fn e7_composing_text_commits_correctly() {
    let mut lab = Lab::new();
    for ix in [INPUT, TEXTAREA] {
        lab.type_into(ix, "مرحبا ");
        let handler = lab.handler(ix);
        lab.with(|window, cx| {
            let mut h = handler(window, cx);
            // An input method composes a word in steps, then commits it.
            h.replace_and_mark_text_in_range(None, "س", Some(1..1), window, cx);
            h.replace_and_mark_text_in_range(None, "سلا", Some(3..3), window, cx);
            assert_eq!(h.marked_text_range(window, cx), Some(6..9));
            h.replace_text_in_range(None, "سلام", window, cx);
            assert_eq!(h.marked_text_range(window, cx), None);
            window.render_frame(cx);
        });
        assert_eq!(lab.value(ix), "مرحبا سلام");
        let text = "مرحبا سلام";
        assert_eq!(lab.cursor(ix, text), text.len(), "field {ix}: the caret follows the committed word");
        // The caret is at the left end of the Arabic line, after the committed word.
        let xs = caret_xs(&mut lab, ix, text);
        let left = xs.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        assert!((xs.last().unwrap().1 - left).abs() < 0.5, "field {ix}: caret at the left end");
    }
}

#[test]
fn e8_editing_holds_on_wrapped_rows() {
    let mut lab = Lab::new();
    let text = corpus::LONG_PARAGRAPH;
    lab.type_into(TEXTAREA, text);
    let stops = stops(text);
    let pos: Vec<(usize, f32, f32)> = stops
        .iter()
        .map(|&o| {
            let c = lab.caret(TEXTAREA, text, o);
            (o, f32::from(c.origin.x), f32::from(c.origin.y))
        })
        .collect();
    let mut rows: Vec<f32> = pos.iter().map(|p| p.2).collect();
    rows.dedup_by(|a, b| (*a - *b).abs() < 0.5);
    assert!(rows.len() >= 3, "the paragraph wraps to 3+ rows: {rows:?}");
    // Rows read top to bottom: logical order never goes back up.
    for w in pos.windows(2) {
        assert!(w[1].2 >= w[0].2 - 0.5, "offset {} is above offset {}", w[1].0, w[0].0);
    }
    // Each row starts at its right end, as an Arabic paragraph does.
    let bounds = lab.with(|_, cx| lab_bounds(cx));
    let _ = bounds;
    for row_y in &rows {
        let row: Vec<&(usize, f32, f32)> = pos.iter().filter(|p| (p.2 - row_y).abs() < 0.5).collect();
        let first = row.first().unwrap();
        let rightmost = row.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        assert!(
            (first.1 - rightmost).abs() < 0.5 || text[first.0..].starts_with("WEB"),
            "row at {row_y} starts at its right end"
        );
    }
    // Clicks land on every row.
    for &(o, x, y) in pos.iter().step_by(7) {
        let hit = lab.index_at(TEXTAREA, text, point(px(x - 0.5), px(y + 8.)));
        let hx = f32::from(lab.caret(TEXTAREA, text, hit).origin.x);
        assert!((hx - x).abs() < 0.5 || hit == o, "click at caret {o} landed at {hit}");
    }
    // Left walks a pure Arabic wrapped paragraph from its start to its end, across rows.
    let pure: String = text.replace("WEB-12 ", "");
    lab.type_into(TEXTAREA, &pure);
    lab.set_cursor(TEXTAREA, &pure, 0);
    let pure_stops = self::stops(&pure);
    for &expected in &pure_stops[1..] {
        lab.press("left");
        let at = lab.cursor(TEXTAREA, &pure);
        assert_eq!(at, expected, "Left in a wrapped Arabic paragraph goes on in reading order");
    }
}

fn lab_bounds(_: &mut gpui_kit::App) {}
