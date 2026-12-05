//! Pages: titles and text, the tree, revisions and the one-editor lease. Rules only, no clock:
//! callers pass `now`.
use std::collections::BTreeMap;

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::error::Invalid;
use crate::records::{DocLease, DocRecord, RevisionNote};

/// The most a page's text may hold, in bytes.
pub const MAX_DOC_BYTES: usize = 256 * 1024;
/// The most characters in a page's title.
pub const MAX_DOC_TITLE: usize = 200;
/// How long the lease lasts after the holder's last frame.
pub const LEASE_SECONDS: i64 = 30;
/// The least time between two frames of text from one connection.
pub const FRAME_EVERY_MS: u64 = 250;
/// Saves by one person within this long of their last revision fold into it.
pub const FOLD_MINUTES: i64 = 5;
/// The title a new page gets.
pub const UNTITLED: &str = "Untitled";

/// A page's title as stored: one line, trimmed, not empty, not too long.
pub fn doc_title(value: &str) -> Result<String, Invalid> {
    let title: Vec<&str> = value.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let title = title.join(" ");
    if title.is_empty() {
        return Err(Invalid::on("title", "A page needs a title."));
    }
    if title.chars().count() > MAX_DOC_TITLE {
        return Err(Invalid::on("title", format!("A page title has at most {MAX_DOC_TITLE} characters.")));
    }
    Ok(title)
}

/// A page's text as stored: as written, with Windows line ends made plain, and not too long.
pub fn doc_content(value: &str) -> Result<String, Invalid> {
    let content = value.replace("\r\n", "\n");
    if content.len() > MAX_DOC_BYTES {
        return Err(Invalid::on("content", format!("A page holds at most {} KB of text.", MAX_DOC_BYTES / 1024)));
    }
    Ok(content)
}

/// Until when a lease taken or renewed now lasts.
pub fn lease_until(now: DateTime<Utc>) -> DateTime<Utc> {
    now + Duration::seconds(LEASE_SECONDS)
}

/// Who holds the lease now, if anyone: a lease past its time is free.
pub fn holder(lease: Option<&DocLease>, now: DateTime<Utc>) -> Option<Uuid> {
    lease.filter(|l| l.until > now).map(|l| l.user_id)
}

/// Whether `me` may edit now: nobody else holds the lease.
pub fn free_for(lease: Option<&DocLease>, me: Uuid, now: DateTime<Utc>) -> bool {
    holder(lease, now).is_none_or(|u| u == me)
}

/// Whether a save by `actor` at `now` folds into the page's last revision (who wrote it, when, and
/// how it began): it is theirs, was written less than [`FOLD_MINUTES`] ago, and is not a restore,
/// which stays as it was restored.
pub fn folds_into(last: Option<(Option<Uuid>, DateTime<Utc>, RevisionNote)>, actor: Uuid, now: DateTime<Utc>) -> bool {
    last.is_some_and(|(by, at, note)| {
        by == Some(actor) && now - at < Duration::minutes(FOLD_MINUTES) && note != RevisionNote::Restored
    })
}

/// Whether putting `page` under `parent` would put it below itself.
pub fn would_cycle(page: Uuid, parent: Option<Uuid>, parent_of: impl Fn(Uuid) -> Option<Uuid>) -> bool {
    let mut at = parent;
    // A tree already holding a loop would never end; it can't be deeper than this.
    for _ in 0..10_000 {
        match at {
            None => return false,
            Some(p) if p == page => return true,
            Some(p) => at = parent_of(p),
        }
    }
    true
}

