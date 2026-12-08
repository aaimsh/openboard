//! The records' enums, as stored (`text` with CHECK) and as sent. Status comes from the lane.
use serde::{Deserialize, Serialize};

macro_rules! text_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $text:literal / $display:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
        pub enum $name {
            $($(#[$vmeta])* #[serde(rename = $text)] $variant),+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The stored and wire form.
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }

            /// How people see it (history, menus).
            pub fn display(self) -> &'static str {
                match self { $($name::$variant => $display),+ }
            }

            pub fn parse(value: &str) -> Option<Self> {
                match value { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

text_enum! {
    /// The category of a lane. A task's status is always the status of its lane.
    TaskStatus { Backlog = "backlog" / "Backlog", Todo = "todo" / "To Do", Doing = "doing" / "In Progress", Done = "done" / "Done" }
}

text_enum! {
    #[derive(Default)]
    Priority {
        /// Files from before format version 3 call this "normal".
        #[default]
        #[serde(alias = "normal")]
        NoPriority = "none" / "No priority",
        Low = "low" / "Low",
        Medium = "medium" / "Medium",
        High = "high" / "High",
        Urgent = "urgent" / "Urgent",
    }
}

text_enum! {
    #[derive(Default)]
    TaskKind { #[default] Task = "task" / "Task", Bug = "bug" / "Bug", Feature = "feature" / "Feature", Improvement = "improvement" / "Improvement" }
}

text_enum! {
    #[derive(Default)]
    ThemeMode { #[default] Auto = "auto" / "Auto", Light = "light" / "Light", Dark = "dark" / "Dark" }
}

text_enum! {
    /// Open projects are seen by every member; private ones only by the people added to them.
    Visibility { Open = "open" / "Open", Private = "private" / "Private" }
}

text_enum! {
    WorkspaceRole { Owner = "owner" / "Owner", Admin = "admin" / "Admin", Member = "member" / "Member", Guest = "guest" / "Guest" }
}

text_enum! {
    ProjectRole { Manager = "manager" / "Manager", Editor = "editor" / "Editor", Viewer = "viewer" / "Viewer" }
}

text_enum! {
    PinKind { Task = "task" / "Task", Module = "module" / "Module" }
}

text_enum! {
    /// Public channels are for owner, admins and members; a project's channel follows access to
    /// the project; private channels and direct messages are for the people in them.
    ChannelKind { Public = "public" / "Public", Private = "private" / "Private", Project = "project" / "Project", Dm = "dm" / "Direct message" }
}

text_enum! {
    /// What an API token may do: read only, or read and change what its person could.
    TokenScope { Read = "read" / "Read only", Write = "write" / "Read and change" }
}

impl WorkspaceRole {
    /// Owner and admin: invites, reset links, audit, import, and manage on every project.
    pub fn is_staff(self) -> bool {
        matches!(self, WorkspaceRole::Owner | WorkspaceRole::Admin)
    }
}

pub const PROJECT_COLORS: [&str; 8] = ["indigo", "blue", "teal", "green", "orange", "pink", "purple", "red"];
pub const DEFAULT_PROJECT_ICON: &str = "folder";
pub const DEFAULT_THEME_INTENSITY: i64 = 50;
pub const MAX_THEME_COLORS: usize = 3;

/// The lanes a new project starts with, in order.
pub const DEFAULT_LANES: [(&str, TaskStatus); 4] = [
    ("Backlog", TaskStatus::Backlog),
    ("To Do", TaskStatus::Todo),
    ("In Progress", TaskStatus::Doing),
    ("Done", TaskStatus::Done),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_round_trip_their_text() {
        for s in TaskStatus::ALL {
            assert_eq!(TaskStatus::parse(s.as_str()), Some(*s));
            assert_eq!(serde_json::to_string(s).unwrap(), format!("\"{}\"", s.as_str()));
        }
        assert_eq!(serde_json::from_str::<Priority>("\"normal\"").unwrap(), Priority::NoPriority);
        assert_eq!(Priority::NoPriority.as_str(), "none");
        assert_eq!(TaskStatus::Doing.display(), "In Progress");
        assert_eq!(WorkspaceRole::parse("guest"), Some(WorkspaceRole::Guest));
        assert_eq!(WorkspaceRole::parse("Guest"), None);
    }
}
