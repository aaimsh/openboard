//! The invite dialog: the new person's role, the projects they join with a role in each, and how
//! many times the link works. "Create link" asks the server; the link comes back once and opens
//! in its own dialog. A guest invite names at least one project: that is all a guest will see.
use std::collections::{BTreeSet, HashMap};

use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Render, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder as _, px,
};
use ob_client::calls::Call;
use ob_client::query;
use ob_shared::model::{ProjectRole, Visibility, WorkspaceRole};
use ob_shared::records::InviteProjectRecord;
use uuid::Uuid;

use super::shell::{Shell, sheet_frame};
use super::style::{self, Look, button};
use crate::state::ui::Ui;
use crate::text::label;

/// How many times a link can be used: the prototype's choices.
pub const USES: [(i32, &str); 3] = [(1, "once"), (5, "5 times"), (25, "25 times")];

pub const GUEST_NEEDS_A_PROJECT: &str = "A guest invite needs at least one project. That is what the guest will see.";

/// What the dialog holds, apart from the window: plain state, so its rules are tested alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InviteForm {
    pub role: WorkspaceRole,
    /// The projects ticked.
    pub chosen: BTreeSet<Uuid>,
    /// The role picked for each project (editor until changed).
    pub roles: HashMap<Uuid, ProjectRole>,
    pub max_uses: i32,
}

impl Default for InviteForm {
    /// A guest invite, used once: the prototype's defaults.
    fn default() -> Self {
        Self { role: WorkspaceRole::Guest, chosen: BTreeSet::new(), roles: HashMap::new(), max_uses: 1 }
    }
}

impl InviteForm {
    pub fn role_in(&self, project: Uuid) -> ProjectRole {
        self.roles.get(&project).copied().unwrap_or(ProjectRole::Editor)
    }

    pub fn set_role(&mut self, role: WorkspaceRole) {
        self.role = role;
        // A guest is never a project manager.
        if role == WorkspaceRole::Guest {
            for r in self.roles.values_mut() {
                if *r == ProjectRole::Manager {
                    *r = ProjectRole::Editor;
                }
            }
        }
    }

    pub fn toggle(&mut self, project: Uuid) {
        if !self.chosen.remove(&project) {
            self.chosen.insert(project);
        }
    }

    /// Picking a role for a project picks the project too.
    pub fn pick(&mut self, project: Uuid, role: ProjectRole) {
        if self.role == WorkspaceRole::Guest && role == ProjectRole::Manager {
            return;
        }
        self.roles.insert(project, role);
        self.chosen.insert(project);
    }

    /// The invite as the server gets it, naming only `active` projects in their order, or why it
    /// can't be made.
    pub fn request(&self, active: &[Uuid]) -> Result<Call, &'static str> {
        let projects: Vec<InviteProjectRecord> = active
            .iter()
            .filter(|p| self.chosen.contains(p))
            .map(|p| InviteProjectRecord { project_id: *p, role: self.role_in(*p) })
            .collect();
        if self.role == WorkspaceRole::Guest && projects.is_empty() {
            return Err(GUEST_NEEDS_A_PROJECT);
        }
        Ok(Call::CreateInvite { role: self.role, projects, max_uses: self.max_uses })
    }
}

pub struct InviteSheet {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub form: InviteForm,
}

impl InviteSheet {
    pub fn new(shell: Entity<Shell>, ui: Entity<Ui>, cx: &mut Context<Self>) -> Self {
        cx.observe(&ui, |_, _, cx| cx.notify()).detach();
        Self { shell, ui, form: InviteForm::default() }
    }

    pub fn create(&mut self, cx: &mut Context<Self>) {
        let active: Vec<Uuid> = self
            .ui
            .read(cx)
            .store
            .shown()
            .map(|s| query::projects(s).0.iter().map(|p| p.id).collect())
            .unwrap_or_default();
        let request = self.form.request(&active);
        self.ui.update(cx, |ui, cx| {
            match request {
                Ok(call) => {
                    ui.invite_error = None;
                    ui.call(call);
                }
                Err(why) => ui.invite_error = Some(why.to_string()),
            }
            cx.notify();
        });
    }
}

