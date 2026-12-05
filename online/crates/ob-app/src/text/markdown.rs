//! Markdown parsed into the blocks the view draws. Pure: tested without a window.
//!
//! Mentions are resolved here too, by a [`Resolve`] that knows what the reader can see: a person
//! shows by their name now, a work item as its id and title (or "@Hidden work item"), and a work
//! item's id written without `@` becomes a link to it. Only web and mail links are links: a link
//! to anything else (`file:`, `javascript:`) shows as its text.
use std::ops::Range;

use ob_shared::chat::{Mention, task_ref};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use uuid::Uuid;

use super::bidi::{Dir, first_strong};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub strike: bool,
    pub link: bool,
    /// Part of a mention, and how it looks.
    pub mention: Option<MentionLook>,
}

/// How a mention, or a part of one, looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MentionLook {
    /// A person.
    Person,
    /// The reader.
    Me,
    /// A work item or page the reader can see.
    Object,
    /// The quiet parts of a work item's chip: its id, "done".
    ObjectDetail,
    /// Something the reader can't see: no title, so it leaks nothing.
    Hidden,
}

/// A mention as the reader sees it: its text in pieces with their looks, and what clicking it
/// opens (`task:<uuid>`), if anything.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub pieces: Vec<(String, MentionLook)>,
    pub target: Option<String>,
}

/// What the reader can see, for mentions.
pub trait Resolve {
    fn mention(&self, mention: &Mention) -> Shown;
    /// Where a work item's id written without `@` (`WEB-14`) leads, if the reader can see it.
    fn task_link(&self, key: &str, number: i64) -> Option<String>;
}

/// Mentions as they were written, leading nowhere: for text shown outside a workspace.
pub struct AsWritten;

impl Resolve for AsWritten {
    fn mention(&self, mention: &Mention) -> Shown {
        let text = match mention {
            Mention::Person { name, .. } => format!("@{name}"),
            Mention::Doc { title, .. } => format!("@{title}"),
            Mention::Task { key, number } => format!("@{key}-{number}"),
        };
        Shown { pieces: vec![(text, MentionLook::Person)], target: None }
    }

    fn task_link(&self, _: &str, _: i64) -> Option<String> {
        None
    }
}

/// Whether a link's target opens in the browser or mail app. Nothing else is a link.
pub fn opens_outside(url: &str) -> bool {
    let lower = url.trim_start().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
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
    Item {
        marker: Marker,
        depth: usize,
    },
    Code {
        lang: String,
    },
    Rule,
    /// A table: its header cells and its rows. The block's own text is empty.
    Table {
        head: Vec<Cell>,
        rows: Vec<Vec<Cell>>,
    },
}

/// A table cell: its text, read the way its first letter reads (the table's way when it has none).
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub inline: Inline,
    pub dir: Dir,
}

/// A table being read: the header's cells, then the rows'.
#[derive(Default)]
struct TableBuild {
    head: Vec<Cell>,
    rows: Vec<Vec<Cell>>,
    in_head: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: BlockKind,
    pub inline: Inline,
    /// How many quotes this block sits in.
    pub quote: usize,
    pub dir: Dir,
}

/// Parses Markdown into blocks, with mentions as written. Each block's direction comes from its
/// first strong letter; a block with none (a rule, a line of digits) takes the direction of the
/// block before it. Code is always left to right.
pub fn parse(source: &str) -> Vec<Block> {
    parse_with(source, &AsWritten)
}

