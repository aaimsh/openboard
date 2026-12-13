//! Chat rules: channel names and topics, direct message keys, message text and the mentions in it.
//!
//! A message stores its mentions as text, so it reads the same everywhere it is shown:
//! - a person: `@[Maya Chen](user:<uuid>)`; the app shows "@Maya Chen";
//! - a work item: `@WEB-14`; the app shows its kind, id and title to people who can see it, and
//!   "@Hidden work item" to others;
//! - a page: `@[Release checklist](doc:<uuid>)` (docs arrive in M5);
//! - a file put in the workspace: `@[photo.png](image:<uuid>)` shows the image in the text,
//!   `@[report.pdf](file:<uuid>)` links to the file.
//!
//! Mentions inside code (a fenced block or a `code span`) are code, not mentions.
use std::ops::Range;

use uuid::Uuid;

use crate::error::Invalid;

pub const MAX_CHANNEL_NAME: usize = 80;
pub const MAX_TOPIC: usize = 250;
pub const MAX_MESSAGE: usize = 20_000;

/// A channel's name as stored: trimmed, without a leading `#`, lower case, spaces as dashes.
pub fn channel_name(value: &str) -> Result<String, Invalid> {
    let trimmed = value.trim().trim_start_matches('#').trim();
    let name: String = trimmed.split_whitespace().collect::<Vec<_>>().join("-").to_lowercase();
    if name.is_empty() {
        return Err(Invalid::on("name", "A channel needs a name."));
    }
    if name.chars().count() > MAX_CHANNEL_NAME {
        return Err(Invalid::on("name", format!("A channel name has at most {MAX_CHANNEL_NAME} characters.")));
    }
    Ok(name)
}

pub fn topic(value: &str) -> Result<String, Invalid> {
    let topic = value.trim().to_string();
    if topic.chars().count() > MAX_TOPIC {
        return Err(Invalid::on("topic", format!("A topic has at most {MAX_TOPIC} characters.")));
    }
    Ok(topic)
}

/// A message's text as stored: not empty, trailing space trimmed, at most [`MAX_MESSAGE`]
/// characters. Leading spaces stay (an indented code line).
pub fn message_body(value: &str) -> Result<String, Invalid> {
    let body = value.trim_end();
    if body.trim().is_empty() {
        return Err(Invalid::on("body", "A message can't be empty."));
    }
    if body.chars().count() > MAX_MESSAGE {
        return Err(Invalid::on("body", format!("A message has at most {MAX_MESSAGE} characters.")));
    }
    Ok(body.to_string())
}

/// One key per pair of people, whichever of them starts the conversation.
pub fn dm_key(a: Uuid, b: Uuid) -> String {
    let (low, high) = if a <= b { (a, b) } else { (b, a) };
    format!("{low}:{high}")
}

/// A project's channel is named after its key.
pub fn project_channel_name(key: &str) -> String {
    key.to_lowercase()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mention {
    Person {
        id: Uuid,
        name: String,
    },
    Task {
        key: String,
        number: i64,
    },
    Doc {
        id: Uuid,
        title: String,
    },
    /// A file put in the workspace: an image shown in the text (`image:`), or a file linked to.
    File {
        id: Uuid,
        name: String,
        image: bool,
    },
}

/// A mention and where it sits in the text (byte offsets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub range: Range<usize>,
    pub mention: Mention,
}

/// The mentions in a message, in order, outside code.
pub fn scan(text: &str) -> Vec<Found> {
    let mut out = Vec::new();
    for (start, piece) in outside_code(text) {
        scan_plain(piece, start, &mut out);
    }
    out
}

/// The people a message mentions, each once, in order.
pub fn mentioned_people(text: &str) -> Vec<Uuid> {
    let mut out: Vec<Uuid> = Vec::new();
    for found in scan(text) {
        if let Mention::Person { id, .. } = found.mention
            && !out.contains(&id)
        {
            out.push(id);
        }
    }
    out
}

