//! A project's Members & access tab: open or private, and everyone the person can see with what
//! they can do in the project and why. People who manage the project change it here; everyone
//! else reads it. A guest is added here to see a project, as editor or viewer, never manager.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    div, prelude::FluentBuilder as _, px,
};
use ob_client::ops::{Op, ProjectPatch};
use ob_client::query::{self, AccessRow};
use ob_shared::access::Level;
use ob_shared::model::{ProjectRole, Visibility, WorkspaceRole};
use ob_shared::records::Snapshot;
use uuid::Uuid;

use super::select::{Opt, select, select_with_detail};
use super::shell::{Dropdown, Shell};
use super::style::{self, Col, Look, button, cell, table_head, table_row};
use crate::text::label;

pub const GUEST_NOT_MANAGER: &str = "A guest can’t be a project manager. Added as editor.";

/// The "add someone" row's choices for one project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddChoice {
    pub project: Uuid,
    /// `None` until someone is picked: the first person who can be added is shown.
    pub person: Option<Uuid>,
    pub role: ProjectRole,
}

impl AddChoice {
    pub fn new(project: Uuid) -> Self {
        Self { project, person: None, role: ProjectRole::Editor }
    }

    /// The person to add: the one picked if they can still be added, else the first who can.
    pub fn person_in(&self, snap: &Snapshot) -> Option<Uuid> {
        let addable = query::addable(snap, self.project);
        self.person.filter(|p| addable.iter().any(|a| a.id == *p)).or_else(|| addable.first().map(|a| a.id))
    }

    /// The change "Add to project" makes, and the toast that goes with it: a guest picked as
    /// manager is added as editor.
    pub fn op(&self, snap: &Snapshot) -> Option<(Op, Option<&'static str>)> {
        let user = self.person_in(snap)?;
        let guest = snap.people.get(&user).is_some_and(|p| p.role == WorkspaceRole::Guest);
        let (role, note) = if guest && self.role == ProjectRole::Manager {
            (ProjectRole::Editor, Some(GUEST_NOT_MANAGER))
        } else {
            (self.role, None)
        };
        Some((Op::SetProjectMember { project_id: self.project, user, role }, note))
    }
}