/// Parses Markdown into blocks, with mentions shown as `resolve` says.
pub fn parse_with(source: &str, resolve: &dyn Resolve) -> Vec<Block> {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_TABLES);
    let mut blocks: Vec<Block> = Vec::new();
    let mut quote = 0usize;
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut style = Span::default();
    let mut current: Option<(BlockKind, Inline)> = None;
    let mut link: Option<(usize, String)> = None;
    let mut pending_item: Option<Marker> = None;
    let mut table: Option<TableBuild> = None;

    /// The text of the block being read, its trailing spaces cut.
    fn trimmed(mut inline: Inline) -> Inline {
        let trimmed = inline.text.trim_end().len();
        inline.text.truncate(trimmed);
        for (r, _) in inline.spans.iter_mut() {
            r.end = r.end.min(trimmed);
        }
        inline.spans.retain(|(r, _)| r.start < r.end);
        for (r, _) in inline.links.iter_mut() {
            r.end = r.end.min(trimmed);
        }
        inline.links.retain(|(r, _)| r.start < r.end);
        inline
    }

    fn flush(blocks: &mut Vec<Block>, current: &mut Option<(BlockKind, Inline)>, quote: usize) {
        if let Some((kind, inline)) = current.take() {
            blocks.push(Block { kind, inline: trimmed(inline), quote, dir: Dir::Ltr });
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
            Event::Start(Tag::Table(_)) => {
                flush(&mut blocks, &mut current, quote);
                table = Some(TableBuild::default());
            }
            Event::Start(Tag::TableHead) => {
                if let Some(t) = table.as_mut() {
                    t.in_head = true;
                }
            }
            Event::End(TagEnd::TableHead) => {
                if let Some(t) = table.as_mut() {
                    t.in_head = false;
                }
            }
            Event::Start(Tag::TableRow) => {
                if let Some(t) = table.as_mut() {
                    t.rows.push(Vec::new());
                }
            }
            Event::Start(Tag::TableCell) => current = Some((BlockKind::Paragraph, Inline::default())),
            Event::End(TagEnd::TableCell) => {
                let inline = trimmed(current.take().map(|(_, i)| i).unwrap_or_default());
                let cell = Cell { inline, dir: Dir::Ltr };
                match table.as_mut() {
                    Some(t) if t.in_head => t.head.push(cell),
                    Some(t) => {
                        if let Some(row) = t.rows.last_mut() {
                            row.push(cell);
                        }
                    }
                    None => {}
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some(t) = table.take() {
                    let kind = BlockKind::Table { head: t.head, rows: t.rows };
                    blocks.push(Block { kind, inline: Inline::default(), quote, dir: Dir::Ltr });
                }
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

    for b in &mut blocks {
        match &mut b.kind {
            BlockKind::Code { .. } => {}
            BlockKind::Table { head, rows } => {
                for cell in head.iter_mut().chain(rows.iter_mut().flatten()) {
                    cell.inline = mentions(std::mem::take(&mut cell.inline), resolve);
                }
            }
            _ => b.inline = mentions(std::mem::take(&mut b.inline), resolve),
        }
    }

    // Directions: first strong letter, else the block before; code is left to right. A table
    // reads the way its first letter does, and each cell the way its own does.
    let mut previous = Dir::Ltr;
    for b in &mut blocks {
        b.dir = match &mut b.kind {
            BlockKind::Code { .. } => Dir::Ltr,
            BlockKind::Table { head, rows } => {
                let dir = head
                    .iter()
                    .chain(rows.iter().flatten())
                    .find_map(|c| first_strong(&c.inline.text))
                    .unwrap_or(previous);
                for cell in head.iter_mut().chain(rows.iter_mut().flatten()) {
                    cell.dir = first_strong(&cell.inline.text).unwrap_or(dir);
                }
                dir
            }
            _ => first_strong(&b.inline.text).unwrap_or(previous),
        };
        if !matches!(b.kind, BlockKind::Code { .. }) {
            previous = b.dir;
        }
    }
    blocks
}

/// A left-to-right or right-to-left mark in front of a mention, so its `@` sits before the name
/// in the name's own direction ("@Maya" in an Arabic sentence, "@مايا" in an English one), as
/// the prototype's `dir="auto"` mention does.
fn marked(text: &str) -> String {
    let name = text.trim_start_matches('@');
    let mark = if first_strong(name) == Some(Dir::Rtl) { '\u{200F}' } else { '\u{200E}' };
    format!("{mark}{text}")
}

/// Whether the character before byte `i` ends a word (so an `@` or an id at `i` starts one).
fn starts_word(text: &str, i: usize) -> bool {
    !text[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// A piece of the rebuilt text.
struct Replace {
    range: Range<usize>,
    pieces: Vec<(String, MentionLook)>,
    target: Option<String>,
}

/// Mentions in a block's text become what the reader sees, ids and web addresses become links,
/// and links that lead anywhere else become text.
fn mentions(inline: Inline, resolve: &dyn Resolve) -> Inline {
    let text = &inline.text;
    let mut replaces: Vec<Replace> = Vec::new();
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    // Person and page mentions: `@` and a link to `user:` or `doc:`.
    for (range, url) in &inline.links {
        let person = url.strip_prefix("user:").and_then(|id| Uuid::parse_str(id).ok());
        let page = url.strip_prefix("doc:").and_then(|id| Uuid::parse_str(id).ok());
        let at = text[..range.start].ends_with('@').then(|| range.start - 1).filter(|&at| starts_word(text, at));
        match (person, page, at) {
            (Some(id), _, Some(at)) => {
                let shown = resolve.mention(&Mention::Person { id, name: text[range.clone()].to_string() });
                replaces.push(Replace { range: at..range.end, pieces: shown.pieces, target: shown.target });
            }
            (_, Some(id), Some(at)) => {
                let shown = resolve.mention(&Mention::Doc { id, title: text[range.clone()].to_string() });
                replaces.push(Replace { range: at..range.end, pieces: shown.pieces, target: shown.target });
            }
            _ if opens_outside(url) => links.push((range.clone(), url.clone())),
            _ => {}
        }
    }
    let in_code = |i: usize| inline.spans.iter().any(|(r, s)| s.code && r.contains(&i));
    let taken = |i: usize, replaces: &[Replace], links: &[(Range<usize>, String)]| {
        replaces.iter().any(|r| r.range.contains(&i)) || links.iter().any(|(r, _)| r.contains(&i))
    };
    // Work item mentions (`@WEB-14`), ids (`WEB-14`) and web addresses, outside code and links.
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().expect("not at the end");
        if !starts_word(text, i) || in_code(i) || taken(i, &replaces, &links) {
            i += c.len_utf8();
            continue;
        }
        if c == '@'
            && let Some((len, key, number)) = task_ref(&rest[1..])
        {
            let shown = resolve.mention(&Mention::Task { key, number });
            replaces.push(Replace { range: i..i + 1 + len, pieces: shown.pieces, target: shown.target });
            i += 1 + len;
            continue;
        }
        if !text[..i].ends_with('@')
            && let Some((len, key, number)) = task_ref(rest)
        {
            if let Some(target) = resolve.task_link(&key, number) {
                links.push((i..i + len, target));
            }
            i += len;
            continue;
        }
        let lower = rest.get(..8).unwrap_or(rest).to_ascii_lowercase();
        let scheme = if lower.starts_with("https://") {
            8
        } else if lower.starts_with("http://") {
            7
        } else {
            0
        };
        if scheme > 0 {
            let mut end = rest.find(|c: char| c.is_whitespace() || c == '<').unwrap_or(rest.len());
            // Punctuation after an address ends the sentence, not the address.
            while let Some(last) = rest[..end].chars().next_back() {
                let unbalanced = last == ')' && !rest[..end].contains('(');
                if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '"' | '\'') || unbalanced {
                    end -= last.len_utf8();
                } else {
                    break;
                }
            }
            if end > scheme {
                links.push((i..i + end, rest[..end].to_string()));
                i += end;
                continue;
            }
        }
        i += c.len_utf8();
    }
    rebuild(inline, replaces, links)
}

/// The block's text again, with `replaces` in place, `links` as its links and the styles moved
/// along.
fn rebuild(inline: Inline, mut replaces: Vec<Replace>, links: Vec<(Range<usize>, String)>) -> Inline {
    replaces.sort_by_key(|r| r.range.start);
    let text = &inline.text;
    let mut cuts: Vec<usize> = vec![0, text.len()];
    for (r, _) in &inline.spans {
        cuts.extend([r.start, r.end]);
    }
    for (r, _) in &links {
        cuts.extend([r.start, r.end]);
    }
    for r in &replaces {
        cuts.extend([r.range.start, r.range.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let span_at = |i: usize| inline.spans.iter().find(|(r, _)| r.contains(&i)).map(|(_, s)| *s).unwrap_or_default();
    let link_at = |i: usize| links.iter().find(|(r, _)| r.contains(&i)).map(|(_, url)| url.clone());
    let mut out = Inline::default();
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if a >= b {
            continue;
        }
        if let Some(r) = replaces.iter().find(|r| r.range.contains(&a)) {
            if a != r.range.start {
                continue;
            }
            let base = Span { link: false, code: false, mention: None, ..span_at(a) };
            let start = out.text.len();
            for (n, (piece, look)) in r.pieces.iter().enumerate() {
                let piece = if n == 0 { marked(piece) } else { piece.clone() };
                let at = out.text.len();
                out.text.push_str(&piece);
                out.spans.push((at..out.text.len(), Span { mention: Some(*look), ..base }));
            }
            if let Some(target) = &r.target {
                out.links.push((start..out.text.len(), target.clone()));
            }
            continue;
        }
        let at = out.text.len();
        out.text.push_str(&text[a..b]);
        let link = link_at(a);
        let span = Span { link: link.is_some(), ..span_at(a) };
        if span != Span::default() {
            out.spans.push((at..out.text.len(), span));
        }
        if let Some(url) = link {
            match out.links.last_mut() {
                // One link cut by a style change stays one link.
                Some((r, last)) if r.end == at && *last == url => r.end = out.text.len(),
                _ => out.links.push((at..out.text.len(), url)),
            }
        }
    }
    out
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

    /// A reader who is person 1, sees person 2 and work item WEB-3, and nothing else.
    struct Reader;

    impl Resolve for Reader {
        fn mention(&self, mention: &Mention) -> Shown {
            let piece = |t: &str, look| (t.to_string(), look);
            match mention {
                Mention::Person { id, .. } if *id == Uuid::from_u128(1) => {
                    Shown { pieces: vec![piece("@Maya Chen", MentionLook::Me)], target: None }
                }
                Mention::Person { .. } => Shown { pieces: vec![piece("@Omar", MentionLook::Person)], target: None },
                Mention::Task { key, number } if key == "WEB" && *number == 3 => Shown {
                    pieces: vec![piece("WEB-3 ", MentionLook::ObjectDetail), piece("Login", MentionLook::Object)],
                    target: Some("task:3".into()),
                },
                _ => Shown { pieces: vec![piece("@Hidden work item", MentionLook::Hidden)], target: None },
            }
        }

        fn task_link(&self, key: &str, number: i64) -> Option<String> {
            (key == "WEB" && number == 3).then(|| "task:3".to_string())
        }
    }

    fn unmarked(text: &str) -> String {
        text.replace(['\u{200E}', '\u{200F}'], "")
    }

    #[test]
    fn mentions_show_what_the_reader_can_see_and_ids_lead_to_work_items() {
        let (me, other) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let source = format!(
            "Hi **@[Maya](user:{me})** and @[Omar Old](user:{other}), see @WEB-3, @OPS-9 and WEB-3. \
             `@WEB-3` is code; mail a@WEB-3."
        );
        let b = &parse_with(&source, &Reader)[0];
        let t = &b.inline.text;
        assert_eq!(
            unmarked(t),
            "Hi @Maya Chen and @Omar, see WEB-3 Login, @Hidden work item and WEB-3. @WEB-3 is code; mail a@WEB-3."
        );
        let style = |piece: &str| {
            let at = t.find(piece).unwrap();
            b.inline.spans.iter().find(|(r, _)| r.contains(&at)).map(|(_, s)| *s).unwrap_or_default()
        };
        assert_eq!(style("@Maya Chen").mention, Some(MentionLook::Me));
        assert!(style("@Maya Chen").bold, "a mention keeps the style around it");
        assert_eq!(style("@Omar").mention, Some(MentionLook::Person));
        assert_eq!(style("Login").mention, Some(MentionLook::Object));
        assert_eq!(style("@Hidden").mention, Some(MentionLook::Hidden));
        assert!(style("@WEB-3 is").code, "a mention in code is code");
        let links: Vec<(String, &str)> =
            b.inline.links.iter().map(|(r, url)| (unmarked(&t[r.clone()]), url.as_str())).collect();
        assert_eq!(links, vec![("WEB-3 Login".to_string(), "task:3"), ("WEB-3".to_string(), "task:3")]);
    }

    #[test]
    fn a_mentions_at_sign_reads_before_the_name_in_either_direction() {
        let (me, other) = (Uuid::from_u128(1), Uuid::from_u128(2));
        struct Arabic;
        impl Resolve for Arabic {
            fn mention(&self, _: &Mention) -> Shown {
                Shown { pieces: vec![("@مايا".into(), MentionLook::Person)], target: None }
            }
            fn task_link(&self, _: &str, _: i64) -> Option<String> {
                None
            }
        }
        let t = &parse_with(&format!("مرحبا @[Maya](user:{me})"), &Reader)[0].inline.text;
        assert_eq!(t, "مرحبا \u{200E}@Maya Chen", "a left-to-right mark keeps @ before a Latin name");
        let t = &parse_with(&format!("Hello @[x](user:{other})"), &Arabic)[0].inline.text;
        assert_eq!(t, "Hello \u{200F}@مايا", "a right-to-left mark keeps @ before an Arabic name");
    }

    #[test]
    fn only_web_and_mail_links_lead_anywhere_and_bare_addresses_become_links() {
        let source = "[site](https://example.com), [run](javascript:alert(1)), [file](file:///etc/hosts), \
                      [me](user:00000000-0000-0000-0000-000000000001), [mail](mailto:a@b.test), \
                      see https://openboard.test/a?b=1. (http://x.test/p) `https://code.test`";
        let b = &parse(source)[0];
        let t = &b.inline.text;
        let links: Vec<(&str, &str)> = b.inline.links.iter().map(|(r, url)| (&t[r.clone()], url.as_str())).collect();
        assert_eq!(
            links,
            vec![
                ("site", "https://example.com"),
                ("mail", "mailto:a@b.test"),
                ("https://openboard.test/a?b=1", "https://openboard.test/a?b=1"),
                ("http://x.test/p", "http://x.test/p"),
            ]
        );
        let linked = |piece: &str| {
            let at = t.find(piece).unwrap();
            b.inline.spans.iter().any(|(r, s)| s.link && r.contains(&at))
        };
        assert!(linked("site"));
        assert!(!linked("run") && !linked("file") && !linked("me,"), "the rest show as their text");
    }

    #[test]
    fn tables_keep_their_header_rows_and_cells_each_with_its_own_direction() {
        let (me, _) = (Uuid::from_u128(1), ());
        let source = format!(
            "Before\n\n| Page | Owner |\n|---|---|\n| About | **Rami** |\n| من نحن | @[Maya](user:{me}) |\n\nAfter"
        );
        let blocks = parse_with(&source, &Reader);
        assert_eq!(blocks.len(), 3, "{blocks:?}");
        let BlockKind::Table { head, rows } = &blocks[1].kind else { panic!("{:?}", blocks[1].kind) };
        let texts = |cells: &[Cell]| cells.iter().map(|c| unmarked(&c.inline.text)).collect::<Vec<_>>();
        assert_eq!(texts(head), ["Page", "Owner"]);
        assert_eq!(rows.iter().map(|r| texts(r)).collect::<Vec<_>>(), [["About", "Rami"], ["من نحن", "@Maya Chen"]]);
        assert!(rows[0][1].inline.spans.iter().any(|(_, s)| s.bold), "inline styles inside a cell");
        assert_eq!(rows[1][1].inline.spans[0].1.mention, Some(MentionLook::Me), "mentions inside a cell");
        assert_eq!(blocks[1].dir, Dir::Ltr, "a table reads the way its first letter does");
        assert_eq!((rows[1][0].dir, rows[1][1].dir), (Dir::Rtl, Dir::Ltr), "each cell its own");
        assert_eq!(blocks[2].inline.text, "After");

        let arabic = parse("| الصفحة | المسؤول |\n|---|---|\n| 123 | Rami |");
        let BlockKind::Table { rows, .. } = &arabic[0].kind else { panic!() };
        assert_eq!(arabic[0].dir, Dir::Rtl);
        assert_eq!(rows[0][0].dir, Dir::Rtl, "a cell with no letters takes the table's direction");
    }

    #[test]
    fn code_is_left_to_right_and_mixed_blocks_follow_their_letters() {
        let blocks = parse("مرحبا\n\n```\nlet x = 1;\n```\n\nHello\n\n123");
        let dirs: Vec<Dir> = blocks.iter().map(|b| b.dir).collect();
        assert_eq!(dirs, vec![Dir::Rtl, Dir::Ltr, Dir::Ltr, Dir::Ltr]);
    }
}
