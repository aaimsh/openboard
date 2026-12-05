//! Task history. Typing reaches the server as several saves; a title or notes change by the same
//! person, to the same field, within 60 s of the task's latest change extends that entry instead of
//! adding one. Typed back to where it began, the entry goes away. Another person's change never
//! folds into someone else's entry.
use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

pub const TEXT_EDIT_WINDOW: Duration = Duration::seconds(60);

/// The fields whose changes fold.
pub fn folds(field: &str) -> bool {
    matches!(field, "title" | "notes")
}

/// The task's latest history entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LatestChange<'a> {
    pub actor: Option<Uuid>,
    pub field: &'a str,
    pub at: DateTime<Utc>,
    pub old_value: &'a str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Record {
    /// Add a new entry.
    Append,
    /// Set the latest entry's new value and time.
    Extend,
    /// Delete the latest entry: the text is back where it began.
    Remove,
}

pub fn record_text(
    latest: Option<&LatestChange<'_>>,
    actor: Option<Uuid>,
    field: &str,
    new_value: &str,
    now: DateTime<Utc>,
) -> Record {
    match latest {
        Some(last)
            if folds(field) && last.field == field && last.actor == actor && now - last.at < TEXT_EDIT_WINDOW =>
        {
            if last.old_value == new_value { Record::Remove } else { Record::Extend }
        }
        _ => Record::Append,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(s, 0).unwrap()
    }

    #[test]
    fn history_fold_extends_within_the_window() {
        let me = Some(Uuid::from_u128(1));
        let last = LatestChange { actor: me, field: "title", at: at(100), old_value: "Plan" };
        assert_eq!(record_text(Some(&last), me, "title", "Plan trip", at(130)), Record::Extend);
        assert_eq!(record_text(Some(&last), me, "title", "Plan trip", at(160)), Record::Append);
        assert_eq!(record_text(Some(&last), me, "notes", "x", at(101)), Record::Append);
        assert_eq!(record_text(None, me, "title", "x", at(101)), Record::Append);
        let status = LatestChange { actor: me, field: "status", at: at(100), old_value: "To Do" };
        assert_eq!(record_text(Some(&status), me, "status", "Done", at(101)), Record::Append);
    }

    #[test]
    fn history_fold_never_joins_another_actor() {
        let last = LatestChange { actor: Some(Uuid::from_u128(1)), field: "notes", at: at(100), old_value: "" };
        assert_eq!(record_text(Some(&last), Some(Uuid::from_u128(2)), "notes", "hi", at(101)), Record::Append);
    }

    #[test]
    fn history_fold_typed_back_removes_the_entry() {
        let me = Some(Uuid::from_u128(1));
        let last = LatestChange { actor: me, field: "title", at: at(100), old_value: "Plan" };
        assert_eq!(record_text(Some(&last), me, "title", "Plan", at(110)), Record::Remove);
    }
}
