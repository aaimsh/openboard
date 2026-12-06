//! The owner's and admins' screens (Members, Invites, Audit log), the links they make, and
//! everyone's Account screen. Invite and reset links are shown once, in a dialog: the server keeps
//! only a hash of each.
use chrono::Utc;
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, AppContext, ClipboardItem, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, component::input::InputState, div, prelude::FluentBuilder as _, px,
};
use ob_client::calls::Call;
use ob_client::ops::Op;
use ob_client::query;
use ob_shared::model::WorkspaceRole;
use ob_shared::records::Snapshot;

use super::select::{Opt, select};
use super::shell::{Dropdown, Shell, sheet_frame};
use super::style::{self, Col, Look, button, cell, table_head, table_row};
use crate::text::{field, label, label_ltr, link_text, wrapped};

/// The shortest password the server takes.
pub const MIN_PASSWORD: usize = 10;

/// A screen's frame: its title and note, actions on the right, then the body.
fn screen(
    id: &'static str,
    title: &'static str,
    note: Option<String>,
    action: Option<AnyElement>,
    body: Vec<AnyElement>,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_5()
                .pt_4()
                .pb_3()
                .child(div().text_size(px(20.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(title))
                .when_some(note, |d, n| d.child(style::note(n)))
                .child(div().flex_1())
                .when_some(action, |d, a| d.child(a)),
        )
        .child(div().px_5().pb_5().flex().flex_col().gap_2().children(body))
        .into_any_element()
}

fn invite_button(cx: &mut Context<Shell>) -> AnyElement {
    button("invite-people", "+ Invite people", Look::Primary, true)
        .on_click(cx.listener(|this, _, _, cx| this.invite_people(cx)))
        .into_any_element()
}

fn person_cell(col: Col, p: &ob_shared::records::PersonRecord) -> AnyElement {
    cell(col)
        .child(style::avatar(p, 22.))
        .child(div().min_w(px(0.)).overflow_hidden().child(label(p.name.clone())))
        .into_any_element()
}

/// A person's name as the prototype writes it in tables, with "(deactivated)" after it when they
/// are. Someone the snapshot doesn't hold is "someone".
fn name_cell(col: Col, p: Option<&ob_shared::records::PersonRecord>) -> AnyElement {
    match p {
        Some(p) => cell(col)
            .child(div().min_w(px(0.)).overflow_hidden().child(label(p.name.clone())))
            .when(p.deactivated, |c| c.child(div().flex_none().text_color(style::faint()).child("(deactivated)")))
            .into_any_element(),
        None => text_cell(col, "someone".into()),
    }
}

fn text_cell(col: Col, text: String) -> AnyElement {
    cell(col)
        .text_color(style::mute())
        .child(div().min_w(px(0.)).overflow_hidden().child(label(text)))
        .into_any_element()
}

/// An email address: always left to right.
fn email_cell(col: Col, email: String) -> AnyElement {
    cell(col)
        .text_color(style::mute())
        .child(div().min_w(px(0.)).overflow_hidden().child(label_ltr(email)))
        .into_any_element()
}

// --- Members ---

pub fn members(shell: &mut Shell, cx: &mut Context<Shell>) -> AnyElement {
    let ui = shell.ui.read(cx);
    let writable = ui.store.writable();
    let snap = ui.store.shown().expect("loaded").clone();
    let resetting = ui.calling(|c| matches!(c, Call::ResetLink { .. }));
    let owner = query::my_role(&snap) == Some(WorkspaceRole::Owner);
    let online: Vec<uuid::Uuid> = snap.people.keys().copied().filter(|u| ui.store.is_online(*u)).collect();
    let cols = [
        (Col::Grow(170.), "Person"),
        (Col::Grow(170.), "Email"),
        (Col::Fixed(124.), "Role"),
        (Col::Grow(90.), "Projects"),
        (Col::Fixed(96.), "Status"),
        (Col::Fixed(214.), ""),
    ];
    let mut rows: Vec<AnyElement> = vec![table_head(&cols).into_any_element()];
    for p in query::members(&snap) {
        let (id, role, deactivated) = (p.id, p.role, p.deactivated);
        // Nobody changes their own account here, and admins never change the owner.
        let locked = role == WorkspaceRole::Owner || id == snap.me;
        let role_cell: AnyElement = if locked {
            cell(cols[2].0).child(style::role_chip(role.as_str())).into_any_element()
        } else {
            let opts = [WorkspaceRole::Admin, WorkspaceRole::Member, WorkspaceRole::Guest]
                .into_iter()
                .map(|r| {
                    Opt::new(format!("role-{id}-{}", r.as_str()), r.as_str(), r == role, move |sh, cx| {
                        if r != role {
                            sh.change(Op::SetRole { user: id, role: r }, cx);
                        }
                    })
                    // Only the owner makes admins.
                    .enabled(r != WorkspaceRole::Admin || owner || role == WorkspaceRole::Admin)
                })
                .collect();
            let s = select(
                shell,
                Dropdown::Role(id),
                format!("role-{id}"),
                role.as_str().into(),
                writable && !deactivated,
                opts,
                cx,
            );
            cell(cols[2].0).child(s).into_any_element()
        };
        let keys: Vec<String> = query::projects_of(&snap, id).into_iter().map(|p| p.key.clone()).collect();
        let projects = if keys.is_empty() { "—".to_string() } else { keys.join(", ") };
        // As the prototype: deactivated, online (a green mark) or away.
        let status = if deactivated {
            style::tag("none", "deactivated").into_any_element()
        } else if online.contains(&id) {
            div()
                .id(ElementId::Name(format!("online-{id}").into()))
                .test_support()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(12.))
                .child(super::sidebar::presence(true))
                .child("online")
                .into_any_element()
        } else {
            style::note("away").into_any_element()
        };
        let actions: AnyElement = if locked {
            if role == WorkspaceRole::Owner {
                style::note("The owner can’t be changed by admins").into_any_element()
            } else {
                div().into_any_element()
            }
        } else {
            let toggle = if deactivated {
                button(ElementId::Name(format!("reactivate-{id}").into()), "Reactivate", Look::Plain, writable)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(Op::Reactivate { user: id }, cx);
                    }))
            } else {
                button(ElementId::Name(format!("deactivate-{id}").into()), "Deactivate", Look::Danger, writable)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change(Op::Deactivate { user: id }, cx);
                    }))
            };
            let can_reset = writable && !deactivated && !resetting;
            div()
                .flex()
                .gap_2()
                .child(
                    button(ElementId::Name(format!("reset-link-{id}").into()), "Reset link", Look::Plain, can_reset)
                        .when(can_reset, |b| {
                            b.on_click(cx.listener(move |this, _, _, cx| {
                                this.ui.update(cx, |ui, cx| {
                                    ui.call(Call::ResetLink { user: id });
                                    cx.notify();
                                });
                            }))
                        }),
                )
                .child(toggle)
                .into_any_element()
        };
        rows.push(
            table_row(ElementId::Name(format!("member-{id}").into()))
                .child(person_cell(cols[0].0, p))
                .child(email_cell(cols[1].0, p.email.clone()))
                .child(role_cell)
                .child(text_cell(cols[3].0, projects))
                .child(cell(cols[4].0).child(status))
                .child(cell(cols[5].0).child(actions))
                .into_any_element(),
        );
    }
    rows.push(
        style::note(
            "Changing someone to guest keeps only their project rows; open projects stop showing for them. \
             Deactivating revokes their sessions, closes their connections and unassigns their open tasks. \
             Their history and messages stay, shown as deactivated.",
        )
        .mt_2()
        .into_any_element(),
    );
    screen("members", "Members", Some(format!("{} active", query::active_count(&snap))), Some(invite_button(cx)), rows)
}

