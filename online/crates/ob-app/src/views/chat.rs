//! A channel or direct message, as the prototype shows it: the header (name, topic, what kind of
//! channel it is, a private channel's members), the messages with a "New" line above the first
//! one by someone else since the person last read the channel, edit and delete of one's own, who
//! is typing, and the composer. Return sends, Shift+Return starts a new line, and `@` suggests the
//! people who can read the channel, and the work items and pages the person can see.
use chrono::Utc;
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, App, AppContext, Context, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window,
    component::input::{Escape, IndentInline, InputEvent, MoveDown, MoveUp, TextareaState},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::chat::{self, ShownMessage, Suggestion};
use ob_client::ops::Op;
use ob_client::query;
use ob_shared::chat::{Mention, Named, mention_query, readable, storable};
use ob_shared::model::{ChannelKind, TaskStatus};
use ob_shared::records::{ChannelRecord, PersonRecord, Snapshot};
use uuid::Uuid;

use super::shell::Shell;
use super::style::{self, Look, button};
use crate::state::overlay::Overlay;
use crate::state::ui::Ui;
use crate::text::bidi::strip_controls;
use crate::text::markdown::{MentionLook, Resolve, Shown};
use crate::text::markdown_view::{link_at, markdown_view_in};
use crate::text::{label, markdown_editor};

// --- Mentions as this person sees them ---

/// Mentions as the signed-in person sees them: people by their names now, work items and pages they
/// can see as their id and title (a page by its title now), and anything else as hidden, so a
/// mention leaks no title.
pub struct Reader<'a>(pub &'a Snapshot);

fn hidden(text: &str) -> Shown {
    Shown { pieces: vec![(text.to_string(), MentionLook::Hidden)], target: None }
}

impl Resolve for Reader<'_> {
    fn mention(&self, mention: &Mention) -> Shown {
        let snap = self.0;
        match mention {
            Mention::Person { id, name } => {
                let name = snap.people.get(id).map_or(name.as_str(), |p| p.name.as_str());
                let look = if *id == snap.me { MentionLook::Me } else { MentionLook::Person };
                Shown { pieces: vec![(format!("@{}", strip_controls(name)), look)], target: None }
            }
            Mention::Task { key, number } => match chat::task_by_ref(snap, key, *number) {
                Some(t) => {
                    let mut pieces = vec![
                        (format!("{key}-{number} "), MentionLook::ObjectDetail),
                        (strip_controls(&t.title), MentionLook::Object),
                    ];
                    if query::status(snap, t) == TaskStatus::Done {
                        pieces.push((" done".into(), MentionLook::ObjectDetail));
                    }
                    Shown { pieces, target: Some(format!("task:{}", t.id)) }
                }
                None => hidden("@Hidden work item"),
            },
            Mention::Doc { id, .. } => match snap.docs.get(id) {
                Some(d) if ob_client::docs::level(snap, d) > ob_shared::access::Level::None => Shown {
                    pieces: vec![(strip_controls(&d.title), MentionLook::Object)],
                    target: Some(format!("doc:{id}")),
                },
                _ => hidden("@Hidden page"),
            },
        }
    }

    fn task_link(&self, key: &str, number: i64) -> Option<String> {
        chat::task_by_ref(self.0, key, number).map(|t| format!("task:{}", t.id))
    }
}

/// Opens what a link or mention leads to: a work item's sheet, a page, or a web or mail address
/// outside.
pub fn open_target(shell: &Entity<Shell>, target: &str, cx: &mut App) {
    if let Some(id) = target.strip_prefix("task:").and_then(|id| Uuid::parse_str(id).ok()) {
        shell.update(cx, |sh, cx| sh.open(Overlay::Task(id), cx));
    } else if let Some(id) = target.strip_prefix("doc:").and_then(|id| Uuid::parse_str(id).ok()) {
        shell.update(cx, |sh, cx| sh.go(crate::state::nav::View::Doc(id), cx));
    } else if crate::text::markdown::opens_outside(target) {
        cx.open_url(target);
    }
}

// --- The @ picker ---

