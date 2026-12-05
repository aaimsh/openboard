//! The one access rule. `ob_project_level` in migration 0007 is its SQL twin, and a server test
//! checks they agree on every combination.
use serde::{Deserialize, Serialize};

use crate::error::Invalid;
use crate::model::{ChannelKind, ProjectRole, Visibility, WorkspaceRole};

/// What someone may do in a project. Ordered: each level includes the ones below it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    None,
    View,
    Edit,
    Manage,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::None => "none",
            Level::View => "view",
            Level::Edit => "edit",
            Level::Manage => "manage",
        }
    }
}

/// The person's side: their workspace role, whether they are deactivated, and their row in the
/// project's member list, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Person {
    pub role: WorkspaceRole,
    pub deactivated: bool,
    pub project_role: Option<ProjectRole>,
}

/// The project's side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectFacts {
    pub visibility: Visibility,
    pub archived: bool,
}

pub fn project_level(person: Person, project: ProjectFacts) -> Level {
    if person.deactivated {
        return Level::None;
    }
    let level = match (person.role, person.project_role, project.visibility) {
        (WorkspaceRole::Owner | WorkspaceRole::Admin, _, _) => Level::Manage,
        (_, Some(ProjectRole::Manager), _) => Level::Manage,
        (_, Some(ProjectRole::Editor), _) => Level::Edit,
        (_, Some(ProjectRole::Viewer), _) => Level::View,
        (WorkspaceRole::Member, None, Visibility::Open) => Level::Edit,
        (WorkspaceRole::Member, None, Visibility::Private) => Level::None,
        (WorkspaceRole::Guest, None, _) => Level::None,
    };
    // An archived project caps edit at view; managers keep manage to unarchive it.
    if project.archived && level == Level::Edit { Level::View } else { level }
}

/// A guest cannot be a project manager.
pub fn check_project_role(role: WorkspaceRole, project_role: ProjectRole) -> Result<(), Invalid> {
    if role == WorkspaceRole::Guest && project_role == ProjectRole::Manager {
        return Err(Invalid::on("role", "A guest can be an editor or a viewer, not a manager."));
    }
    Ok(())
}

/// A channel, from one person's side: its kind, whether they are in it (private channels and
/// direct messages keep member rows), and their level on its project (project channels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelFacts {
    pub kind: ChannelKind,
    pub member: bool,
    pub project_level: Level,
}

/// Who sees a channel. Public: the owner, admins and members, not guests. A project's channel:
/// whoever sees the project. Private channels and direct messages: the people in them, whatever
/// their role. Deactivated people see none. Reading a channel never grants access to it.
/// `ob_channel_visible` in migration 0009 is its SQL twin.
pub fn channel_visible(role: WorkspaceRole, deactivated: bool, channel: ChannelFacts) -> bool {
    if deactivated {
        return false;
    }
    match channel.kind {
        ChannelKind::Public => role != WorkspaceRole::Guest,
        ChannelKind::Project => channel.project_level != Level::None,
        ChannelKind::Private | ChannelKind::Dm => channel.member,
    }
}

/// Posting needs sight of the channel; an archived project's channel is read-only. A project's
/// viewers post in its channel.
pub fn can_post(visible: bool, kind: ChannelKind, project_archived: bool) -> bool {
    visible && !(kind == ChannelKind::Project && project_archived)
}

/// Guests can't create channels; the owner, admins and members can.
pub fn can_create_channel(role: WorkspaceRole) -> bool {
    role != WorkspaceRole::Guest
}

/// Every channel combination, for tests that compare implementations.
pub fn all_channel_combinations() -> Vec<(WorkspaceRole, bool, ChannelFacts)> {
    let mut out = Vec::new();
    for &role in WorkspaceRole::ALL {
        for deactivated in [false, true] {
            for &kind in ChannelKind::ALL {
                for member in [false, true] {
                    for project_level in [Level::None, Level::View, Level::Edit, Level::Manage] {
                        out.push((role, deactivated, ChannelFacts { kind, member, project_level }));
                    }
                }
            }
        }
    }
    out
}