/// The text as people read it, mentions shown by their names (`@Lina Haddad`), for search: the
/// markup around a mention is not something anyone typed.
pub fn plain_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for found in scan(text) {
        out.push_str(&text[at..found.range.start]);
        match &found.mention {
            Mention::Person { name, .. } => {
                out.push('@');
                out.push_str(name);
            }
            Mention::Doc { title, .. } => {
                out.push('@');
                out.push_str(title);
            }
            Mention::File { name, .. } => out.push_str(name),
            Mention::Task { .. } => out.push_str(&text[found.range.clone()]),
        }
        at = found.range.end;
    }
    out.push_str(&text[at..]);
    out
}

/// The text to insert for a file: shown in the text when it is an image, else linked to.
pub fn file_mention(id: Uuid, name: &str, image: bool) -> String {
    format!("@[{}]({}:{id})", link_text(name), if image { "image" } else { "file" })
}

/// The files a text shows or links to, each once, in order.
pub fn mentioned_files(text: &str) -> Vec<Uuid> {
    let mut out: Vec<Uuid> = Vec::new();
    for found in scan(text) {
        if let Mention::File { id, .. } = found.mention
            && !out.contains(&id)
        {
            out.push(id);
        }
    }
    out
}

/// The text to insert for a person mention.
pub fn person_mention(id: Uuid, name: &str) -> String {
    format!("@[{}](user:{id})", link_text(name))
}

/// The text to insert for a page mention.
pub fn doc_mention(id: Uuid, title: &str) -> String {
    format!("@[{}](doc:{id})", link_text(title))
}

/// A person or page mention as the composer shows it, by name (`@Maya Chen`), and as it is
/// stored (`@[Maya Chen](user:<uuid>)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub shown: String,
    pub stored: String,
}

impl Named {
    pub fn person(id: Uuid, name: &str) -> Self {
        Self { shown: format!("@{}", link_text(name)), stored: person_mention(id, name) }
    }

    pub fn page(id: Uuid, title: &str) -> Self {
        Self { shown: format!("@{}", link_text(title)), stored: doc_mention(id, title) }
    }
}

/// A message as the composer shows it, to edit: person and page mentions by their names, with
/// what each name stands for.
pub fn readable(text: &str) -> (String, Vec<Named>) {
    let mut out = String::with_capacity(text.len());
    let mut named: Vec<Named> = Vec::new();
    let mut at = 0;
    for found in scan(text) {
        let n = match &found.mention {
            Mention::Person { id, name } => Named::person(*id, name),
            Mention::Doc { id, title } => Named::page(*id, title),
            Mention::Task { .. } | Mention::File { .. } => continue,
        };
        out.push_str(&text[at..found.range.start]);
        out.push_str(&n.shown);
        at = found.range.end;
        if !named.contains(&n) {
            named.push(n);
        }
    }
    out.push_str(&text[at..]);
    (out, named)
}

/// The composer's text as stored: each name in `named` written after `@` (outside code, and not
/// running on into a letter or digit) becomes its mention. When two share a name, the one picked
/// last wins. A name typed by hand, not picked, stays text.
pub fn storable(text: &str, named: &[Named]) -> String {
    // Longest first, so "@Sam Lee" isn't taken for "@Sam".
    let mut order: Vec<&Named> = named.iter().rev().collect();
    order.sort_by_key(|n| std::cmp::Reverse(n.shown.len()));
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, piece) in outside_code(text) {
        let mut i = 0;
        while i < piece.len() {
            if piece.as_bytes()[i] != b'@' || !boundary_before(piece, i) {
                i += 1;
                continue;
            }
            let hit = order.iter().find(|n| {
                piece[i..].starts_with(n.shown.as_str())
                    && !piece[i + n.shown.len()..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
            });
            match hit {
                Some(n) => {
                    out.push_str(&text[at..start + i]);
                    out.push_str(&n.stored);
                    i += n.shown.len();
                    at = start + i;
                }
                None => i += 1,
            }
        }
    }
    out.push_str(&text[at..]);
    out
}

