//! The chat dialogs, as the prototype has them: a new channel (name, topic, public or private, a
//! private one's members), a new direct message (choosing whom), a private channel's members
//! (adding people, taking them out, leaving), and a channel's name and topic.
use std::collections::BTreeSet;

use chrono::Utc;
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, AppContext, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::chat;
use ob_client::ops::{NewChannel, Op};
use ob_client::query;
use ob_shared::model::{ChannelKind, WorkspaceRole};
use ob_shared::records::{PersonRecord, Snapshot};
use uuid::Uuid;

use super::shell::{Shell, sheet_frame};
use super::style::{self, Look, button};
use crate::state::nav::View;
use crate::state::ui::Ui;
use crate::text::{field, label};

fn field_label(text: &'static str) -> gpui_kit::Div {
    div().text_size(px(12.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(style::mute()).child(text)
}

/// A person on a row: avatar, name, and their role in the app's words.
fn person_row(p: &PersonRecord) -> gpui_kit::Div {
    div()
        .flex()
        .flex_1()
        .min_w(px(0.))
        .items_center()
        .gap_2()
        .child(style::avatar(p, 22.))
        .child(div().min_w(px(0.)).overflow_hidden().child(label(p.name.clone())))
        .child(style::role_chip(p.role.as_str()))
}

fn footer() -> gpui_kit::Div {
    div().flex().justify_end().gap_2()
}

// --- New channel ---

pub struct NewChannelSheet {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub name: Entity<InputState>,
    pub topic: Entity<InputState>,
    pub private: bool,
    /// The people ticked, for a private channel.
    pub members: BTreeSet<Uuid>,
    error: Option<String>,
}

impl NewChannelSheet {
    pub fn new(shell: Entity<Shell>, ui: Entity<Ui>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("design-review"));
        let topic = cx.new(|cx| InputState::new(window, cx).placeholder("What it is for (optional)"));
        for input in [&name, &topic] {
            cx.subscribe_in(input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.create(window, cx);
                }
            })
            .detach();
        }
        Self { shell, ui, name, topic, private: false, members: BTreeSet::new(), error: None }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A field with a problem says why and takes the keys back.
        let name = match ob_shared::chat::channel_name(&self.name.read(cx).value()) {
            Ok(n) => n,
            Err(e) => {
                self.error = Some(e.message);
                self.name.update(cx, |s, cx| s.focus(window, cx));
                cx.notify();
                return;
            }
        };
        let topic = match ob_shared::chat::topic(&self.topic.read(cx).value()) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(e.message);
                self.topic.update(cx, |s, cx| s.focus(window, cx));
                cx.notify();
                return;
            }
        };
        let id = Uuid::new_v4();
        let (kind, members) = if self.private {
            (ChannelKind::Private, self.members.iter().copied().collect())
        } else {
            (ChannelKind::Public, Vec::new())
        };
        let op = Op::CreateChannel(NewChannel { id, kind, name, topic, members });
        self.shell.update(cx, |sh, cx| {
            if sh.change(op, cx) {
                sh.go(View::Channel(id), cx);
                sh.close_overlay(window, cx);
            }
        });
    }
}

impl Render for NewChannelSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snap = self.ui.read(cx).store.shown().cloned();
        let people: Vec<PersonRecord> =
            snap.as_ref().map_or(vec![], |s| chat::dm_candidates(s).into_iter().cloned().collect());
        let private = self.private;
        let rows = people.into_iter().map(|p| {
            let id = p.id;
            let on = self.members.contains(&id);
            style::checkbox(ElementId::Name(format!("nc-member-{id}").into()), on, private).child(person_row(&p)).when(
                private,
                |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        if !this.members.remove(&id) {
                            this.members.insert(id);
                        }
                        cx.notify();
                    }))
                },
            )
        });
        sheet_frame(560.)
            .id("new-channel-sheet")
            .test_support()
            .child(style::heading("New channel"))
            .child(field_label("Name"))
            .child(field(&self.name))
            .child(field_label("Topic"))
            .child(field(&self.topic))
            .child(field_label("Who can see it"))
            .child(style::radio("nc-public", "Public: every member (not guests)", !private, true).on_click(
                cx.listener(|this, _, _, cx| {
                    this.private = false;
                    cx.notify();
                }),
            ))
            .child(style::radio("nc-private", "Private: only people you add", private, true).on_click(cx.listener(
                |this, _, _, cx| {
                    this.private = true;
                    cx.notify();
                },
            )))
            .child(field_label("Members (private only)"))
            .child(
                div()
                    .id("nc-members")
                    .test_support()
                    .max_h(px(220.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .child(style::note("Each project already has its own channel that follows project access."))
            .when_some(self.error.clone(), |d, e| d.child(style::note(e).text_color(style::red())))
            .child(
                footer()
                    .child(button("nc-cancel", "Cancel", Look::Plain, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx));
                        },
                    )))
                    .child(
                        button("nc-create", "Create", Look::Primary, true)
                            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx))),
                    ),
            )
    }
}

// --- New direct message ---

