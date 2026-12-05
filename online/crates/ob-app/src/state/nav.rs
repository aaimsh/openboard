//! Where the window is: one content view at a time. A view of something the person can't see
//! (a hidden or deleted project) shows "Not found", the same answer the server gives.
use ob_shared::access::Level;
use ob_shared::records::Snapshot;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Board,
    Archive,
    LabelsAndModules,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Board, Tab::Archive, Tab::LabelsAndModules];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Board => "Board",
            Tab::Archive => "Archive",
            Tab::LabelsAndModules => "Labels and modules",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Home,
    Assigned,
    Pinned,
    Project {
        id: Uuid,
        tab: Tab,
    },
    NotFound,
}

impl View {
    pub fn project(&self) -> Option<Uuid> {
        match self {
            View::Project { id, .. } => Some(*id),
            _ => None,
        }
    }

    /// The view as it can be shown to this person now.
    pub fn resolve(self, snap: &Snapshot) -> View {
        match self {
            View::Project { id, .. } if ob_client::query::level(snap, id) == Level::None => View::NotFound,
            other => other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_the_person_cannot_see_is_not_found() {
        let snap: Snapshot = serde_json::from_value(serde_json::json!({
            "workspace": {"id": Uuid::nil(), "name": "W", "slug": "w"},
            "head_seq": 0, "me": Uuid::nil(), "people": {}, "projects": {}, "project_members": [],
            "lanes": {}, "labels": {}, "modules": {}, "tasks": {}, "pins": {}
        }))
        .unwrap();
        let hidden = View::Project { id: Uuid::from_u128(5), tab: Tab::Board };
        assert_eq!(hidden.resolve(&snap), View::NotFound);
        assert_eq!(View::Home.resolve(&snap), View::Home);
    }
}