/// An `@` that starts a mention: not inside a word (an email address).
fn boundary_before(piece: &str, i: usize) -> bool {
    !piece[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// What the caret is typing after `@`, if it is typing a mention: where the `@` is (a byte offset)
/// and the words after it, which have no space yet.
pub fn mention_query(text: &str, caret: usize) -> Option<(usize, &str)> {
    let before = text.get(..caret)?;
    let at = before.rfind('@')?;
    let query = &before[at + 1..];
    if query.chars().any(|c| c.is_whitespace() || c == '@') || !boundary_before(before, at) {
        return None;
    }
    Some((at, query))
}

/// The text after picking: the `@query` before the caret replaced by `insert` and a space, and
/// where the caret goes.
pub fn complete(text: &str, at: usize, caret: usize, insert: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len() + insert.len() + 1);
    out.push_str(&text[..at]);
    out.push_str(insert);
    out.push(' ');
    let caret_after = out.len();
    out.push_str(&text[caret..]);
    (out, caret_after)
}

/// Brackets would end the link text early, so they are left out.
fn link_text(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '[' | ']')).collect()
}

/// The parts of the text outside fenced code blocks and code spans, with their byte offsets.
fn outside_code(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut in_fence = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        // Code spans: text between backticks on one line.
        let mut rest = start;
        let mut inside = false;
        for (i, c) in line.char_indices() {
            if c == '`' {
                if !inside && i > rest - start {
                    out.push((rest, &text[rest..start + i]));
                }
                inside = !inside;
                rest = start + i + 1;
            }
        }
        // After the last backtick: text, whether it closed a span or (unclosed) is just a character.
        if rest < offset {
            out.push((rest, &text[rest..offset]));
        }
    }
    out
}

fn scan_plain(piece: &str, base: usize, out: &mut Vec<Found>) {
    let bytes = piece.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }
        let before_ok = i == 0 || !piece[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_');
        if !before_ok {
            i += 1;
            continue;
        }
        if let Some((len, mention)) = link_mention(&piece[i..]).or_else(|| task_mention(&piece[i..])) {
            out.push(Found { range: base + i..base + i + len, mention });
            i += len;
        } else {
            i += 1;
        }
    }
}

/// `@[text](user:<uuid>)`, `@[text](doc:<uuid>)`, `@[name](image:<uuid>)` or `@[name](file:<uuid>)`.
fn link_mention(s: &str) -> Option<(usize, Mention)> {
    let rest = s.strip_prefix("@[")?;
    let close = rest.find(']')?;
    let label = &rest[..close];
    if label.contains('\n') {
        return None;
    }
    let after = rest[close + 1..].strip_prefix('(')?;
    let end = after.find(')')?;
    let target = &after[..end];
    let len = 2 + close + 2 + end + 1;
    if let Some(id) = target.strip_prefix("user:") {
        let id = Uuid::parse_str(id).ok()?;
        return Some((len, Mention::Person { id, name: label.to_string() }));
    }
    if let Some(id) = target.strip_prefix("doc:") {
        let id = Uuid::parse_str(id).ok()?;
        return Some((len, Mention::Doc { id, title: label.to_string() }));
    }
    for (scheme, image) in [("image:", true), ("file:", false)] {
        if let Some(id) = target.strip_prefix(scheme) {
            let id = Uuid::parse_str(id).ok()?;
            return Some((len, Mention::File { id, name: label.to_string(), image }));
        }
    }
    None
}

/// `@KEY-N`: a project key (`[A-Z][A-Z0-9]{0,4}`), a dash and a number, not followed by a letter
/// or digit.
fn task_mention(s: &str) -> Option<(usize, Mention)> {
    let (len, key, number) = task_ref(s.strip_prefix('@')?)?;
    Some((len + 1, Mention::Task { key, number }))
}

