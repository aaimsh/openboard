//! Direction rules for user text. Pure functions, tested without a window.
//!
//! The interface is left to right. Each paragraph of user text takes its direction from its first
//! strong letter (UAX #9 rules P2 and P3); a paragraph with no strong letter follows the one before
//! it, and the first such paragraph is left to right.

use std::ops::Range;

use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

/// The direction of a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Ltr,
    Rtl,
}

impl Dir {
    pub fn is_rtl(self) -> bool {
        self == Dir::Rtl
    }
}

/// The direction of the first strong letter in `text`, if it has one.
pub fn first_strong(text: &str) -> Option<Dir> {
    // Skip isolates as P2 says: characters between an isolate initiator and its matching PDI.
    let mut depth = 0usize;
    for c in text.chars() {
        match bidi_class(c) {
            BidiClass::LRI | BidiClass::RLI | BidiClass::FSI => depth += 1,
            BidiClass::PDI => depth = depth.saturating_sub(1),
            BidiClass::L if depth == 0 => return Some(Dir::Ltr),
            BidiClass::R | BidiClass::AL if depth == 0 => return Some(Dir::Rtl),
            _ => {}
        }
    }
    None
}

/// The direction of a single paragraph: its first strong letter, else left to right.
pub fn paragraph_dir(text: &str) -> Dir {
    first_strong(text).unwrap_or(Dir::Ltr)
}

/// The paragraphs of `text` (split at line breaks) with the direction of each. A paragraph with no
/// strong letter (an empty line, a line of digits) takes the direction of the one before it.
pub fn paragraphs(text: &str) -> Vec<(Range<usize>, Dir)> {
    let mut out = Vec::new();
    let mut previous = Dir::Ltr;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if c == '\n' {
            let dir = first_strong(&text[start..i]).unwrap_or(previous);
            out.push((start..i, dir));
            previous = dir;
            start = i + 1;
        }
    }
    let dir = first_strong(&text[start..]).unwrap_or(previous);
    out.push((start..text.len(), dir));
    out
}

/// Wraps `text` in a first-strong isolate (FSI … PDI), so it takes its own direction and cannot
/// reorder what sits around it. Use it when user text is placed inside interface text, such as a
/// project name in "Moved to {name}".
pub fn isolate(text: &str) -> String {
    format!("\u{2068}{text}\u{2069}")
}

/// Removes the directional formatting characters a user might paste in (embeddings, overrides and
/// isolates), keeping marks (LRM, RLM, ALM). Overrides would let one title reorder the rest of a
/// row.
pub fn strip_controls(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')).collect()
}

/// Whether any character in `text` is right to left.
pub fn has_rtl(text: &str) -> bool {
    text.chars().any(|c| matches!(bidi_class(c), BidiClass::R | BidiClass::AL))
}

/// Visual runs of one line, left to right on screen, as logical byte ranges with their level.
/// `base` fixes the paragraph direction; the caller decides it with [`paragraph_dir`].
pub fn visual_runs(line: &str, base: Dir) -> Vec<(Range<usize>, bool)> {
    if line.is_empty() {
        return Vec::new();
    }
    let level = if base.is_rtl() { Level::rtl() } else { Level::ltr() };
    let info = BidiInfo::new(line, Some(level));
    let para = &info.paragraphs[0];
    let (levels, runs) = info.visual_runs(para, para.range.clone());
    runs.into_iter().map(|r| (r.clone(), levels[r.start].is_rtl())).collect()
}

/// Cuts `text` to at most `max_chars` characters, keeping the beginning in reading order, and adds
/// an ellipsis. Cuts at a grapheme-safe boundary: never between a letter and its marks (tashkeel).
pub fn truncate_start(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut end = 0;
    let mut count = 0;
    let mut iter = text.char_indices().peekable();
    while let Some((i, c)) = iter.next() {
        if count == max_chars {
            break;
        }
        count += 1;
        end = i + c.len_utf8();
        // Keep combining marks with their base letter.
        while let Some(&(j, m)) = iter.peek() {
            if bidi_class(m) == BidiClass::NSM {
                end = j + m.len_utf8();
                iter.next();
            } else {
                break;
            }
        }
    }
    let kept = text[..end].trim_end();
    format!("{kept}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_follows_the_first_strong_letter() {
        assert_eq!(paragraph_dir("تصميم الصفحة"), Dir::Rtl);
        assert_eq!(paragraph_dir("Fix الصفحة"), Dir::Ltr);
        assert_eq!(paragraph_dir("WEB-12 تصميم"), Dir::Ltr);
        assert_eq!(paragraph_dir("12 تصميم"), Dir::Rtl, "digits are weak");
        assert_eq!(paragraph_dir("- [ ] مهمة"), Dir::Rtl, "Markdown markers are neutral");
        assert_eq!(paragraph_dir("١٢٣"), Dir::Ltr, "no strong letter: left to right");
        assert_eq!(paragraph_dir(""), Dir::Ltr);
        assert_eq!(paragraph_dir("\u{2068}Hello\u{2069} مرحبا"), Dir::Rtl, "isolates are skipped");
    }

    #[test]
    fn neutral_paragraphs_follow_the_one_before() {
        let text = "مرحبا\n\n123\nHello\n";
        let dirs: Vec<Dir> = paragraphs(text).into_iter().map(|(_, d)| d).collect();
        assert_eq!(dirs, vec![Dir::Rtl, Dir::Rtl, Dir::Rtl, Dir::Ltr, Dir::Ltr]);
    }

    #[test]
    fn latin_ids_keep_their_order_inside_arabic() {
        let line = "راجع WEB-12 اليوم";
        let runs = visual_runs(line, Dir::Rtl);
        // Three runs: on screen the last Arabic word is leftmost, WEB-12 in the middle, reading LTR.
        let texts: Vec<&str> = runs.iter().map(|(r, _)| &line[r.clone()]).collect();
        assert!(texts.iter().any(|t| t.contains("WEB-12")), "{texts:?}");
        let web = runs.iter().find(|(r, _)| line[r.clone()].contains("WEB")).unwrap();
        assert!(!web.1, "the id run is left to right");
        assert!(runs.first().unwrap().1, "an RTL paragraph starts on the right: leftmost run is its end");
        assert!(line[runs.first().unwrap().0.clone()].contains("اليوم"));
    }

    #[test]
    fn isolate_and_strip() {
        assert_eq!(isolate("مرحبا"), "\u{2068}مرحبا\u{2069}");
        assert_eq!(strip_controls("a\u{202E}b\u{2067}c\u{200F}"), "abc\u{200F}");
    }

    #[test]
    fn truncation_keeps_the_beginning_and_marks() {
        assert_eq!(truncate_start("تصميم الصفحة الرئيسية", 5), "تصميم…");
        // Tashkeel stays with its letter.
        let t = "مُحَمَّد رسول";
        let cut = truncate_start(t, 2);
        assert!(cut.starts_with("مُحَ"), "{cut}");
        assert_eq!(truncate_start("short", 10), "short");
    }
}