/// The pages of one place (the workspace's when `project` is `None`), archived or not as asked,
/// as a tree: each with its depth, parents before children, each level in its order. A page whose
/// parent isn't in that list (archived, or out of reach) shows at the top.
pub fn tree(docs: &BTreeMap<Uuid, DocRecord>, project: Option<Uuid>, archived: bool) -> Vec<(usize, Uuid)> {
    let pages: Vec<&DocRecord> =
        docs.values().filter(|d| d.project_id == project && d.archived_at.is_some() == archived).collect();
    let here = |id: Uuid| pages.iter().any(|d| d.id == id);
    let mut children: BTreeMap<Option<Uuid>, Vec<&DocRecord>> = BTreeMap::new();
    for d in &pages {
        let parent = d.parent_id.filter(|p| here(*p));
        children.entry(parent).or_default().push(d);
    }
    for list in children.values_mut() {
        list.sort_by(|a, b| a.position.as_bytes().cmp(b.position.as_bytes()).then(a.id.cmp(&b.id)));
    }
    let mut out = Vec::with_capacity(pages.len());
    let mut stack: Vec<(usize, Uuid)> =
        children.get(&None).map(|l| l.iter().rev().map(|d| (0, d.id)).collect()).unwrap_or_default();
    while let Some((depth, id)) = stack.pop() {
        out.push((depth, id));
        if let Some(list) = children.get(&Some(id)) {
            stack.extend(list.iter().rev().map(|d| (depth + 1, d.id)));
        }
    }
    out
}

/// The page and every page under it, the page first.
pub fn subtree(docs: &BTreeMap<Uuid, DocRecord>, root: Uuid) -> Vec<Uuid> {
    let mut out = vec![root];
    let mut i = 0;
    while i < out.len() {
        let id = out[i];
        let under: Vec<Uuid> =
            docs.values().filter(|d| d.parent_id == Some(id) && !out.contains(&d.id)).map(|d| d.id).collect();
        out.extend(under);
        i += 1;
    }
    out
}