/// What `@` offers in a text area: where the `@` is, the suggestions, and the one chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    pub at: usize,
    pub items: Vec<Suggestion>,
    pub selected: usize,
}

impl Picker {
    /// The suggestions for the text before `caret`, if it is typing a mention and anything
    /// matches.
    pub fn for_text(
        snap: &Snapshot,
        pool: &[&PersonRecord],
        near: Option<Uuid>,
        text: &str,
        caret: usize,
    ) -> Option<Picker> {
        let (at, query) = mention_query(text, caret)?;
        let items = chat::suggestions(snap, pool, near, query);
        (!items.is_empty()).then_some(Picker { at, items, selected: 0 })
    }

    pub fn up(&mut self) {
        self.selected = (self.selected + self.items.len() - 1) % self.items.len();
    }

    pub fn down(&mut self) {
        self.selected = (self.selected + 1) % self.items.len();
    }
}

/// The picker's list, drawn above its text area. `pick` is called with the index clicked.
pub fn picker_view<V: 'static>(
    snap: &Snapshot,
    picker: &Picker,
    cx: &mut Context<V>,
    pick: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + Clone + 'static,
) -> AnyElement {
    let mut rows: Vec<AnyElement> = Vec::new();
    let mut group = "";
    for (n, item) in picker.items.iter().enumerate() {
        let (g, row): (&str, AnyElement) = match *item {
            Suggestion::Person(id) => {
                let Some(p) = snap.people.get(&id) else { continue };
                let r = style::row(ElementId::Name(format!("mention-option-{n}").into()), n == picker.selected)
                    .child(style::avatar(p, 20.))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(p.name.clone())));
                let pick = pick.clone();
                (
                    "People",
                    r.on_click(cx.listener(move |this, _, window, cx| pick(this, n, window, cx))).into_any_element(),
                )
            }
            Suggestion::Task(id) => {
                let Some(t) = snap.tasks.get(&id) else { continue };
                let r = style::row(ElementId::Name(format!("mention-option-{n}").into()), n == picker.selected)
                    .child(style::kind_mark(t.kind))
                    .child(div().text_size(px(12.)).text_color(style::faint()).child(query::task_ref(snap, t)))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(t.title.clone())));
                let pick = pick.clone();
                (
                    "Work items",
                    r.on_click(cx.listener(move |this, _, window, cx| pick(this, n, window, cx))).into_any_element(),
                )
            }
            Suggestion::Doc(id) => {
                let Some(d) = snap.docs.get(&id) else { continue };
                let r = style::row(ElementId::Name(format!("mention-option-{n}").into()), n == picker.selected)
                    .child(super::docs::page_mark(style::mute()))
                    .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(label(d.title.clone())));
                let pick = pick.clone();
                (
                    "Pages",
                    r.on_click(cx.listener(move |this, _, window, cx| pick(this, n, window, cx))).into_any_element(),
                )
            }
        };
        if g != group {
            group = g;
            rows.push(style::note(g).px_2().pt_1().into_any_element());
        }
        rows.push(row);
    }
    div()
        .id("mention-picker")
        .test_support()
        .w(px(380.))
        .max_h(px(320.))
        .overflow_y_scroll()
        .p_1()
        .rounded(px(8.))
        .bg(style::bg())
        .border_1()
        .border_color(style::line())
        .shadow_lg()
        .text_size(px(13.))
        .children(rows)
        .into_any_element()
}

// --- The channel pane ---

/// A message being edited.
pub struct Editing {
    pub message: Uuid,
    pub input: Entity<TextareaState>,
    /// The names in it and what they stand for (the box shows mentions by name).
    named: Vec<Named>,
}

pub struct ChannelPane {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub channel: Uuid,
    pub composer: Entity<TextareaState>,
    /// The names picked in the composer and what each stands for.
    named: Vec<Named>,
    pub picker: Option<Picker>,
    pub editing: Option<Editing>,
    scroll: ScrollHandle,
    /// The newest message when last drawn: a newer one scrolls the list down.
    newest: Option<Uuid>,
    /// What the composer was last set to: its placeholder, and whether it takes text.
    composer_state: (String, bool),
}