// --- Invites ---

pub fn invites(shell: &mut Shell, cx: &mut Context<Shell>) -> AnyElement {
    let ui = shell.ui.read(cx);
    let writable = ui.store.writable();
    let snap = ui.store.shown().expect("loaded").clone();
    let cols = [
        (Col::Fixed(80.), "Role"),
        (Col::Grow(200.), "Projects"),
        (Col::Fixed(220.), "By"),
        (Col::Fixed(80.), "Expires"),
        (Col::Fixed(60.), "Uses"),
        (Col::Fixed(86.), ""),
    ];
    let open = query::open_invites(&snap, Utc::now());
    let mut rows: Vec<AnyElement> = vec![table_head(&cols).into_any_element()];
    if open.is_empty() {
        rows.push(style::note("No open invites.").py_3().px_2().into_any_element());
    }
    for i in open {
        let id = i.id;
        // "WEB editor, DOC viewer": each project's key, then its role in faint text.
        let projects: Vec<(String, &'static str)> = i
            .projects
            .iter()
            .filter_map(|ip| snap.projects.get(&ip.project_id).map(|p| (p.key.clone(), ip.role.as_str())))
            .collect();
        let last = projects.len().saturating_sub(1);
        let projects_cell = if projects.is_empty() {
            text_cell(cols[1].0, "—".into())
        } else {
            cell(cols[1].0)
                .flex_wrap()
                .children(projects.into_iter().enumerate().map(|(n, (key, role))| {
                    div().flex().gap_1().child(label(key)).child(div().text_color(style::faint()).child(if n < last {
                        format!("{role},")
                    } else {
                        role.into()
                    }))
                }))
                .into_any_element()
        };
        rows.push(
            table_row(ElementId::Name(format!("invite-{id}").into()))
                .child(cell(cols[0].0).child(style::role_chip(i.role.as_str())))
                .child(projects_cell)
                .child(name_cell(cols[2].0, snap.people.get(&i.created_by)))
                .child(text_cell(cols[3].0, style::short_date(i.expires_at.with_timezone(&chrono::Local).date_naive())))
                .child(text_cell(cols[4].0, format!("{}/{}", i.uses, i.max_uses)))
                .child(cell(cols[5].0).child(
                    button(ElementId::Name(format!("revoke-{id}").into()), "Revoke", Look::Danger, writable).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.change(Op::RevokeInvite { id }, cx);
                        }),
                    ),
                ))
                .into_any_element(),
        );
    }
    rows.push(
        style::note(
            "Each link is shown once, when it is made: the server keeps only a hash of it. \
             If a link is lost, revoke it and make a new one.",
        )
        .mt_2()
        .into_any_element(),
    );
    screen(
        "invites",
        "Invites",
        Some("Links work without email. Share them yourself.".into()),
        Some(invite_button(cx)),
        rows,
    )
}

