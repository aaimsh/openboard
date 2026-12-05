//! Where the window is: one content view at a time. A view of something the person can't see
//! (a hidden or deleted project) shows "Not found", the same answer the server gives.
use ob_shared::access::Level;
use ob_shared::records::Snapshot;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Board,
    /// The project's numbers and lists, as the Mac app's Overview.
    Overview,
    /// The project's pages.
    Docs,
    Archive,
    LabelsAndModules,
    /// Visibility and who can do what, with why.
    Access,
}

impl Tab {
    pub const ALL: [Tab; 6] = [Tab::Board, Tab::Overview, Tab::Docs, Tab::Archive, Tab::LabelsAndModules, Tab::Access];

    pub fn title(self) -> &'static str {
        match self {
            Tab::Board => "Board",
            Tab::Overview => "Overview",
            Tab::Docs => "Docs",
            Tab::Archive => "Archive",
            Tab::LabelsAndModules => "Labels and modules",
            Tab::Access => "Members & access",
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
    /// The owner's and admins' screens.
    Members,
    Invites,
    Audit,
    /// The signed-in person's name, password and sessions.
    Account,
    /// How the app looks and works on this computer.
    Settings,
    /// A channel or direct message.
    Channel(Uuid),
    /// A page, of the workspace or of a project.
    Doc(Uuid),
    NotFound,
}

impl View {
    pub fn project(&self) -> Option<Uuid> {
        match self {
            View::Project { id, .. } => Some(*id),
            _ => None,
        }
    }

    /// The owner's and admins' screens.
    pub fn staff_only(self) -> bool {
        matches!(self, View::Members | View::Invites | View::Audit)
    }

    /// The view as it can be shown to this person now.
    pub fn resolve(self, snap: &Snapshot) -> View {
        let staff = ob_client::query::my_role(snap).is_some_and(|r| r.is_staff());
        match self {
            View::Project { id, .. } if ob_client::query::level(snap, id) == Level::None => View::NotFound,
            View::Channel(id) if !snap.channels.contains_key(&id) => View::NotFound,
            View::Doc(id) if snap.docs.get(&id).is_none_or(|d| ob_client::docs::level(snap, d) == Level::None) => {
                View::NotFound
            }
            v if v.staff_only() && !staff => View::NotFound,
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

    #[test]
    fn members_invites_and_the_audit_log_are_for_the_owner_and_admins() {
        use ob_client::fixtures::{GUEST, MEMBER, OWNER, world};
        for view in [View::Members, View::Invites, View::Audit] {
            assert_eq!(view.resolve(&world(OWNER)), view);
            assert_eq!(view.resolve(&world(MEMBER)), View::NotFound);
            assert_eq!(view.resolve(&world(GUEST)), View::NotFound);
        }
        assert_eq!(View::Account.resolve(&world(GUEST)), View::Account, "everyone has an account");
    }

    #[test]
    fn a_channel_the_person_cannot_see_is_not_found() {
        use ob_client::fixtures::{GENERAL, GUEST, LEADS, MEMBER, WEB_CHANNEL, chat_world, uid};
        let guest = chat_world(GUEST);
        assert_eq!(View::Channel(uid(WEB_CHANNEL)).resolve(&guest), View::Channel(uid(WEB_CHANNEL)));
        for hidden in [GENERAL, LEADS] {
            assert_eq!(View::Channel(uid(hidden)).resolve(&guest), View::NotFound, "guests see only project channels");
        }
        assert_eq!(View::Channel(uid(LEADS)).resolve(&chat_world(MEMBER)), View::Channel(uid(LEADS)));
        assert_eq!(View::Channel(uid(999)).resolve(&chat_world(MEMBER)), View::NotFound);
    }

    #[test]
    fn a_page_the_person_cannot_see_is_not_found() {
        use ob_client::fixtures::{GUEST, HANDBOOK, MEMBER, PLAN, SPEC, docs_world, uid};
        let member = docs_world(MEMBER);
        assert_eq!(View::Doc(uid(HANDBOOK)).resolve(&member), View::Doc(uid(HANDBOOK)));
        assert_eq!(View::Doc(uid(SPEC)).resolve(&member), View::NotFound, "a private project's page");
        let guest = docs_world(GUEST);
        assert_eq!(View::Doc(uid(HANDBOOK)).resolve(&guest), View::NotFound, "guests see no workspace pages");
        assert_eq!(View::Doc(uid(PLAN)).resolve(&guest), View::Doc(uid(PLAN)));
        // The person's access changed after the page arrived: hidden from then on.
        let mut member = member;
        member.people.get_mut(&uid(MEMBER)).unwrap().role = ob_shared::model::WorkspaceRole::Guest;
        assert_eq!(View::Doc(uid(HANDBOOK)).resolve(&member), View::NotFound);
    }

    #[test]
    fn a_project_has_the_prototypes_tabs_with_archive_and_labels_between() {
        assert_eq!(Tab::ALL, [Tab::Board, Tab::Overview, Tab::Docs, Tab::Archive, Tab::LabelsAndModules, Tab::Access]);
        assert_eq!(Tab::Overview.title(), "Overview");
    }
}
