//! Lane rules: one backlog, kept first; new lanes go before the first Done lane.
use crate::error::Invalid;
use crate::model::TaskStatus;

/// Where a new lane of `status` goes among `lanes` (statuses in board order, backlog first).
pub fn new_lane_index(lanes: &[TaskStatus], status: TaskStatus) -> Result<usize, Invalid> {
    if status == TaskStatus::Backlog {
        return Err(Invalid::new("A project has a single backlog."));
    }
    Ok(match status {
        TaskStatus::Done => lanes.len(),
        _ => lanes.iter().position(|s| *s == TaskStatus::Done).unwrap_or(lanes.len()),
    })
}

pub fn check_status_change(from: TaskStatus, to: TaskStatus) -> Result<(), Invalid> {
    if from == TaskStatus::Backlog || to == TaskStatus::Backlog {
        return Err(Invalid::new("The backlog stays the backlog. Other lanes can be To Do, In Progress, or Done."));
    }
    Ok(())
}

pub fn check_movable(status: TaskStatus) -> Result<(), Invalid> {
    if status == TaskStatus::Backlog {
        return Err(Invalid::new("The backlog is not on the board."));
    }
    Ok(())
}

pub fn check_deletable(status: TaskStatus) -> Result<(), Invalid> {
    if status == TaskStatus::Backlog {
        return Err(Invalid::new("The backlog can't be deleted."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use TaskStatus::*;

    #[test]
    fn new_lanes_go_before_done_and_never_become_a_second_backlog() {
        let lanes = [Backlog, Todo, Doing, Done];
        assert_eq!(new_lane_index(&lanes, Doing).unwrap(), 3);
        assert_eq!(new_lane_index(&lanes, Done).unwrap(), 4);
        assert_eq!(new_lane_index(&[Backlog, Todo], Todo).unwrap(), 2);
        assert!(new_lane_index(&lanes, Backlog).is_err());
        assert!(check_status_change(Backlog, Todo).is_err());
        assert!(check_status_change(Todo, Backlog).is_err());
        assert!(check_status_change(Todo, Done).is_ok());
        assert!(check_movable(Backlog).is_err());
        assert!(check_deletable(Backlog).is_err());
    }
}
