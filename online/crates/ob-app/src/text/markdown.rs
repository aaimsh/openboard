//! Markdown parsed into the blocks the view draws. Pure: tested without a window.
use std::ops::Range;

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::bidi::{Dir, first_strong};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: bool,
}

/// A run of styled text: plain text plus styled ranges, and the link targets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    pub spans: Vec<(Range<usize>, Span)>,
    pub links: Vec<(Range<usize>, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Marker {
    Bullet,
    Number(u64),
    Task(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum BlockKind {
    Heading(u8),
    Paragraph,
    Item { marker: Marker, depth: usize },
    Code { lang: String },
    Rule,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub inline: Inline,
    /// How many quotes this block sits in.
    pub quote: usize,
    pub dir: Dir,
}

/// Parses Markdown into blocks. Each block's direction comes from its first strong letter; a block
/// with none (a rule, a line of digits) takes the direction of the block before it. Code is always
/// left to right.
pub fn parse(source: &str) -> Vec<Block> {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    let mut blocks: Vec<Block> = Vec::new();
    let mut quote = 0usize;
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut style = Span::default();
    let mut current: Option<(BlockKind, Inline)> = None;
    let mut link: Option<(usize, String)> = None;
    let mut pending_item: Option<Marker> = None;

    fn flush(blocks: &mut Vec<Block>, current: &mut Option<(BlockKind, Inline)>, quote: usize) {
        if let Some((kind, mut inline)) = current.take() {
            let trimmed = inline.text.trim_end().len();
            inline.text.truncate(trimmed);
            for (r, _) in inline.spans.iter_mut() {
                r.end = r.end.min(trimmed);
            }
            inline.spans.retain(|(r, _)| r.start < r.end);
            blocks.push(Block { kind, inline, quote, dir: Dir::Ltr });
        }
    }

    for event in Parser::new_ext(source, opts) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                flush(&mut blocks, &mut current, quote);
                current = Some((BlockKind::Heading(level as u8), Inline::default()));
            }
            Event::Start(Tag::Paragraph) => {
                if let Some(marker) = pending_item.take() {
                    // A loose list item's first paragraph.
                    flush(&mut blocks, &mut current, quote);
                    current = Some((BlockKind::Item { marker, depth: lists.len() }, Inline::default()));
                } else if current.is_none() {
                    current = Some((BlockKind::Paragraph, Inline::default()));
                }
            }
            Event::Start(Tag::BlockQuote(_)) => {
                flush(&mut blocks, &mut current, quote);
                quote += 1;
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                flush(&mut blocks, &mut current, quote);
                quote -= 1;
            }
            Event::Start(Tag::List(start)) => {
                flush(&mut blocks, &mut current, quote);
                lists.push(start);
            }
            Event::End(TagEnd::List(_)) => {
                flush(&mut blocks, &mut current, quote);
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                flush(&mut blocks, &mut current, quote);
                let marker = match lists.last_mut() {
                    Some(Some(n)) => {
                        let m = Marker::Number(*n);
                        *n += 1;
                        m
                    }
                    _ => Marker::Bullet,
                };
                pending_item = Some(marker);
            }
            Event::TaskListMarker(done) => {
                if let Some(Marker::Bullet | Marker::Number(_)) = pending_item.as_ref() {
                    pending_item = Some(Marker::Task(done));
                } else if let Some((BlockKind::Item { marker, .. }, _)) = current.as_mut() {
                    *marker = Marker::Task(done);
                }
            }
            Event::End(TagEnd::Item) => {
                if let Some(marker) = pending_item.take() {
                    current = Some((BlockKind::Item { marker, depth: lists.len() }, Inline::default()));
                }
                flush(&mut blocks, &mut current, quote);
            }
            Event::End(TagEnd::Heading(_)) | Event::End(TagEnd::Paragraph) => {
                flush(&mut blocks, &mut current, quote);
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                flush(&mut blocks, &mut current, quote);
                let lang = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(l) => l.to_string(),
                    _ => String::new(),
                };
                current = Some((BlockKind::Code { lang }, Inline::default()));
            }
            Event::End(TagEnd::CodeBlock) => flush(&mut blocks, &mut current, quote),
            Event::Rule => {
                flush(&mut blocks, &mut current, quote);
                current = Some((BlockKind::Rule, Inline::default()));
                flush(&mut blocks, &mut current, quote);
            }
            Event::Start(Tag::Strong) => style.bold = true,
            Event::End(TagEnd::Strong) => style.bold = false,
            Event::Start(Tag::Emphasis) => style.italic = true,
            Event::End(TagEnd::Emphasis) => style.italic = false,
            Event::Start(Tag::Strikethrough) => style.strike = true,
            Event::End(TagEnd::Strikethrough) => style.strike = false,
            Event::Start(Tag::Link { dest_url, .. }) => {
                style.link = true;
                let at = current.as_ref().map_or(0, |c| c.1.text.len());
                link = Some((at, dest_url.to_string()));
            }
            Event::End(TagEnd::Link) => {
                style.link = false;
                if let (Some((start, url)), Some((_, inline))) = (link.take(), current.as_mut()) {
                    let end = inline.text.len();
                    inline.links.push((start..end, url));
                }
            }
            Event::Text(ref t) | Event::Code(ref t) | Event::Html(ref t) | Event::InlineHtml(ref t) => {
                let in_code_block = matches!(current, Some((BlockKind::Code { .. }, _)));
                let mut span = style;
                span.code = matches!(event, Event::Code(_));
                let t = if in_code_block { t.trim_end_matches('\n').to_string() } else { t.to_string() };
                if let Some(marker) = pending_item.take() {
                    current = Some((BlockKind::Item { marker, depth: lists.len() }, Inline::default()));
                }
                let (_, inline) = current.get_or_insert_with(|| (BlockKind::Paragraph, Inline::default()));
                let start = inline.text.len();
                inline.text.push_str(&t);
                if span != Span::default() {
                    inline.spans.push((start..inline.text.len(), span));
                }
            }
            Event::SoftBreak => {
                if let Some((_, inline)) = current.as_mut() {
                    inline.text.push(' ');
                }
            }
            Event::HardBreak => {
                if let Some((_, inline)) = current.as_mut() {
                    inline.text.push('\n');
                }
            }
            _ => {}
        }
    }
    flush(&mut blocks, &mut current, quote);

    // Directions: first strong letter, else the block before; code is left to right.
    let mut previous = Dir::Ltr;
    for b in &mut blocks {
        b.dir = match b.kind {
            BlockKind::Code { .. } => Dir::Ltr,
            _ => first_strong(&b.inline.text).unwrap_or(previous),
        };
        if !matches!(b.kind, BlockKind::Code { .. }) {
            previous = b.dir;
        }
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_take_their_own_direction() {
        let blocks = parse(super::super::corpus::MARKDOWN);
        let kinds: Vec<(&BlockKind, Dir)> = blocks.iter().map(|b| (&b.kind, b.dir)).collect();
        assert!(matches!(kinds[0], (BlockKind::Heading(1), Dir::Rtl)));
        assert!(matches!(kinds[1], (BlockKind::Paragraph, Dir::Rtl)));
        assert!(blocks.iter().all(|b| b.dir == Dir::Rtl), "{kinds:?}");
        let items: Vec<&Marker> = blocks
            .iter()
            .filter_map(|b| if let BlockKind::Item { marker, .. } = &b.kind { Some(marker) } else { None })
            .collect();
        assert_eq!(
            items,
            vec![
                &Marker::Bullet,
                &Marker::Bullet,
                &Marker::Number(1),
                &Marker::Number(2),
                &Marker::Task(false),
                &Marker::Task(true)
            ]
        );
        let quote = blocks.iter().find(|b| b.quote == 1).unwrap();
        assert_eq!(quote.inline.text, "اقتباس قصير");
    }

    #[test]
    fn inline_styles_and_links_keep_their_ranges() {
        let blocks = parse("فقرة فيها **نص عريض** و[رابط](https://example.com) و`code`.");
        let b = &blocks[0];
        let bold = b.inline.spans.iter().find(|(_, s)| s.bold).unwrap();
        assert_eq!(&b.inline.text[bold.0.clone()], "نص عريض");
        let link = &b.inline.links[0];
        assert_eq!(&b.inline.text[link.0.clone()], "رابط");
        assert_eq!(link.1, "https://example.com");
        let code = b.inline.spans.iter().find(|(_, s)| s.code).map(|(r, _)| &b.inline.text[r.clone()]);
        assert_eq!(code, Some("code"));
    }

    #[test]
    fn code_is_left_to_right_and_mixed_blocks_follow_their_letters() {
        let blocks = parse("مرحبا\n\n```\nlet x = 1;\n```\n\nHello\n\n123");
        let dirs: Vec<Dir> = blocks.iter().map(|b| b.dir).collect();
        assert_eq!(dirs, vec![Dir::Rtl, Dir::Ltr, Dir::Ltr, Dir::Ltr]);
    }
}