impl Render for InviteSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = self.ui.read(cx);
        let creating = ui.calling(|c| matches!(c, Call::CreateInvite { .. }));
        let error = ui.invite_error.clone();
        let snap = ui.store.shown().cloned();
        let owner = snap.as_ref().and_then(query::my_role) == Some(WorkspaceRole::Owner);
        let form = self.form.clone();
        let guest = form.role == WorkspaceRole::Guest;

        let mut roles: Vec<(WorkspaceRole, &str)> =
            vec![(WorkspaceRole::Member, "Member: sees every open project and public channel")];
        if owner {
            roles.push((WorkspaceRole::Admin, "Admin: manages people and every project"));
        }
        roles.push((WorkspaceRole::Guest, "Guest: sees only the projects chosen below"));
        let role_rows = roles.into_iter().map(|(r, text)| {
            style::radio(ElementId::Name(format!("invite-role-{}", r.as_str()).into()), text, form.role == r, true)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.form.set_role(r);
                    cx.notify();
                }))
        });

        let projects: Vec<(Uuid, String, String, String, Visibility)> = snap
            .as_ref()
            .map(|s| {
                query::projects(s)
                    .0
                    .iter()
                    .map(|p| (p.id, p.key.clone(), p.color.clone(), p.name.clone(), p.visibility))
                    .collect()
            })
            .unwrap_or_default();
        let project_rows = projects.into_iter().map(|(id, key, color, name, visibility)| {
            let on = form.chosen.contains(&id);
            let chosen_role = form.role_in(id);
            let role_buttons = [ProjectRole::Editor, ProjectRole::Viewer, ProjectRole::Manager].into_iter().map(|r| {
                let enabled = !(guest && r == ProjectRole::Manager);
                button(
                    ElementId::Name(format!("invite-prole-{id}-{}", r.as_str()).into()),
                    r.as_str(),
                    if on && chosen_role == r { Look::Primary } else { Look::Plain },
                    enabled,
                )
                .h(px(24.))
                .when(enabled, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        this.form.pick(id, r);
                        cx.notify();
                    }))
                })
            });
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    style::checkbox(ElementId::Name(format!("invite-project-{id}").into()), on, true)
                        .flex_1()
                        .min_w(px(0.))
                        .child(style::project_glyph(&key, &color, 16.))
                        .child(div().min_w(px(0.)).overflow_hidden().child(label(name)))
                        .when(visibility == Visibility::Private, |d| d.child(style::note("private")))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.form.toggle(id);
                            cx.notify();
                        })),
                )
                .children(role_buttons)
        });

        let uses = USES.iter().map(|(n, text)| {
            let n = *n;
            button(
                ElementId::Name(format!("invite-uses-{n}").into()),
                *text,
                if form.max_uses == n { Look::Primary } else { Look::Plain },
                true,
            )
            .h(px(24.))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.form.max_uses = n;
                cx.notify();
            }))
        });

        let caption = |text: &'static str| {
            div()
                .mt_2()
                .text_size(px(12.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(style::mute())
                .child(text)
        };
        sheet_frame(600.)
            .id("invite-sheet")
            .test_support()
            .child(div().text_size(px(16.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Invite people"))
            .child(caption("Role"))
            .child(div().flex().flex_col().gap_1().children(role_rows))
            .child(caption("Projects and their role"))
            .child(
                div()
                    .id("invite-projects")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .max_h(px(260.))
                    .overflow_y_scroll()
                    .children(project_rows),
            )
            .when(guest, |d| d.child(style::note("A guest can be editor or viewer, never manager.")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .mt_2()
                    .text_size(px(13.))
                    .child("Can be used")
                    .children(uses)
                    .child(style::note("· expires in 7 days")),
            )
            .when_some(error, |d, e| {
                d.child(
                    div().id("invite-error").test_support().text_size(px(12.)).text_color(style::red()).child(label(e)),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("invite-cancel", "Cancel", Look::Plain, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx));
                        },
                    )))
                    .child(
                        button(
                            "invite-create",
                            if creating { "Creating…" } else { "Create link" },
                            Look::Primary,
                            !creating,
                        )
                        .when(!creating, |b| b.on_click(cx.listener(|this, _, _, cx| this.create(cx)))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use ob_client::fixtures::uid;

    use super::*;

    const ACTIVE: [Uuid; 2] = [Uuid::from_u128(100), Uuid::from_u128(200)];

    #[test]
    fn a_guest_invite_needs_a_project() {
        let mut f = InviteForm::default();
        assert_eq!(f.request(&ACTIVE), Err(GUEST_NEEDS_A_PROJECT));
        f.set_role(WorkspaceRole::Member);
        assert_eq!(
            f.request(&ACTIVE),
            Ok(Call::CreateInvite { role: WorkspaceRole::Member, projects: vec![], max_uses: 1 }),
            "a member sees open projects anyway"
        );
    }

    #[test]
    fn projects_go_with_their_role_in_sidebar_order() {
        let mut f = InviteForm::default();
        f.pick(uid(200), ProjectRole::Viewer);
        f.toggle(uid(100));
        f.max_uses = 25;
        assert_eq!(
            f.request(&ACTIVE),
            Ok(Call::CreateInvite {
                role: WorkspaceRole::Guest,
                projects: vec![
                    InviteProjectRecord { project_id: uid(100), role: ProjectRole::Editor },
                    InviteProjectRecord { project_id: uid(200), role: ProjectRole::Viewer },
                ],
                max_uses: 25,
            })
        );
        f.toggle(uid(100));
        assert!(!f.chosen.contains(&uid(100)), "ticking again leaves it out");
        // A project that is no longer active (archived, deleted) is left out.
        assert!(matches!(f.request(&[uid(100)]), Err(GUEST_NEEDS_A_PROJECT)));
    }

    #[test]
    fn a_guest_is_never_a_manager() {
        let mut f = InviteForm::default();
        f.pick(uid(100), ProjectRole::Manager);
        assert!(f.chosen.is_empty(), "a guest can't be picked as manager");
        f.set_role(WorkspaceRole::Member);
        f.pick(uid(100), ProjectRole::Manager);
        assert_eq!(f.role_in(uid(100)), ProjectRole::Manager);
        f.set_role(WorkspaceRole::Guest);
        assert_eq!(
            f.role_in(uid(100)),
            ProjectRole::Editor,
            "turning the invite into a guest one makes managers editors"
        );
    }
}
