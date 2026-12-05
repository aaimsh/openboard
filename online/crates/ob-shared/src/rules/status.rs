//! Completion time follows the lane's status. The time is passed in: no clock here.
use chrono::{DateTime, Utc};

use crate::model::TaskStatus;

/// Moving into Done stamps the completion time; staying in Done keeps it; moving out clears it.
pub fn completed_at(
    from: TaskStatus,
    to: TaskStatus,
    was: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    match (from, to) {
        (TaskStatus::Done, TaskStatus::Done) => was.or(Some(now)),
        (_, TaskStatus::Done) => Some(now),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completion_time_follows_done() {
        let t1 = DateTime::from_timestamp(1, 0).unwrap();
        let t2 = DateTime::from_timestamp(2, 0).unwrap();
        assert_eq!(completed_at(TaskStatus::Todo, TaskStatus::Done, None, t2), Some(t2));
        assert_eq!(completed_at(TaskStatus::Done, TaskStatus::Done, Some(t1), t2), Some(t1));
        assert_eq!(completed_at(TaskStatus::Done, TaskStatus::Doing, Some(t1), t2), None);
        assert_eq!(completed_at(TaskStatus::Backlog, TaskStatus::Todo, None, t2), None);
    }
}