// --- Audit log ---

pub fn audit(shell: &mut Shell, cx: &mut Context<Shell>) -> AnyElement {
    let ui = shell.ui.read(cx);
    let snap = ui.store.shown().expect("loaded").clone();
    let (loading, more) = (ui.audit.loading, ui.audit.more);
    let now = Utc::now();
    let cols = [(Col::Fixed(90.), "When"), (Col::Fixed(220.), "Who"), (Col::Grow(360.), "What")];
    let mut rows: Vec<AnyElement> = vec![table_head(&cols).into_any_element()];
    for r in &ui.audit.rows {
        let who: AnyElement = match r.actor_id {
            Some(a) => name_cell(cols[1].0, snap.people.get(&a)),
            None => text_cell(cols[1].0, "—".into()),
        };
        rows.push(
            table_row(ElementId::Name(format!("audit-{}", r.id).into()))
                .child(cell(cols[0].0).text_color(style::mute()).child(style::ago(r.at, now)))
                .child(who)
                .child(cell(cols[2].0).child(div().flex_1().min_w(px(0.)).child(wrapped(r.text(&snap)))))
                .into_any_element(),
        );
    }
    if ui.audit.rows.is_empty() {
        rows.push(style::note(if loading { "Loading…" } else { "Nothing yet." }).py_3().px_2().into_any_element());
    }
    if more {
        rows.push(
            button("audit-more", if loading { "Loading…" } else { "Show older" }, Look::Plain, !loading)
                .mt_2()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.ui.update(cx, |ui, cx| {
                        ui.load_audit(true);
                        cx.notify();
                    })
                }))
                .into_any_element(),
        );
    }
    screen("audit", "Audit log", Some("Owner and admins only. Rows can't be changed or deleted.".into()), None, rows)
}

// --- Account ---