pub fn tab(shell: &mut Shell, snap: &Snapshot, project: Uuid, writable: bool, cx: &mut Context<Shell>) -> AnyElement {
    let Some(p) = snap.projects.get(&project) else { return div().into_any_element() };
    let manager = query::level(snap, project) >= Level::Manage;
    let can = manager && writable;

    let visibility = |id: &'static str, text: &'static str, v: Visibility, cx: &mut Context<Shell>| {
        let on = p.visibility == v;
        style::radio(id, text, on, can).when(can && !on, |d| {
            d.on_click(cx.listener(move |this, _, _, cx| {
                let patch = ProjectPatch { visibility: Some(v), ..Default::default() };
                this.change(Op::UpdateProject { id: project, patch }, cx);
            }))
        })
    };
    let vis_box = div()
        .p_4()
        .rounded(px(10.))
        .border_1()
        .border_color(style::line())
        .bg(style::panel())
        .flex()
        .flex_col()
        .gap_2()
        .child(style::heading("Visibility"))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(visibility("vis-open", "Open: every member can see and edit", Visibility::Open, cx))
                .child(visibility("vis-private", "Private: only the people below", Visibility::Private, cx)),
        )
        .child(style::note(
            "Guests never see a project unless they're added here, open or not. Owner and admins always manage every project.",
        ));

    let cols = [
        (Col::Grow(180.), "Person"),
        (Col::Fixed(110.), "Workspace role"),
        (Col::Grow(150.), "Why"),
        (Col::Fixed(130.), "Project role"),
        (Col::Fixed(70.), "Result"),
        (Col::Fixed(84.), ""),
    ];
    let mut rows: Vec<AnyElement> = vec![table_head(&cols).into_any_element()];
    for AccessRow { person, why, role, level } in query::access_rows(snap, project) {
        let user = person.id;
        let guest = person.role == WorkspaceRole::Guest;
        let role_cell: AnyElement = match role {
            Some(current) => {
                let opts = [ProjectRole::Manager, ProjectRole::Editor, ProjectRole::Viewer]
                    .into_iter()
                    .map(|r| {
                        Opt::new(format!("prole-{user}-{}", r.as_str()), r.as_str(), r == current, move |sh, cx| {
                            if r != current {
                                sh.change(Op::SetProjectMember { project_id: project, user, role: r }, cx);
                            }
                        })
                        .enabled(!(guest && r == ProjectRole::Manager))
                    })
                    .collect();
                select(
                    shell,
                    Dropdown::ProjectRole(user),
                    format!("prole-{user}"),
                    current.as_str().into(),
                    can,
                    opts,
                    cx,
                )
            }
            None => div().into_any_element(),
        };
        let remove: AnyElement = if role.is_some() && manager {
            button(ElementId::Name(format!("premove-{user}").into()), "Remove", Look::Danger, writable)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(Op::RemoveProjectMember { project_id: project, user }, cx);
                }))
                .into_any_element()
        } else {
            div().into_any_element()
        };
        rows.push(
            table_row(ElementId::Name(format!("access-{user}").into()))
                .when(level == Level::None, |d| d.opacity(0.6))
                .child(
                    cell(cols[0].0)
                        .child(style::avatar(person, 22.))
                        .child(div().min_w(px(0.)).overflow_hidden().child(label(person.name.clone()))),
                )
                .child(cell(cols[1].0).child(style::role_chip(person.role.as_str())))
                .child(cell(cols[2].0).text_color(style::mute()).child(why.text()))
                .child(cell(cols[3].0).child(role_cell))
                .child(cell(cols[4].0).child(style::role_chip(level.as_str())))
                .child(cell(cols[5].0).child(remove))
                .into_any_element(),
        );
    }

    let footer: AnyElement = if manager {
        let choice = match shell.access_add {
            Some(c) if c.project == project => c,
            _ => AddChoice::new(project),
        };
        let addable: Vec<(Uuid, String, WorkspaceRole)> =
            query::addable(snap, project).into_iter().map(|p| (p.id, p.name.clone(), p.role)).collect();
        let picked = choice.person_in(snap);
        let picked_person = picked.and_then(|id| addable.iter().find(|a| a.0 == id));
        let picked_text = picked_person.map_or_else(|| "Nobody else to add".to_string(), |(_, name, _)| name.clone());
        let picked_role = picked_person.map(|(_, _, role)| role.as_str().to_string());
        let people_opts = addable
            .iter()
            .map(|(id, name, role)| {
                let id = *id;
                Opt::new(format!("add-person-{id}"), name.clone(), picked == Some(id), move |sh, cx| {
                    let mut c = match sh.access_add {
                        Some(c) if c.project == project => c,
                        _ => AddChoice::new(project),
                    };
                    c.person = Some(id);
                    sh.access_add = Some(c);
                    cx.notify();
                })
                .detail(role.as_str())
            })
            .collect();
        let role_opts = [ProjectRole::Editor, ProjectRole::Viewer, ProjectRole::Manager]
            .into_iter()
            .map(|r| {
                Opt::new(format!("add-role-{}", r.as_str()), r.as_str(), choice.role == r, move |sh, cx| {
                    let mut c = match sh.access_add {
                        Some(c) if c.project == project => c,
                        _ => AddChoice::new(project),
                    };
                    c.role = r;
                    sh.access_add = Some(c);
                    cx.notify();
                })
            })
            .collect();
        let person_select = select_with_detail(
            shell,
            Dropdown::AddPerson,
            "add-person".into(),
            picked_text,
            picked_role,
            can && picked.is_some(),
            people_opts,
            cx,
        );
        let role_select =
            select(shell, Dropdown::AddRole, "add-role".into(), choice.role.as_str().into(), can, role_opts, cx);
        div()
            .flex()
            .flex_col()
            .gap_2()
            .mt_3()
            .child(
                div().flex().items_center().gap_2().child(person_select).child(role_select).child(
                    button("add-to-project", "Add to project", Look::Plain, can && picked.is_some()).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let Some(snap) = this.ui.read(cx).store.shown().cloned() else { return };
                            let Some((op, note)) = choice.op(&snap) else { return };
                            if let Some(note) = note {
                                this.ui.update(cx, |ui, _| ui.toast(note.to_string(), chrono::Utc::now()));
                            }
                            if this.change(op, cx) {
                                // The next person who can be added shows; the role stays.
                                this.access_add = Some(AddChoice { person: None, ..choice });
                            }
                        }),
                    ),
                ),
            )
            .child(style::note(
                "Adding a guest here is how you restrict someone to this project. A guest can be editor or viewer, never manager.",
            ))
            .into_any_element()
    } else {
        style::note("Only people who manage this project can change access.").mt_3().into_any_element()
    };

    // Archiving, last, as in the prototype: for those who manage the project.
    let archived = p.archived_at.is_some();
    let archive = can.then(|| {
        div().mt(px(18.)).flex().child(
            button(
                "project-archive",
                if archived { "Unarchive project" } else { "Archive project" },
                Look::Plain,
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let op =
                    if archived { Op::UnarchiveProject { id: project } } else { Op::ArchiveProject { id: project } };
                this.change(op, cx);
            })),
        )
    });

    div()
        .id("access")
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .p_5()
        .flex()
        .flex_col()
        .gap_2()
        .child(vis_box)
        .child(style::heading("People and what they can do").mt_3())
        .children(rows)
        .child(footer)
        .children(archive)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use ob_client::fixtures::{GUEST, MEMBER, OWNER, SECRET, VIEWER, WEB, uid, world};

    use super::*;

    #[test]
    fn the_first_person_who_can_be_added_is_offered() {
        let snap = world(OWNER);
        // On WEB the guest and the viewer have rows already; the member hasn't.
        let c = AddChoice::new(uid(WEB));
        assert_eq!(c.person_in(&snap), Some(uid(MEMBER)));
        // On SECRET nobody has a row: by name, Gus Guest comes first.
        let c = AddChoice::new(uid(SECRET));
        assert_eq!(c.person_in(&snap), Some(uid(GUEST)));
        // A pick that can't be added any more falls back to the first who can.
        let c = AddChoice { person: Some(uid(VIEWER)), ..AddChoice::new(uid(WEB)) };
        assert_eq!(c.person_in(&snap), Some(uid(MEMBER)));
    }

    #[test]
    fn a_guest_picked_as_manager_is_added_as_editor_and_told_so() {
        let snap = world(OWNER);
        let c = AddChoice { person: Some(uid(GUEST)), role: ProjectRole::Manager, project: uid(SECRET) };
        assert_eq!(
            c.op(&snap),
            Some((
                Op::SetProjectMember { project_id: uid(SECRET), user: uid(GUEST), role: ProjectRole::Editor },
                Some(GUEST_NOT_MANAGER)
            ))
        );
        let c = AddChoice { person: Some(uid(MEMBER)), role: ProjectRole::Manager, project: uid(SECRET) };
        assert_eq!(
            c.op(&snap),
            Some((
                Op::SetProjectMember { project_id: uid(SECRET), user: uid(MEMBER), role: ProjectRole::Manager },
                None
            ))
        );
    }
}