/// Choosing whom to message: everyone the person can see who is active, but themselves.
pub fn new_dm(snap: &Snapshot, cx: &mut Context<Shell>) -> AnyElement {
    let guest = query::my_role(snap) == Some(WorkspaceRole::Guest);
    let rows = chat::dm_candidates(snap).into_iter().map(|p| {
        let id = p.id;
        style::row(ElementId::Name(format!("dm-with-{id}").into()), false).child(person_row(p)).on_click(cx.listener(
            move |this, _, _, cx| {
                this.ui.update(cx, |ui, cx| {
                    ui.open_dm(id, Utc::now());
                    cx.notify();
                });
            },
        ))
    });
    sheet_frame(520.)
        .id("new-dm-sheet")
        .test_support()
        .child(style::heading("New message"))
        .child(style::note(if guest {
            "As a guest you can message the owner, admins and people who share a project or channel with you."
        } else {
            "Choose a person."
        }))
        .child(
            div().id("dm-people").test_support().max_h(px(420.)).overflow_y_scroll().flex().flex_col().children(rows),
        )
        .child(
            footer().child(
                button("dm-cancel", "Cancel", Look::Plain, true)
                    .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
            ),
        )
        .into_any_element()
}

// --- A private channel's members ---

pub fn channel_members(snap: &Snapshot, channel: Uuid, writable: bool, cx: &mut Context<Shell>) -> AnyElement {
    let Some(c) = snap.channels.get(&channel) else { return div().into_any_element() };
    let mut inside: Vec<&PersonRecord> =
        chat::members(snap, channel).iter().filter_map(|u| snap.people.get(u)).collect();
    inside.sort_by(|a, b| ob_shared::fold::fold(&a.name).cmp(&ob_shared::fold::fold(&b.name)).then(a.id.cmp(&b.id)));
    let rows = inside.into_iter().map(|p| {
        let id = p.id;
        let me = id == snap.me;
        let removable = writable && chat::can_remove_member(snap, channel, id);
        style::row(ElementId::Name(format!("cm-member-{id}").into()), false)
            .cursor_default()
            .child(person_row(p))
            .when(p.deactivated, |d| d.child(style::note("deactivated")))
            .when(removable, |d| {
                d.child(
                    button(
                        ElementId::Name(format!("cm-remove-{id}").into()),
                        if me { "Leave" } else { "Remove" },
                        Look::Danger,
                        true,
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.change(Op::RemoveChannelMember { channel_id: channel, user: id }, cx) && me {
                            // Leaving: the channel goes from the sidebar, and the window leaves it.
                            this.close_overlay(window, cx);
                            this.go(View::Home, cx);
                        }
                    })),
                )
            })
    });
    let adding = writable && chat::can_add_members(snap, channel);
    let addable: Vec<&PersonRecord> = if adding { chat::addable(snap, channel) } else { vec![] };
    let add_rows = addable.into_iter().map(|p| {
        let id = p.id;
        style::row(ElementId::Name(format!("cm-add-{id}").into()), false)
            .child(person_row(p))
            .child(style::note("Add"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change(Op::AddChannelMember { channel_id: channel, user: id }, cx);
            }))
    });
    let title = format!("Members of #{}", c.name);
    sheet_frame(520.)
        .id("channel-members-sheet")
        .test_support()
        .child(div().text_size(px(16.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(label(title)))
        .child(div().id("cm-list").test_support().max_h(px(300.)).overflow_y_scroll().flex().flex_col().children(rows))
        .when(adding, |d| {
            d.child(field_label("Add people")).child(
                div()
                    .id("cm-addable")
                    .test_support()
                    .max_h(px(220.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .children(add_rows),
            )
        })
        .child(style::note(
            "In private channels and DMs, membership is the only way in. Reading a channel never grants access.",
        ))
        .child(
            footer().child(
                button("cm-done", "Done", Look::Plain, true)
                    .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
            ),
        )
        .into_any_element()
}

// --- A channel's name and topic ---

pub struct EditChannelSheet {
    shell: Entity<Shell>,
    pub channel: Uuid,
    pub name: Entity<InputState>,
    pub topic: Entity<InputState>,
    error: Option<String>,
}

impl EditChannelSheet {
    pub fn new(
        shell: Entity<Shell>,
        ui: Entity<Ui>,
        channel: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (name_text, topic_text) = ui
            .read(cx)
            .store
            .shown()
            .and_then(|s| s.channels.get(&channel))
            .map(|c| (c.name.clone(), c.topic.clone()))
            .unwrap_or_default();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name_text));
        let topic = cx.new(|cx| InputState::new(window, cx).placeholder("What it is for").default_value(topic_text));
        for input in [&name, &topic] {
            cx.subscribe_in(input, window, |this, _, ev: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.save(window, cx);
                }
            })
            .detach();
        }
        Self { shell, channel, name, topic, error: None }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A field with a problem says why and takes the keys back.
        let name = match ob_shared::chat::channel_name(&self.name.read(cx).value()) {
            Ok(n) => n,
            Err(e) => {
                self.error = Some(e.message);
                self.name.update(cx, |s, cx| s.focus(window, cx));
                cx.notify();
                return;
            }
        };
        let topic = match ob_shared::chat::topic(&self.topic.read(cx).value()) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(e.message);
                self.topic.update(cx, |s, cx| s.focus(window, cx));
                cx.notify();
                return;
            }
        };
        let id = self.channel;
        self.shell.update(cx, |sh, cx| {
            if sh.change(Op::UpdateChannel { id, name, topic }, cx) {
                sh.close_overlay(window, cx);
            }
        });
    }
}

impl Render for EditChannelSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        sheet_frame(520.)
            .id("edit-channel-sheet")
            .test_support()
            .child(style::heading("Edit channel"))
            .child(field_label("Name"))
            .child(field(&self.name))
            .child(field_label("Topic"))
            .child(field(&self.topic))
            .when_some(self.error.clone(), |d, e| d.child(style::note(e).text_color(style::red())))
            .child(
                footer()
                    .child(button("ec-cancel", "Cancel", Look::Plain, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx));
                        },
                    )))
                    .child(
                        button("ec-save", "Save", Look::Primary, true)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}