/// Every combination the matrix covers, for tests that compare implementations.
pub fn all_combinations() -> Vec<(Person, ProjectFacts)> {
    let mut out = Vec::new();
    for &role in WorkspaceRole::ALL {
        for deactivated in [false, true] {
            for project_role in [None, Some(ProjectRole::Manager), Some(ProjectRole::Editor), Some(ProjectRole::Viewer)]
            {
                for &visibility in Visibility::ALL {
                    for archived in [false, true] {
                        out.push((Person { role, deactivated, project_role }, ProjectFacts { visibility, archived }));
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Level::{Edit, Manage, View};

    fn level(role: WorkspaceRole, project_role: Option<ProjectRole>, visibility: Visibility) -> Level {
        project_level(Person { role, deactivated: false, project_role }, ProjectFacts { visibility, archived: false })
    }

    #[test]
    fn project_level_matches_the_matrix() {
        use ProjectRole as P;
        use Visibility::{Open, Private};
        use WorkspaceRole as W;
        // owner, admin: any or none -> manage, open or private
        for role in [W::Owner, W::Admin] {
            for pr in [None, Some(P::Manager), Some(P::Editor), Some(P::Viewer)] {
                assert_eq!(level(role, pr, Open), Manage);
                assert_eq!(level(role, pr, Private), Manage);
            }
        }
        // member with a project role: manage / edit / view, open or private
        for vis in [Open, Private] {
            assert_eq!(level(W::Member, Some(P::Manager), vis), Manage);
            assert_eq!(level(W::Member, Some(P::Editor), vis), Edit);
            assert_eq!(level(W::Member, Some(P::Viewer), vis), View);
        }
        // member, no role: edit on open, none on private
        assert_eq!(level(W::Member, None, Open), Edit);
        assert_eq!(level(W::Member, None, Private), Level::None);
        // guest: editor / viewer as given, none without a row
        for vis in [Open, Private] {
            assert_eq!(level(W::Guest, Some(P::Editor), vis), Edit);
            assert_eq!(level(W::Guest, Some(P::Viewer), vis), View);
            assert_eq!(level(W::Guest, None, vis), Level::None);
        }
        // deactivated: none, whatever else
        for (mut person, project) in all_combinations() {
            person.deactivated = true;
            assert_eq!(project_level(person, project), Level::None);
        }
        // archived caps edit at view and leaves the rest
        for (person, project) in all_combinations() {
            let open = project_level(person, ProjectFacts { archived: false, ..project });
            let archived = project_level(person, ProjectFacts { archived: true, ..project });
            assert_eq!(archived, if open == Edit { View } else { open });
        }
    }

    #[test]
    fn channel_visibility_follows_kind_membership_and_project_access() {
        use ChannelKind::{Dm, Private, Project, Public};
        use WorkspaceRole as W;
        let facts = |kind, member, project_level| ChannelFacts { kind, member, project_level };
        // Public: everyone but guests, member row or not.
        for role in [W::Owner, W::Admin, W::Member] {
            assert!(channel_visible(role, false, facts(Public, false, Level::None)));
        }
        assert!(!channel_visible(W::Guest, false, facts(Public, false, Level::None)));
        assert!(!channel_visible(W::Guest, false, facts(Public, true, Level::Manage)), "a row doesn't let a guest in");
        // A project's channel follows the project, for every role.
        for &role in W::ALL {
            assert!(!channel_visible(role, false, facts(Project, false, Level::None)));
            assert!(!channel_visible(role, false, facts(Project, true, Level::None)), "a row doesn't let anyone in");
            for level in [View, Edit, Manage] {
                assert!(channel_visible(role, false, facts(Project, false, level)));
            }
        }
        // Private channels and direct messages: member rows only, even for the owner.
        for &role in W::ALL {
            for kind in [Private, Dm] {
                assert!(channel_visible(role, false, facts(kind, true, Level::None)));
                assert!(!channel_visible(role, false, facts(kind, false, Level::Manage)));
            }
        }
        // Deactivated: nothing.
        for (role, _, channel) in all_channel_combinations() {
            assert!(!channel_visible(role, true, channel));
        }
    }

    #[test]
    fn an_archived_projects_channel_is_read_only_and_guests_create_no_channels() {
        assert!(can_post(true, ChannelKind::Project, false));
        assert!(!can_post(true, ChannelKind::Project, true));
        assert!(can_post(true, ChannelKind::Public, true), "only project channels follow an archive");
        assert!(!can_post(false, ChannelKind::Public, false));
        assert!(!can_create_channel(WorkspaceRole::Guest));
        for role in [WorkspaceRole::Owner, WorkspaceRole::Admin, WorkspaceRole::Member] {
            assert!(can_create_channel(role));
        }
    }

    #[test]
    fn a_guest_cannot_be_a_manager() {
        assert!(check_project_role(WorkspaceRole::Guest, ProjectRole::Manager).is_err());
        assert!(check_project_role(WorkspaceRole::Guest, ProjectRole::Editor).is_ok());
        assert!(check_project_role(WorkspaceRole::Member, ProjectRole::Manager).is_ok());
    }
}