/// The pages directly under `parent` in a place, in order, with their positions (for placing a
/// page among them).
pub fn siblings(docs: &BTreeMap<Uuid, DocRecord>, project: Option<Uuid>, parent: Option<Uuid>) -> Vec<(Uuid, &str)> {
    let mut list: Vec<&DocRecord> =
        docs.values().filter(|d| d.project_id == project && d.parent_id == parent && d.archived_at.is_none()).collect();
    list.sort_by(|a, b| a.position.as_bytes().cmp(b.position.as_bytes()).then(a.id.cmp(&b.id)));
    list.into_iter().map(|d| (d.id, d.position.as_str())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000 + s, 0).unwrap()
    }

    fn uid(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn page(id: u128, project: Option<u128>, parent: Option<u128>, position: &str) -> DocRecord {
        DocRecord {
            id: uid(id),
            project_id: project.map(uid),
            parent_id: parent.map(uid),
            title: format!("page {id}"),
            content: String::new(),
            version: 1,
            position: position.into(),
            archived_at: None,
            created_by: None,
            created_at: at(0),
            updated_by: None,
            updated_at: at(0),
        }
    }

    #[test]
    fn titles_are_trimmed_and_needed_and_text_is_kept_as_written_up_to_its_limit() {
        assert_eq!(doc_title("  Team handbook ").unwrap(), "Team handbook");
        assert_eq!(doc_title("   ").unwrap_err().field, Some("title"));
        assert_eq!(doc_title("Launch\r\nplan\n").unwrap(), "Launch plan", "a title is one line");
        assert!(doc_title(&"ب".repeat(MAX_DOC_TITLE)).is_ok());
        assert!(doc_title(&"ب".repeat(MAX_DOC_TITLE + 1)).is_err());
        assert_eq!(doc_content("  # Title\r\n\r\n- one  \n").unwrap(), "  # Title\n\n- one  \n");
        assert_eq!(doc_content("").unwrap(), "", "a page may be empty");
        assert!(doc_content(&"a".repeat(MAX_DOC_BYTES)).is_ok());
        let err = doc_content(&"a".repeat(MAX_DOC_BYTES + 1)).unwrap_err();
        assert_eq!(err.message, "A page holds at most 256 KB of text.");
        // Arabic letters take two bytes each.
        assert!(doc_content(&"ب".repeat(MAX_DOC_BYTES / 2 + 1)).is_err());
    }

    #[test]
    fn the_lease_is_held_for_thirty_seconds_and_only_by_its_holder() {
        let (me, other) = (uid(1), uid(2));
        let lease = DocLease { doc_id: uid(9), user_id: other, until: lease_until(at(0)) };
        assert_eq!(lease.until, at(30));
        assert_eq!(holder(Some(&lease), at(29)), Some(other));
        assert_eq!(holder(Some(&lease), at(30)), None, "past its time it is free");
        assert_eq!(holder(None, at(0)), None);
        assert!(!free_for(Some(&lease), me, at(29)));
        assert!(free_for(Some(&lease), other, at(29)));
        assert!(free_for(Some(&lease), me, at(31)));
        assert!(free_for(None, me, at(0)));
    }

    #[test]
    fn saves_by_one_person_within_five_minutes_fold_into_one_revision() {
        let (me, other) = (uid(1), uid(2));
        let (created, edited, restored) = (RevisionNote::Created, RevisionNote::Edited, RevisionNote::Restored);
        assert!(folds_into(Some((Some(me), at(0), edited)), me, at(299)));
        assert!(folds_into(Some((Some(me), at(0), created)), me, at(10)), "a new page's first minutes are one");
        assert!(!folds_into(Some((Some(me), at(0), edited)), me, at(300)), "five minutes later: a new one");
        assert!(!folds_into(Some((Some(other), at(0), edited)), me, at(1)), "someone else's: a new one");
        assert!(!folds_into(Some((Some(me), at(0), restored)), me, at(1)), "a restore stays as restored");
        assert!(!folds_into(Some((None, at(0), edited)), me, at(1)));
        assert!(!folds_into(None, me, at(0)));
    }

    #[test]
    fn a_page_never_goes_below_itself() {
        // 1 > 2 > 3, and 4 apart.
        let parents = |id: Uuid| match id.as_u128() {
            2 => Some(uid(1)),
            3 => Some(uid(2)),
            _ => None,
        };
        assert!(would_cycle(uid(1), Some(uid(3)), parents), "under its grandchild");
        assert!(would_cycle(uid(1), Some(uid(1)), parents), "under itself");
        assert!(would_cycle(uid(2), Some(uid(3)), parents));
        assert!(!would_cycle(uid(3), Some(uid(1)), parents), "up the tree is fine");
        assert!(!would_cycle(uid(1), Some(uid(4)), parents));
        assert!(!would_cycle(uid(2), None, parents), "to the top");
        // A tree that already loops answers yes rather than running forever.
        let looping = |id: Uuid| if id == uid(5) { Some(uid(6)) } else { Some(uid(5)) };
        assert!(would_cycle(uid(1), Some(uid(5)), looping));
    }

    #[test]
    fn the_tree_lists_parents_before_children_in_order_and_strays_at_the_top() {
        let mut docs = BTreeMap::new();
        for d in [
            page(1, None, None, "b"),
            page(2, None, Some(1), "b"),
            page(3, None, Some(1), "a"),
            page(4, None, None, "a"),
            page(5, None, Some(3), "a"),
            page(6, Some(100), None, "a"),
            page(7, None, Some(99), "c"),
        ] {
            docs.insert(d.id, d);
        }
        let ids = |t: Vec<(usize, Uuid)>| t.into_iter().map(|(d, id)| (d, id.as_u128())).collect::<Vec<_>>();
        // 7's parent is out of reach, so it shows at the top, in its order.
        assert_eq!(ids(tree(&docs, None, false)), vec![(0, 4), (0, 1), (1, 3), (2, 5), (1, 2), (0, 7)]);
        assert_eq!(ids(tree(&docs, Some(uid(100)), false)), vec![(0, 6)]);
        // Archived pages are listed apart; under an archived parent a live page shows at the top.
        docs.get_mut(&uid(1)).unwrap().archived_at = Some(at(0));
        assert_eq!(ids(tree(&docs, None, false)), vec![(0, 3), (1, 5), (0, 4), (0, 2), (0, 7)]);
        assert_eq!(ids(tree(&docs, None, true)), vec![(0, 1)]);
        let mut under = subtree(&docs, uid(1));
        under.sort();
        assert_eq!(under, vec![uid(1), uid(2), uid(3), uid(5)]);
        assert_eq!(siblings(&docs, None, Some(uid(1))), vec![(uid(3), "a"), (uid(2), "b")]);
        assert_eq!(siblings(&docs, None, None), vec![(uid(4), "a")], "archived pages take no place");
    }
}