/// The composer's placeholder, as the prototype words it.
fn placeholder(snap: &Snapshot, channel: &ChannelRecord, can_post: bool) -> String {
    if !can_post {
        return "Read-only".into();
    }
    let to = match channel.kind {
        ChannelKind::Dm => chat::title(snap, channel),
        _ => format!("#{}", channel.name),
    };
    format!("Message {} · @ mentions people, work items and pages · Enter to send", strip_controls(&to))
}

impl ChannelPane {
    pub fn new(
        shell: Entity<Shell>,
        ui: Entity<Ui>,
        channel: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let composer = cx.new(|cx| TextareaState::new(window, cx).submit_on_enter(true).auto_grow(2, 8));
        cx.subscribe_in(&composer, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.composer_changed(cx),
            // Shift+Return has put a new line in already.
            InputEvent::PressEnter { shift: false, .. } => match this.picker.as_ref().map(|p| p.selected) {
                Some(n) => this.pick(n, window, cx),
                None => this.send(window, cx),
            },
            _ => {}
        })
        .detach();
        cx.observe(&ui, |_, _, cx| cx.notify()).detach();
        Self {
            shell,
            ui,
            channel,
            composer,
            named: Vec::new(),
            picker: None,
            editing: None,
            scroll: ScrollHandle::new(),
            newest: None,
            composer_state: (String::new(), true),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.composer.update(cx, |s, cx| s.focus(window, cx));
    }

    fn composer_changed(&mut self, cx: &mut Context<Self>) {
        let (text, caret) = {
            let c = self.composer.read(cx);
            (c.value().to_string(), c.cursor())
        };
        let channel = self.channel;
        if !text.trim().is_empty() {
            self.ui.update(cx, |ui, _| ui.typing(channel, Utc::now()));
        }
        let ui = self.ui.read(cx);
        self.picker = ui.store.shown().and_then(|snap| {
            let c = snap.channels.get(&channel)?;
            Picker::for_text(snap, &chat::mention_people(snap, c), c.project_id, &text, caret)
        });
        cx.notify();
    }