/// The Account screen's fields.
pub struct AccountInputs {
    pub name: Entity<InputState>,
    pub current: Entity<InputState>,
    pub new: Entity<InputState>,
    /// Password changes seen so far: the fields clear after one.
    seen: u64,
    /// Why the password can't be sent yet (too short, no current password).
    error: Option<String>,
}

pub fn account(shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>) -> AnyElement {
    let changes = shell.ui.read(cx).password_changes;
    if shell.account.is_none() {
        let name = shell.ui.read(cx).store.shown().and_then(query::me).map(|p| p.name.clone()).unwrap_or_default();
        shell.account = Some(AccountInputs {
            name: cx.new(|cx| InputState::new(window, cx).placeholder("Your name").default_value(name)),
            current: cx.new(|cx| InputState::new(window, cx).placeholder("Current password").masked(true)),
            new: cx.new(|cx| InputState::new(window, cx).placeholder("New password (10+ characters)").masked(true)),
            seen: changes,
            error: None,
        });
    }
    let inputs = shell.account.as_mut().expect("made above");
    if inputs.seen != changes {
        inputs.seen = changes;
        inputs.error = None;
        inputs.current.update(cx, |s, cx| s.set_value("", window, cx));
        inputs.new.update(cx, |s, cx| s.set_value("", window, cx));
    }
    let (name_in, current_in, new_in) = (inputs.name.clone(), inputs.current.clone(), inputs.new.clone());
    let local_error = inputs.error.clone();

    let ui = shell.ui.read(cx);
    let writable = ui.store.writable();
    let snap: Snapshot = ui.store.shown().expect("loaded").clone();
    let changing = ui.calling(|c| matches!(c, Call::ChangePassword { .. }));
    let error = local_error.or_else(|| ui.password_error.clone());
    let sessions = ui.sessions.clone();
    let tokens = ui.api_tokens.clone();
    let revoking: Vec<uuid::Uuid> = tokens
        .iter()
        .flatten()
        .map(|t| t.id)
        .filter(|id| ui.calling(|c| matches!(c, Call::RevokeApiToken { id: r } if r == id)))
        .collect();
    let Some(me) = query::me(&snap).cloned() else { return div().into_any_element() };
    let now = Utc::now();

    let profile = div().flex().items_center().gap_3().child(style::avatar(&me, 44.)).child(
        div()
            .flex()
            .flex_col()
            .child(div().font_weight(gpui_kit::FontWeight::SEMIBOLD).child(label(me.name.clone())))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .text_size(px(12.))
                    .text_color(style::mute())
                    .child(label_ltr(me.email.clone()))
                    .child(format!("· {}", me.role.as_str())),
            ),
    );
    let name_row = div().flex().items_center().gap_2().child(div().flex_1().child(field(&name_in))).child(
        button("account-save-name", "Save", Look::Plain, writable).on_click(cx.listener(move |this, _, _, cx| {
            let name = name_in.read(cx).value().trim().to_string();
            let same = this.ui.read(cx).store.shown().and_then(query::me).is_some_and(|p| p.name == name);
            if !same {
                this.change(Op::Rename { name }, cx);
            }
        })),
    );
    let password = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(field(&current_in))
        .child(field(&new_in))
        .child(
            div().flex().items_center().gap_2().child(
                button(
                    "account-password",
                    if changing { "Changing…" } else { "Change password" },
                    Look::Plain,
                    !changing,
                )
                .when(!changing, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        let current = current_in.read(cx).value().to_string();
                        let new = new_in.read(cx).value().to_string();
                        let problem = if current.is_empty() {
                            Some("Type your current password.")
                        } else if new.chars().count() < MIN_PASSWORD {
                            Some("Use at least 10 characters.")
                        } else {
                            None
                        };
                        if let Some(a) = this.account.as_mut() {
                            a.error = problem.map(str::to_string);
                        }
                        if problem.is_none() {
                            this.ui.update(cx, |ui, cx| {
                                ui.password_error = None;
                                ui.call(Call::ChangePassword { current, new });
                                cx.notify();
                            });
                        }
                        cx.notify();
                    }))
                }),
            ),
        )
        .child(style::note(
            "Changing your password signs out your other sessions. API tokens keep working until they \
             expire or you revoke them below.",
        ))
        .when_some(error, |d, e| {
            d.child(
                div().id("account-error").test_support().text_size(px(12.)).text_color(style::red()).child(label(e)),
            )
        });

    let cols = [(Col::Grow(240.), "Session"), (Col::Fixed(110.), "Last used"), (Col::Fixed(90.), "")];
    let mut session_rows: Vec<AnyElement> = vec![table_head(&cols).into_any_element()];
    match sessions {
        None => session_rows.push(style::note("Loading…").py_2().px_2().into_any_element()),
        Some(list) => {
            for s in list {
                let id = s.id;
                let used =
                    if s.current { "now".to_string() } else { style::ago(s.last_used_at.unwrap_or(s.created_at), now) };
                let action: AnyElement = if s.current {
                    style::note("This app").into_any_element()
                } else {
                    button(ElementId::Name(format!("session-end-{id}").into()), "Sign out", Look::Danger, true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ui.update(cx, |ui, cx| {
                                ui.call(Call::EndSession { id });
                                cx.notify();
                            })
                        }))
                        .into_any_element()
                };
                session_rows.push(
                    table_row(ElementId::Name(format!("session-{id}").into()))
                        .child(
                            cell(cols[0].0).child(div().min_w(px(0.)).overflow_hidden().child(label(s.label.clone()))),
                        )
                        .child(cell(cols[1].0).text_color(style::mute()).child(used))
                        .child(cell(cols[2].0).child(action))
                        .into_any_element(),
                );
            }
        }
    }

    let token_rows = super::tokens::section(tokens, writable, &|id| revoking.contains(&id), now, cx);
    let section = |title: &'static str| style::heading(title).mt_4();
    let body = div()
        .max_w(px(620.))
        .flex()
        .flex_col()
        .gap_2()
        .child(profile)
        .child(section("Name"))
        .child(name_row)
        .child(section("Password"))
        .child(password)
        .child(section("Sessions"))
        .children(session_rows)
        .children(token_rows)
        .into_any_element();
    screen("account", "Account", None, None, vec![body])
}

