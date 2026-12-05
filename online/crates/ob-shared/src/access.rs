//! The one access rule. `ob_project_level` in migration 0007 is its SQL twin, and a server test
//! checks they agree on every combination.
use serde::{Deserialize, Serialize};

use crate::error::Invalid;
use crate::model::{ProjectRole, Visibility, WorkspaceRole};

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
    fn a_guest_cannot_be_a_manager() {
        assert!(check_project_role(WorkspaceRole::Guest, ProjectRole::Manager).is_err());
        assert!(check_project_role(WorkspaceRole::Guest, ProjectRole::Editor).is_ok());
        assert!(check_project_role(WorkspaceRole::Member, ProjectRole::Manager).is_ok());
    }
}