    /// Writes the chosen suggestion over the `@` and what was typed after it.
    pub fn pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.take() else { return };
        let Some(item) = picker.items.get(index).copied() else { return };
        let Some((insert, named)) = self.ui.read(cx).store.shown().and_then(|s| chat::insertion(s, item)) else {
            return;
        };
        let caret = self.composer.read(cx).cursor();
        self.composer.update(cx, |c, cx| {
            c.set_selected_range(picker.at..caret, cx);
            c.replace(format!("{insert} "), window, cx);
            c.focus(window, cx);
        });
        if let Some(n) = named {
            // Last, so it wins over another of the same name.
            self.named.retain(|x| *x != n);
            self.named.push(n);
        }
        self.picker = None;
        cx.notify();
    }

    /// Sends what the composer holds, mentions picked by name stored with their ids.
    pub fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let body = storable(&text, &self.named);
        let channel = self.channel;
        let sent = self.ui.update(cx, |ui, cx| {
            let sent = ui.post(channel, body, Utc::now());
            cx.notify();
            sent
        });
        if sent {
            self.composer.update(cx, |c, cx| c.set_value("", window, cx));
            self.named.clear();
            self.picker = None;
            self.scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    fn start_edit(&mut self, message: &ShownMessage, window: &mut Window, cx: &mut Context<Self>) {
        let (text, named) = readable(&message.record.body);
        let input =
            cx.new(|cx| TextareaState::new(window, cx).submit_on_enter(true).auto_grow(1, 10).default_value(text));
        cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = ev {
                this.save_edit(window, cx);
            }
        })
        .detach();
        input.update(cx, |s, cx| s.focus(window, cx));
        self.editing = Some(Editing { message: message.record.id, input, named });
        cx.notify();
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editing) = self.editing.take() else { return };
        let text = editing.input.read(cx).value().to_string();
        // As the server stores it; one it would refuse stays open, with why.
        let body = match ob_shared::chat::message_body(&storable(&text, &editing.named)) {
            Ok(body) => body,
            Err(e) => {
                self.editing = Some(editing);
                // Deleting is its own button.
                let why = if text.trim().is_empty() {
                    "A message can't be empty. To remove it, delete it.".to_string()
                } else {
                    e.message
                };
                self.toast(&why, cx);
                return;
            }
        };
        let channel = self.channel;
        let unchanged = self
            .ui
            .read(cx)
            .store
            .messages(channel)
            .and_then(|ms| ms.into_iter().find(|m| m.record.id == editing.message))
            .is_some_and(|m| m.record.body == body);
        if !unchanged {
            self.ui.update(cx, |ui, cx| {
                ui.change(Op::EditMessage { id: editing.message, channel_id: channel, body }, Utc::now());
                cx.notify();
            });
        }
        self.focus(window, cx);
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.focus(window, cx);
        cx.notify();
    }

    fn delete(&mut self, message: Uuid, cx: &mut Context<Self>) {
        let channel = self.channel;
        self.ui.update(cx, |ui, cx| {
            ui.change(Op::DeleteMessage { id: message, channel_id: channel }, Utc::now());
            cx.notify();
        });
    }

    fn toast(&mut self, text: &str, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            ui.toast(text.to_string(), Utc::now());
            cx.notify();
        });
    }

    fn header(&self, snap: &Snapshot, channel: &ChannelRecord, cx: &mut Context<Self>) -> AnyElement {
        let id = channel.id;
        let icon: AnyElement = match channel.kind {
            ChannelKind::Dm => match chat::dm_other(snap, id) {
                Some(p) => style::avatar(p, 26.).into_any_element(),
                None => div().into_any_element(),
            },
            kind => channel_mark(kind, style::mute()).into_any_element(),
        };
        let members = (channel.kind == ChannelKind::Private).then(|| chat::members(snap, id).len());
        let editable = chat::can_edit_channel(snap, id);
        div()
            .id("channel-head")
            .test_support()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .px_5()
            .py_3()
            .min_h(px(56.))
            .border_b_1()
            .border_color(style::line())
            .child(icon)
            .child(
                div()
                    .id("channel-title")
                    .test_support()
                    .min_w(px(0.))
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label(chat::title(snap, channel))),
            )
            .when(!channel.topic.is_empty(), |d| {
                d.child(
                    div()
                        .id("channel-topic")
                        .test_support()
                        .min_w(px(0.))
                        .flex_shrink(1.)
                        .overflow_hidden()
                        .text_color(style::mute())
                        .child(label(channel.topic.clone())),
                )
            })
            .child(div().flex_1())
            .child(style::chip().child(label(chat::kind_text(snap, channel))))
            .when_some(members, |d, n| {
                d.child(button("channel-members", format!("Members {n}"), Look::Plain, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.shell.update(cx, |sh, cx| sh.open(Overlay::ChannelMembers(id), cx));
                    },
                )))
            })
            .when(editable, |d| {
                d.child(button("channel-edit", "Edit", Look::Plain, true).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.shell.update(cx, |sh, cx| sh.open(Overlay::EditChannel(id), cx));
                    },
                )))
            })
            .into_any_element()
    }

    fn message_row(
        &self,
        snap: &Snapshot,
        m: &ShownMessage,
        actions: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let r = &m.record;
        let id = r.id;
        let author = snap.people.get(&r.author_id);
        let mine = r.author_id == snap.me;
        let deleted = r.deleted_at.is_some();
        let mentions_me = !deleted && r.mentions.contains(&snap.me);
        let editing = self.editing.as_ref().filter(|e| e.message == id);
        let name = author.map_or_else(|| "Someone".to_string(), |p| p.name.clone());
        let avatar: AnyElement = match author {
            Some(p) => style::avatar(p, 30.).into_any_element(),
            None => style::avatar_of("?", "gray", true, 30.).into_any_element(),
        };
        let line = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().min_w(px(0.)).font_weight(FontWeight::SEMIBOLD).text_size(px(13.)).child(label(name)))
            .when(author.is_some_and(|p| p.deactivated), |d| d.child(style::note("(deactivated)")))
            .child(div().text_size(px(11.)).text_color(style::faint()).child(style::ago(r.created_at, Utc::now())))
            .when(r.edited_at.is_some() && !deleted, |d| {
                d.child(div().text_size(px(11.)).text_color(style::faint()).child("(edited)"))
            })
            .when(m.sending, |d| d.child(div().text_size(px(11.)).text_color(style::faint()).child("Sending…")));
        let body: AnyElement = if deleted {
            div().text_color(style::faint()).italic().child("This message was deleted.").into_any_element()
        } else if let Some(e) = editing {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                    this.cancel_edit(window, cx);
                    cx.stop_propagation();
                }))
                .child(
                    div().p_1().rounded(px(6.)).border_1().border_color(style::line()).child(markdown_editor(&e.input)),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            button("message-save", "Save", Look::Primary, true)
                                .on_click(cx.listener(|this, _, window, cx| this.save_edit(window, cx))),
                        )
                        .child(
                            button("message-cancel", "Cancel", Look::Plain, true)
                                .on_click(cx.listener(|this, _, window, cx| this.cancel_edit(window, cx))),
                        ),
                )
                .into_any_element()
        } else {
            let view = markdown_view_in(&r.body, &Reader(snap));
            let probes = view.probes();
            let shell = self.shell.clone();
            div()
                .id(ElementId::Name(format!("message-body-{id}").into()))
                .test_support()
                .w_full()
                .child(view)
                .on_click(move |ev, _, cx| {
                    if let Some(target) = link_at(&probes, ev.position()) {
                        open_target(&shell, &target, cx);
                    }
                })
                .into_any_element()
        };
        let group = format!("message-{id}");
        let tools = (actions && mine && !deleted && editing.is_none() && r.seq > 0).then(|| {
            let message = m.clone();
            div()
                .absolute()
                .top(px(4.))
                .right(px(8.))
                .flex()
                .gap_1()
                .opacity(0.)
                .group_hover(group.clone(), |s| s.opacity(1.))
                .child(
                    button(ElementId::Name(format!("message-edit-{id}").into()), "Edit", Look::Plain, true)
                        .on_click(cx.listener(move |this, _, window, cx| this.start_edit(&message, window, cx))),
                )
                .child(
                    button(ElementId::Name(format!("message-delete-{id}").into()), "Delete", Look::Danger, true)
                        .on_click(cx.listener(move |this, _, _, cx| this.delete(id, cx))),
                )
        });
        let _ = window;
        div()
            .id(ElementId::Name(group.clone().into()))
            .test_support()
            .group(group)
            .relative()
            .flex()
            .gap(px(10.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(8.))
            .when(mentions_me, |d| d.bg(style::mentions_me_bg()))
            .when(!mentions_me, |d| d.hover(|s| s.bg(style::panel())))
            .child(avatar)
            .child(div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(2.)).child(line).child(body))
            .when_some(tools, |d, t| d.child(t))
            .into_any_element()
    }
}