// --- Links, shown once ---

/// A new invite or reset link, with a Copy button. The server keeps only its hash, so this is
/// the one time it is shown.
pub fn link_ready(
    title: String,
    intro: Option<&'static str>,
    link: String,
    note: String,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let copied = link.clone();
    sheet_frame(560.)
        .id("link-ready")
        .test_support()
        .child(div().text_size(px(16.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(label(title)))
        .when_some(intro, |d, t| d.child(div().text_size(px(13.)).child(t)))
        .child(
            div()
                .id("link-box")
                .test_support()
                .p_3()
                .rounded(px(8.))
                .bg(style::panel())
                .border_1()
                .border_color(style::line())
                .text_size(px(13.))
                .child(link_text(link)),
        )
        .child(div().id("link-note").test_support().text_size(px(12.)).text_color(style::mute()).child(wrapped(note)))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    button("link-done", "Done", Look::Plain, true)
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                )
                .child(button("link-copy", "Copy", Look::Primary, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        this.ui.update(cx, |ui, cx| {
                            ui.toast("Copied.".into(), Utc::now());
                            cx.notify();
                        });
                    },
                ))),
        )
        .into_any_element()
}

pub fn invite_ready(link: String, cx: &mut Context<Shell>) -> AnyElement {
    link_ready(
        "Invite link ready".into(),
        Some("Send this link yourself; OpenBoard Online sends no email."),
        link,
        "Accepting creates the account, the workspace membership and the project rows in one step. \
         This is the only time the link is shown."
            .into(),
        cx,
    )
}

pub fn reset_ready(name: String, link: String, cx: &mut Context<Shell>) -> AnyElement {
    link_ready(
        format!("Reset link for {name}"),
        None,
        link,
        format!("Works once, for 24 hours. Give it to {name} yourself. This is the only time the link is shown."),
        cx,
    )
}

/// The reset dialog's person, by name.
pub fn name_of(snap: &Snapshot, user: uuid::Uuid) -> String {
    snap.people.get(&user).map_or_else(|| "someone".to_string(), |p| p.name.clone())
}