/// A work item's id at the start of `s` (`WEB-14`): its length, key and number.
pub fn task_ref(s: &str) -> Option<(usize, String, i64)> {
    let bytes = s.as_bytes();
    let key_len = bytes.iter().take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit()).count();
    if key_len == 0 || key_len > 5 || !bytes[0].is_ascii_uppercase() || bytes.get(key_len) != Some(&b'-') {
        return None;
    }
    let digits = bytes[key_len + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let len = key_len + 1 + digits;
    if s[len..].chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let number = s[key_len + 1..len].parse().ok()?;
    Some((len, s[..key_len].to_string(), number))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uid(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn channel_names_are_trimmed_lower_case_and_dashed() {
        assert_eq!(channel_name("  Design Review ").unwrap(), "design-review");
        assert_eq!(channel_name("#general").unwrap(), "general");
        assert_eq!(channel_name("فريق   التصميم").unwrap(), "فريق-التصميم");
        assert!(channel_name("   ").is_err());
        assert!(channel_name("#").is_err());
        assert!(channel_name(&"a".repeat(MAX_CHANNEL_NAME)).is_ok());
        assert!(channel_name(&"a".repeat(MAX_CHANNEL_NAME + 1)).is_err());
        assert_eq!(project_channel_name("WEB"), "web");
    }

    #[test]
    fn a_message_has_text_and_keeps_its_indentation() {
        assert!(message_body("  \n ").is_err());
        assert_eq!(message_body("    let x = 1;\n").unwrap(), "    let x = 1;");
        assert_eq!(message_body("مرحبا  ").unwrap(), "مرحبا");
        assert!(message_body(&"x".repeat(MAX_MESSAGE + 1)).is_err());
    }

    #[test]
    fn search_reads_mentions_by_their_names() {
        let text = format!(
            "{} see @WEB-14 and {} `@[x](user:{})`",
            person_mention(uid(1), "Lina Haddad"),
            doc_mention(uid(2), "خطة الإطلاق"),
            uid(3)
        );
        assert_eq!(plain_text(&text), format!("@Lina Haddad see @WEB-14 and @خطة الإطلاق `@[x](user:{})`", uid(3)));
        assert_eq!(plain_text("no mentions"), "no mentions");
    }

    #[test]
    fn a_dm_has_one_key_per_pair() {
        assert_eq!(dm_key(uid(1), uid(2)), dm_key(uid(2), uid(1)));
        assert_ne!(dm_key(uid(1), uid(2)), dm_key(uid(1), uid(3)));
    }

    #[test]
    fn mentions_of_people_work_items_and_pages_are_found_with_their_place() {
        let maya = uid(7);
        let page = uid(9);
        let text = format!(
            "{} can you look at @WEB-14 and {}?",
            person_mention(maya, "Maya Chen"),
            doc_mention(page, "Release [v2]")
        );
        let found = scan(&text);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[0].mention, Mention::Person { id: maya, name: "Maya Chen".into() });
        assert_eq!(&text[found[0].range.clone()], person_mention(maya, "Maya Chen"));
        assert_eq!(found[1].mention, Mention::Task { key: "WEB".into(), number: 14 });
        assert_eq!(&text[found[1].range.clone()], "@WEB-14");
        assert_eq!(found[2].mention, Mention::Doc { id: page, title: "Release v2".into() });
        assert_eq!(mentioned_people(&text), vec![maya]);
    }

    #[test]
    fn arabic_names_and_text_around_mentions_keep_their_offsets() {
        let noura = uid(3);
        let text = format!("شكراً يا {} وانظر @HOME-13.", person_mention(noura, "نورة العتيبي"));
        let found = scan(&text);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].mention, Mention::Person { id: noura, name: "نورة العتيبي".into() });
        assert_eq!(&text[found[1].range.clone()], "@HOME-13");
    }

    #[test]
    fn what_only_looks_like_a_mention_is_not_one() {
        // An email, a lower-case key, a key that runs on, a bad id, an unknown kind of link.
        for text in [
            "write to rami@WEB-14.example",
            "@web-14",
            "@WEB-14x",
            "@WEBSITE-1",
            "@[Maya](user:not-a-uuid)",
            "@[Maya](mailto:maya@acme.test)",
            "[Maya](user:00000000-0000-0000-0000-000000000007)",
        ] {
            assert!(scan(text).is_empty(), "{text}");
        }
        assert_eq!(scan("(@OB-7)").len(), 1, "punctuation around a mention is fine");
    }

    #[test]
    fn mentions_in_code_are_code() {
        let maya = person_mention(uid(7), "Maya");
        let text = format!("```\n{maya} @WEB-1\n```\nsee `@WEB-2` and @WEB-3 {maya}");
        let found = scan(&text);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].mention, Mention::Task { key: "WEB".into(), number: 3 });
        assert_eq!(&text[found[1].range.clone()], maya);
        // An unclosed backtick is just a character.
        assert_eq!(scan("it`s @WEB-4").len(), 1);
    }

    #[test]
    fn the_composer_shows_mentions_by_name_and_stores_them_with_their_ids() {
        let (maya, sam1, sam2, page) = (uid(7), uid(8), uid(9), uid(10));
        let named = vec![Named::person(maya, "Maya Chen"), Named::person(sam1, "Sam"), Named::page(page, "خطة")];
        let text = "@Maya Chen and @Sam, see @خطة and @WEB-2. Not @Maya Chenko, `@Sam`, or sam@Sam.";
        let stored = storable(text, &named);
        assert_eq!(
            stored,
            format!(
                "{} and {}, see {} and @WEB-2. Not @Maya Chenko, `@Sam`, or sam@Sam.",
                person_mention(maya, "Maya Chen"),
                person_mention(sam1, "Sam"),
                doc_mention(page, "خطة")
            )
        );
        // Back to the composer to edit: the same text, the same names.
        let (shown, back) = readable(&stored);
        assert_eq!(shown, text);
        assert_eq!(back, named);
        // The longest name wins; of two with one name, the one picked last.
        let both = vec![Named::person(sam1, "Sam"), Named::person(sam2, "Sam Lee"), Named::person(sam2, "Sam")];
        assert_eq!(
            storable("@Sam Lee @Sam", &both),
            format!("{} {}", person_mention(sam2, "Sam Lee"), person_mention(sam2, "Sam"))
        );
        assert_eq!(storable("@Maya Chen", &[]), "@Maya Chen", "a name typed, not picked, is text");
    }

    #[test]
    fn typing_after_an_at_sign_asks_for_suggestions_until_a_space() {
        assert_eq!(mention_query("hi @ma", 6), Some((3, "ma")));
        assert_eq!(mention_query("hi @", 4), Some((3, "")));
        assert_eq!(mention_query("hi @مها", "hi @مها".len()), Some((3, "مها")));
        assert_eq!(mention_query("hi @ma x", 8), None, "a space ends it");
        assert_eq!(mention_query("mail rami@acme", 14), None, "an email address isn't a mention");
        assert_eq!(mention_query("@ma", 2), Some((0, "m")), "only what is before the caret");
        assert_eq!(mention_query("x", 9), None);
        let (text, caret) = complete("hi @ma there", 3, 6, "@Maya Chen");
        assert_eq!((text.as_str(), caret), ("hi @Maya Chen  there", 14));
    }

    #[test]
    fn link_text_drops_brackets_so_the_mention_stays_whole() {
        let text = person_mention(uid(1), "A [team] lead");
        assert_eq!(scan(&text)[0].mention, Mention::Person { id: uid(1), name: "A team lead".into() });
    }
}