/// A channel's mark in the sidebar and its header: `#`, or a small lock for a private channel.
pub fn channel_mark(kind: ChannelKind, color: gpui_kit::Hsla) -> impl IntoElement {
    let lock = kind == ChannelKind::Private;
    div()
        .flex_none()
        .w(px(16.))
        .h(px(16.))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .when(!lock, |d| d.text_color(color).font_weight(FontWeight::SEMIBOLD).child("#"))
        .when(lock, |d| {
            d.child(
                div().w(px(7.)).h(px(5.)).border_t_2().border_l_2().border_r_2().border_color(color).rounded_t(px(4.)),
            )
            .child(div().w(px(10.)).h(px(7.)).rounded(px(2.)).bg(color))
        })
}

impl Render for ChannelPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown().cloned() else { return div().into_any_element() };
        let Some(channel) = snap.channels.get(&self.channel).cloned() else { return div().into_any_element() };
        let writable = ui.store.writable();
        let can_post = writable && chat::can_post(&snap, channel.id);
        let messages = ui.store.messages(channel.id);
        let thread = ui.store.thread(channel.id).cloned().unwrap_or_default();
        let typing = chat::typing_line(&snap, &ui.store.typing_in(channel.id, Utc::now()));
        let mark = ui.new_since.filter(|(c, _)| *c == channel.id).map_or(0, |(_, m)| m);
        let picker = self.picker.clone();

        // The composer follows the channel: its placeholder, and read-only when nothing can be posted.
        let wanted = (placeholder(&snap, &channel, can_post), can_post);
        if self.composer_state != wanted {
            self.composer_state = wanted.clone();
            self.composer.update(cx, |c, cx| {
                c.set_placeholder(wanted.0.clone(), window, cx);
                c.set_disabled(!wanted.1, cx);
            });
        }

        let mut rows: Vec<AnyElement> = Vec::new();
        match &messages {
            None if thread.refused => rows.push(empty("This channel's messages can't be read.")),
            None => rows.push(empty("Loading messages…")),
            Some(list) if list.is_empty() => rows.push(empty("No messages yet.")),
            Some(list) => {
                if thread.has_older() {
                    let loading = thread.loading_older;
                    rows.push(
                        div()
                            .flex()
                            .justify_center()
                            .py_2()
                            .child(
                                button(
                                    "messages-older",
                                    if loading { "Loading…" } else { "Show earlier messages" },
                                    Look::Ghost,
                                    !loading && writable,
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let channel = this.channel;
                                    this.ui.update(cx, |ui, cx| {
                                        ui.load_older(channel);
                                        cx.notify();
                                    });
                                })),
                            )
                            .into_any_element(),
                    );
                }
                let first_new = chat::first_new(list, mark, snap.me);
                for m in list {
                    if Some(m.record.id) == first_new {
                        rows.push(new_line());
                    }
                    rows.push(self.message_row(&snap, m, can_post, window, cx));
                }
            }
        }
        // A new message at the end scrolls the list down to it.
        let newest = messages.as_ref().and_then(|l| l.last()).map(|m| m.record.id);
        if newest != self.newest {
            self.newest = newest;
            self.scroll.scroll_to_bottom();
        }

        let picker_el = picker
            .as_ref()
            .map(|p| picker_view(&snap, p, cx, |this: &mut ChannelPane, n, window, cx| this.pick(n, window, cx)));
        let open = picker.is_some();
        div()
            .id("channel")
            .test_support()
            .size_full()
            .flex()
            .flex_col()
            .child(self.header(&snap, &channel, cx))
            .child(
                div()
                    .id("messages")
                    .test_support()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(px(20.))
                    .py(px(12.))
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .child(
                div()
                    .id("typing")
                    .test_support()
                    .h(px(18.))
                    .px(px(20.))
                    .text_size(px(12.))
                    .text_color(style::mute())
                    .when_some(typing, |d, t| d.child(label(t))),
            )
            .child(
                div()
                    .id("composer-box")
                    .relative()
                    .border_t_1()
                    .border_color(style::line())
                    .px(px(20.))
                    .pt(px(10.))
                    .pb(px(14.))
                    .when(open, |d| {
                        d.capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                            if let Some(p) = &mut this.picker {
                                p.up();
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }))
                        .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                            if let Some(p) = &mut this.picker {
                                p.down();
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }))
                        .capture_action(cx.listener(move |this, _: &IndentInline, window, cx| {
                            if let Some(n) = this.picker.as_ref().map(|p| p.selected) {
                                this.pick(n, window, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                            this.picker = None;
                            cx.stop_propagation();
                            cx.notify();
                        }))
                    })
                    .child(
                        div()
                            .id("composer")
                            .test_support()
                            .p_1()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(style::line())
                            .child(markdown_editor(&self.composer)),
                    )
                    .when_some(picker_el, |d, p| d.child(div().absolute().bottom_full().left(px(20.)).child(p))),
            )
            .into_any_element()
    }
}

fn empty(text: &'static str) -> AnyElement {
    div().p(px(30.)).flex().justify_center().text_color(style::mute()).child(text).into_any_element()
}

/// The red "New" line above the first unread message.
fn new_line() -> AnyElement {
    div()
        .id("new-line")
        .test_support()
        .flex()
        .items_center()
        .gap_2()
        .my(px(6.))
        .text_color(style::red())
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .child("New")
        .child(div().flex_1().h(px(1.)).bg(style::red()))
        .into_any_element()
}
