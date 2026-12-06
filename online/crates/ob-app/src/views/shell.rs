//! The signed-in window: sidebar, content, the one overlay, the connection banner and toasts.
//! Every action arrives here (from the menu bar, a shortcut, the command bar or a button) and is
//! carried out on the window's state.
use chrono::{Local, NaiveDate, Utc};
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder as _,
    px,
};
use ob_client::calls::ImportMode;
use ob_client::ops::{Op, ProjectPatch};
use ob_client::query;
use ob_client::store::Conn;
use ob_sdk::Client;
use ob_shared::access::Level;
use ob_shared::model::{PinKind, WorkspaceRole};
use ob_shared::records::Snapshot;
use uuid::Uuid;

use super::access::AddChoice;
use super::actions::*;
use super::chat::{ChannelPane, Reader};
use super::chat_sheets::{EditChannelSheet, NewChannelSheet};
use super::docs::PagePane;
use super::icon_picker::{IconPicker, Picked};
use super::invite::InviteSheet;
use super::new_project::NewProjectSheet;
use super::new_task::NewTaskSheet;
use super::palette::Palette;
use super::people::AccountInputs;
use super::project_settings::ProjectSettingsSheet;
use super::reorder::{DraggedRow, Hint, List};
use super::style::{self, Look, button};
use super::task_sheet::TaskSheet;
use super::theme_editor::ThemeEditor;
use super::tokens::{self, NewTokenSheet};
use super::{chat_sheets, content, docs, import, leaving, look, manage_projects, people, project, settings, sidebar};
use crate::state::nav::{Tab, View};
use crate::state::overlay::Overlay;
use crate::state::settings::ProjectThemes;
use crate::state::ui::{ImportStep, Leave, Ui};
use crate::text::markdown_view::{markdown_view, markdown_view_in};
use crate::text::wrapped;

/// Why someone who doesn't manage a project can't archive or delete it.
const ARCHIVE_OR_DELETE: &str = "Only the project's managers can archive or delete it.";

/// A dropdown opened from the content (a board filter or a select). Counts as the one overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dropdown {
    Assignee,
    Label,
    Module,
    Priority,
    /// A person's workspace role, on the Members screen.
    Role(Uuid),
    /// A person's role in the open project, on its Members & access tab.
    ProjectRole(Uuid),
    /// Who to add to the open project, and as what.
    AddPerson,
    AddRole,
    /// The board's Display options: layout, what cards show, density, done lanes.
    Display,
}

impl Dropdown {
    /// The board's filters, drawn under the filter bar.
    pub fn is_filter(self) -> bool {
        matches!(self, Dropdown::Assignee | Dropdown::Label | Dropdown::Module | Dropdown::Priority)
    }
}

pub struct Shell {
    pub ui: Entity<Ui>,
    pub focus: FocusHandle,
    /// For reads the store doesn't keep (task history). `None` in tests.
    pub api: Option<Client>,
    pub dropdown: Option<Dropdown>,
    /// Where a dragged card would land: lane, after, before.
    pub(crate) drag_hint: Option<(Uuid, Option<Uuid>, Option<Uuid>)>,
    /// Where a dragged pin or project would land.
    pub(crate) reorder: Option<Hint>,
    palette: Option<Entity<Palette>>,
    pub task_sheet: Option<Entity<TaskSheet>>,
    new_task: Option<Entity<NewTaskSheet>>,
    new_project: Option<Entity<NewProjectSheet>>,
    invite: Option<Entity<InviteSheet>>,
    new_channel: Option<Entity<NewChannelSheet>>,
    edit_channel: Option<Entity<EditChannelSheet>>,
    /// The New API Token dialog, while it is open.
    pub new_token: Option<Entity<NewTokenSheet>>,
    pub project_settings: Option<Entity<ProjectSettingsSheet>>,
    /// Change Icon's picker and the project it is for; each pick is saved.
    pub icon_picker: Option<(Uuid, Entity<IconPicker>)>,
    icon_picked: Option<Subscription>,
    pub theme_editor: Option<Entity<ThemeEditor>>,
    /// The open channel or direct message.
    pub chat: Option<Entity<ChannelPane>>,
    /// The open page.
    pub page: Option<Entity<PagePane>>,
    /// Whether the window's activation is followed yet (it needs the window, which `new` hasn't).
    watching_activation: bool,
    pub(crate) structure: Option<project::StructureInputs>,
    /// The Account screen's fields, while it is open.
    pub account: Option<AccountInputs>,
    /// The access tab's "add someone" choices.
    pub(crate) access_add: Option<AddChoice>,
}

/// The shell asks the app to quit, sign out or close the window once everything typed has
/// reached the server (the shell itself can't end its session or the app).
impl EventEmitter<Leave> for Shell {}

impl Shell {
    pub fn new(ui: Entity<Ui>, api: Option<Client>, cx: &mut Context<Self>) -> Self {
        cx.observe(&ui, |_, ui, cx| {
            // Done waiting for the server: the app quits, signs out or closes the window.
            if let Some(why) = ui.update(cx, |ui, _| ui.take_left()) {
                cx.emit(why);
            }
            cx.notify();
        })
        .detach();
        Self {
            ui,
            focus: cx.focus_handle(),
            api,
            dropdown: None,
            drag_hint: None,
            reorder: None,
            palette: None,
            task_sheet: None,
            new_task: None,
            new_project: None,
            invite: None,
            new_channel: None,
            edit_channel: None,
            new_token: None,
            project_settings: None,
            icon_picker: None,
            icon_picked: None,
            theme_editor: None,
            chat: None,
            page: None,
            watching_activation: false,
            structure: None,
            account: None,
            access_add: None,
        }
    }

    pub fn today(&self, cx: &App) -> NaiveDate {
        self.ui.read(cx).today.unwrap_or_else(|| Local::now().date_naive())
    }

    /// Makes a change through the store; refusals become toasts.
    pub fn change(&mut self, op: Op, cx: &mut Context<Self>) -> bool {
        self.ui.update(cx, |ui, cx| {
            let sent = ui.change(op, Utc::now());
            cx.notify();
            sent
        })
    }

    pub fn go(&mut self, view: View, cx: &mut Context<Self>) {
        self.dropdown = None;
        // The Account screen's fields start afresh each time it opens.
        self.account = None;
        self.ui.update(cx, |ui, cx| {
            // A popover belongs to the page it opened on (the theme editor saves as it closes).
            if ui.overlays.current().is_some_and(Overlay::is_popover) {
                ui.overlays.close();
            }
            ui.go(view);
            cx.notify();
        });
    }

    pub fn open(&mut self, overlay: Overlay, cx: &mut Context<Self>) {
        self.dropdown = None;
        self.ui.update(cx, |ui, cx| {
            ui.overlays.open(overlay);
            cx.notify();
        });
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dropdown = None;
        match self.ui.read(cx).overlays.current() {
            Some(Overlay::DocConflict { .. }) => {
                // Closing a conflict without a pick keeps both texts: nothing typed is dropped.
                self.settle_conflict(ob_client::docs::Settle::Both, window, cx);
                return;
            }
            // Asked from Manage Projects: back to it.
            Some(Overlay::DeleteProject { from_manage: true, .. }) => {
                self.open(Overlay::ManageProjects, cx);
                return;
            }
            // Closing "Saving…" or "Quit anyway?" is staying.
            Some(Overlay::Leaving) => {
                self.ui.update(cx, |ui, cx| {
                    ui.stay(Utc::now());
                    cx.notify();
                });
                window.focus(&self.focus, cx);
                return;
            }
            _ => {}
        }
        self.ui.update(cx, |ui, cx| {
            // An import on its way still says what came in, as a toast.
            if ui.overlays.current() == Some(&Overlay::Import)
                && ui.import.as_ref().is_some_and(|i| i.step != ImportStep::Sending)
            {
                ui.import = None;
            }
            ui.overlays.close();
            // An open channel shows again: what it shows is read.
            ui.mark_read(Utc::now());
            cx.notify();
        });
        // Back to the composer in a channel, else to the window.
        match self.chat.clone() {
            Some(pane) if matches!(self.ui.read(cx).view(), View::Channel(_)) => {
                pane.update(cx, |p, cx| p.focus(window, cx))
            }
            _ => window.focus(&self.focus, cx),
        }
    }

    pub fn toggle_dropdown(&mut self, d: Dropdown, cx: &mut Context<Self>) {
        // A dropdown is over the window too: it closes any overlay, and the overlay closes it.
        if self.dropdown == Some(d) {
            self.dropdown = None;
        } else {
            self.ui.update(cx, |ui, _| ui.overlays.close());
            self.dropdown = Some(d);
        }
        cx.notify();
    }

    fn toast(&mut self, text: &str, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            ui.toast(text.to_string(), Utc::now());
            cx.notify();
        });
    }

    /// The project the window is in, if any.
    fn current_project(&self, cx: &App) -> Option<Uuid> {
        self.ui.read(cx).view().project()
    }

    /// The work item the action is about: the open sheet's.
    fn current_task(&self, cx: &App) -> Option<Uuid> {
        match self.ui.read(cx).overlays.current() {
            Some(Overlay::Task(id)) => Some(*id),
            _ => None,
        }
    }

    // --- Actions ---

    pub fn new_task(&mut self, lane: Option<Uuid>, cx: &mut Context<Self>) {
        let Some(project) = self.current_project(cx) else {
            self.toast("Open a project to add a work item to it.", cx);
            return;
        };
        let ui = self.ui.read(cx);
        let allowed = ui.store.writable() && ui.store.shown().is_some_and(|s| query::level(s, project) >= Level::Edit);
        if !allowed {
            let msg = if ui.store.writable() {
                "You can view this project, not edit it."
            } else {
                "Offline: nothing can be changed until the connection is back."
            };
            self.toast(msg, cx);
            return;
        }
        self.open(Overlay::NewTask { project, lane }, cx);
    }

    fn new_project(&mut self, cx: &mut Context<Self>) {
        let guest = self.ui.read(cx).store.shown().and_then(query::my_role) == Some(WorkspaceRole::Guest);
        if guest {
            self.toast("Guests can't create projects.", cx);
            return;
        }
        self.open(Overlay::NewProject, cx);
    }

    /// Whether the signed-in person is the owner or an admin.
    fn staff(&self, cx: &App) -> bool {
        self.ui.read(cx).store.shown().and_then(query::my_role).is_some_and(WorkspaceRole::is_staff)
    }

    /// Opens the invite dialog (the owner and admins).
    pub fn invite_people(&mut self, cx: &mut Context<Self>) {
        if !self.staff(cx) {
            self.toast("Only the owner and admins can invite people.", cx);
            return;
        }
        self.ui.update(cx, |ui, _| ui.invite_error = None);
        self.open(Overlay::Invite, cx);
    }

    /// Goes to one of the owner's and admins' screens.
    fn go_staff(&mut self, view: View, cx: &mut Context<Self>) {
        if !self.staff(cx) {
            self.toast("Members, invites and the audit log are for the owner and admins.", cx);
            return;
        }
        self.go(view, cx);
    }

    fn show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        // On a project's page, its project.
        let project = self.current_project(cx).or_else(|| {
            let ui = self.ui.read(cx);
            ui.store.shown().and_then(|s| match ui.view() {
                View::Doc(_) => docs::new_page_place(s, ui.view()),
                _ => None,
            })
        });
        match project {
            Some(id) => self.go(View::Project { id, tab }, cx),
            None => self.toast("Open a project first.", cx),
        }
    }

    /// The project the Project menu acts on: the one in view, on its tabs or one of its pages.
    fn menu_project(&self, cx: &App) -> Option<Uuid> {
        self.ui.read(cx).tinting_project().map(|p| p.id)
    }

    /// Whether the person can change the project's name, key, icon and theme now; why not if not.
    fn can_manage(&self, project: Uuid, cx: &App) -> Result<(), &'static str> {
        self.manage_check(project, "Only the project's managers can change its settings.", cx)
    }

    /// Whether the person manages `project` and can change it now; `refusal` if they don't.
    fn manage_check(&self, project: Uuid, refusal: &'static str, cx: &App) -> Result<(), &'static str> {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown() else { return Err("Still loading.") };
        if !ui.store.writable() {
            return Err("Offline: nothing can be changed until the connection is back.");
        }
        // Managers keep manage on an archived project (to unarchive it), so its look too.
        if query::level(snap, project) >= Level::Manage { Ok(()) } else { Err(refusal) }
    }

    /// Manage Projects, for everyone but guests.
    pub fn manage_projects(&mut self, cx: &mut Context<Self>) {
        let guest = self.ui.read(cx).store.shown().and_then(query::my_role) == Some(WorkspaceRole::Guest);
        if guest {
            self.toast("Guests can't manage projects.", cx);
        } else {
            self.open(Overlay::ManageProjects, cx);
        }
    }

    /// Archives the project, or restores it if it is archived (its managers).
    pub fn toggle_project_archived(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if let Err(why) = self.manage_check(id, ARCHIVE_OR_DELETE, cx) {
            self.toast(why, cx);
            return;
        }
        let archived =
            self.ui.read(cx).store.shown().and_then(|s| s.projects.get(&id)).map(|p| p.archived_at.is_some());
        match archived {
            Some(true) => self.change(Op::UnarchiveProject { id }, cx),
            Some(false) => self.change(Op::ArchiveProject { id }, cx),
            None => false,
        };
    }

    /// "Delete …?" for the project (its managers); `from_manage` goes back to Manage Projects.
    pub fn ask_delete_project(&mut self, id: Uuid, from_manage: bool, cx: &mut Context<Self>) {
        match self.manage_check(id, ARCHIVE_OR_DELETE, cx) {
            Ok(()) => self.open(Overlay::DeleteProject { id, from_manage }, cx),
            Err(why) => self.toast(why, cx),
        }
    }

    /// Deletes the project once asked; a page of it in view gives way to Home.
    pub fn delete_project(&mut self, id: Uuid, from_manage: bool, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.menu_project(cx) == Some(id);
        if !self.change(Op::DeleteProject { id }, cx) {
            return;
        }
        if here {
            self.go(View::Home, cx);
        }
        if from_manage {
            self.open(Overlay::ManageProjects, cx);
        } else {
            self.close_overlay(window, cx);
        }
    }

    /// Drops a dragged pin or project where the pointer showed it would land.
    pub fn drop_row(&mut self, list: List, dragged: &DraggedRow, cx: &mut Context<Self>) {
        let hint = self.reorder.take();
        let Some((after, before)) = hint.filter(|h| h.list == list && dragged.list == list).and_then(|h| h.anchors)
        else {
            return;
        };
        let op = match list {
            List::Pins(_) => Op::MovePin { pin_id: dragged.id, after, before },
            List::Projects => Op::MoveProject { id: dragged.id, after, before },
        };
        self.change(op, cx);
    }

    /// File > Import…: the Open dialog, then the Import sheet for the picked file.
    pub fn import_file(&mut self, cx: &mut Context<Self>) {
        let ui = self.ui.read(cx);
        if !ui.store.shown().and_then(query::my_role).is_some_and(WorkspaceRole::is_staff) {
            self.toast("Only the workspace's owner and admins can import.", cx);
            return;
        }
        if !ui.store.writable() {
            self.toast("Offline: nothing can be changed until the connection is back.", cx);
            return;
        }
        let picked = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            let path = match picked.await {
                Ok(Ok(Some(mut paths))) => paths.pop(),
                Ok(Err(e)) => {
                    let why = format!("The Open dialog couldn't be shown: {e}");
                    let _ = this.update(cx, |sh, cx| sh.toast(&why, cx));
                    None
                }
                _ => None,
            };
            let Some(path) = path else { return };
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let read = std::fs::read_to_string(&path);
            let _ = this.update(cx, |sh, cx| match read {
                Ok(text) => sh.begin_import(name, &text, cx),
                Err(e) => sh.toast(&format!("“{name}” couldn't be read: {e}."), cx),
            });
        })
        .detach();
    }

    /// The Import sheet for a file's text, once it reads as an export (JSON).
    pub fn begin_import(&mut self, name: String, text: &str, cx: &mut Context<Self>) {
        match serde_json::from_str::<serde_json::Value>(text) {
            Ok(file) if file.is_object() => {
                self.dropdown = None;
                self.ui.update(cx, |ui, cx| {
                    ui.begin_import(name, file);
                    cx.notify();
                });
            }
            _ => self.toast(&format!("“{name}” isn't an OpenBoard export file."), cx),
        }
    }

    /// Moves the Import sheet between choosing and Replace All's second question.
    pub fn import_step(&mut self, step: ImportStep, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            if let Some(i) = ui.import.as_mut().filter(|i| i.step != ImportStep::Sending) {
                i.step = step;
                i.error = None;
            }
            cx.notify();
        });
    }

    pub fn send_import(&mut self, mode: ImportMode, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            ui.send_import(mode);
            cx.notify();
        });
    }

    /// Runs `f` on the project in view, or says why it can't.
    fn on_menu_project(&mut self, f: fn(&mut Self, Uuid, &mut Context<Self>), cx: &mut Context<Self>) {
        match self.menu_project(cx) {
            Some(id) => f(self, id, cx),
            None => self.toast("Open a project first.", cx),
        }
    }

    pub fn project_settings_of(&mut self, id: Uuid, cx: &mut Context<Self>) {
        match self.can_manage(id, cx) {
            Ok(()) => self.open(Overlay::ProjectSettings(id), cx),
            Err(why) => self.toast(why, cx),
        }
    }

    /// Change Icon: the picker under the project's icon in its header (from one of its pages, on
    /// its board first, as the Mac app brings the project forward).
    pub fn change_icon_of(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if let Err(why) = self.can_manage(id, cx) {
            self.toast(why, cx);
            return;
        }
        if !matches!(self.ui.read(cx).view(), View::Project { id: shown, .. } if shown == id) {
            self.go(View::Project { id, tab: Tab::Board }, cx);
        }
        self.open(Overlay::ProjectIcon(id), cx);
    }

    /// Edit Theme: the editor beside the sidebar, over the project's own window.
    pub fn edit_theme_of(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if let Err(why) = self.can_manage(id, cx) {
            self.toast(why, cx);
            return;
        }
        if self.menu_project(cx) != Some(id) {
            self.go(View::Project { id, tab: Tab::Board }, cx);
        }
        self.open(Overlay::Theme(id), cx);
    }

    /// A pick in Change Icon, saved at once.
    fn set_icon(&mut self, id: Uuid, icon: String, cx: &mut Context<Self>) {
        let same = self.ui.read(cx).store.shown().and_then(|s| s.projects.get(&id)).is_some_and(|p| p.icon == icon);
        if !same {
            self.change(
                Op::UpdateProject { id, patch: ProjectPatch { icon: Some(icon), ..ProjectPatch::default() } },
                cx,
            );
        }
    }

    /// Lets the theme editor go, saving its theme when it differs from the project's, and stops
    /// showing its preview.
    fn leave_theme_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.theme_editor.take() else { return };
        let (id, theme) = {
            let e = editor.read(cx);
            (e.project, e.draft.theme())
        };
        let stored = self.ui.read(cx).store.shown().and_then(|s| s.projects.get(&id)).map(|p| p.theme.clone());
        if stored.is_some_and(|t| t != theme) {
            self.change(
                Op::UpdateProject { id, patch: ProjectPatch { theme: Some(theme), ..ProjectPatch::default() } },
                cx,
            );
        }
        self.ui.update(cx, |ui, cx| {
            ui.theme_preview = None;
            cx.notify();
        });
    }

    pub fn toggle_pin(&mut self, task: Uuid, cx: &mut Context<Self>) {
        let Some(s) = self.ui.read(cx).store.shown() else { return };
        let Some(t) = s.tasks.get(&task) else { return };
        let op = match query::pin_of(s, task) {
            Some(pin) => Op::Unpin { pin_id: pin.id },
            None => Op::Pin { project_id: t.project_id, kind: PinKind::Task, item_id: task },
        };
        self.change(op, cx);
    }

    /// Pins a module, or unpins it (anyone who can see its project).
    pub fn toggle_module_pin(&mut self, module: Uuid, cx: &mut Context<Self>) {
        let Some(s) = self.ui.read(cx).store.shown() else { return };
        let Some(m) = s.modules.get(&module) else { return };
        let op = match query::pin_of(s, module) {
            Some(pin) => Op::Unpin { pin_id: pin.id },
            None => Op::Pin { project_id: m.project_id, kind: PinKind::Module, item_id: module },
        };
        self.change(op, cx);
    }

    pub fn toggle_archived(&mut self, task: Uuid, cx: &mut Context<Self>) {
        let Some(s) = self.ui.read(cx).store.shown() else { return };
        let Some(t) = s.tasks.get(&task) else { return };
        let op = if t.archived_at.is_some() { Op::RestoreTask { id: task } } else { Op::ArchiveTask { id: task } };
        self.change(op, cx);
    }

    /// Quit, Sign Out or the window's close button: what is being typed is saved first (the open
    /// work item's title, notes and due date, a page's title and text), and the app is told
    /// ([`Leave`]) once everything has reached the server: at once if it has. Meanwhile "Saving…"
    /// shows; changes that can't reach the server (offline, refused, no answer in 10 s) ask
    /// whether to go anyway. Returns whether it went at once; for the close button the window
    /// then simply closes, so the app isn't told.
    pub fn leave(&mut self, why: Leave, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.dropdown = None;
        let unsent = self.send_typed(cx);
        let at_once = self.ui.update(cx, |ui, cx| {
            let at_once = ui.leave_with(why, unsent, Utc::now());
            cx.notify();
            at_once
        });
        if at_once {
            if why != Leave::Close {
                cx.emit(why);
            }
        } else {
            // The keys are the window's while it waits: nothing more is typed into the page.
            window.focus(&self.focus, cx);
        }
        at_once
    }

    /// Sends what is being typed now, for an app quitting without asking (the Dock's Quit, the
    /// computer shutting down): there's no time to wait. Returns whether everything has reached
    /// the server.
    pub fn flush(&mut self, cx: &mut Context<Self>) -> bool {
        self.send_typed(cx);
        self.ui.update(cx, |ui, _| ui.flush(Utc::now()))
    }

    /// Sends what the open work item's fields and the page's title hold that isn't saved (the
    /// page's text goes with the Ui's own flush). Returns what couldn't even be sent, in words.
    fn send_typed(&mut self, cx: &mut Context<Self>) -> Vec<String> {
        let mut unsent: Vec<String> = self.leave_task_sheet(cx).into_iter().collect();
        if let Some(page) = self.page.clone() {
            match page.read(cx).unsaved_title(cx) {
                Ok(Some(op)) => {
                    self.change(op, cx);
                }
                Ok(None) => {}
                Err(why) => unsent.push(why),
            }
        }
        unsent
    }

    fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(Leave::SignOut, window, cx);
    }

    /// New API Token… (Account): the dialog opens over the person's account.
    pub fn new_api_token(&mut self, cx: &mut Context<Self>) {
        if self.ui.read(cx).view() != View::Account {
            self.go(View::Account, cx);
        }
        self.ui.update(cx, |ui, _| ui.token_error = None);
        self.open(Overlay::NewToken, cx);
    }

    fn new_channel(&mut self, cx: &mut Context<Self>) {
        let allowed = self.ui.read(cx).store.shown().is_some_and(ob_client::chat::can_create_channel);
        if !allowed {
            self.toast("Guests can't create channels.", cx);
            return;
        }
        self.open(Overlay::NewChannel, cx);
    }

    /// The channel the window is in, if any.
    fn current_channel(&self, cx: &App) -> Option<Uuid> {
        match self.ui.read(cx).view() {
            View::Channel(id) => Some(id),
            _ => None,
        }
    }

    fn channel_members(&mut self, cx: &mut Context<Self>) {
        let private = self.current_channel(cx).filter(|id| {
            self.ui
                .read(cx)
                .store
                .shown()
                .and_then(|s| s.channels.get(id))
                .is_some_and(|c| c.kind == ob_shared::model::ChannelKind::Private)
        });
        match private {
            Some(id) => self.open(Overlay::ChannelMembers(id), cx),
            None => self.toast("Open a private channel to see its members.", cx),
        }
    }

    fn edit_channel(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.current_channel(cx) else {
            self.toast("Open a channel to edit it.", cx);
            return;
        };
        let allowed = self.ui.read(cx).store.shown().is_some_and(|s| ob_client::chat::can_edit_channel(s, id));
        if !allowed {
            self.toast("Only the channel's maker, the owner and admins can rename it or change its topic.", cx);
            return;
        }
        self.open(Overlay::EditChannel(id), cx);
    }

    /// Settles the page conflict the window shows, then hands the keys back.
    pub fn settle_conflict(&mut self, how: ob_client::docs::Settle, window: &mut Window, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            ui.settle_conflict(how, Utc::now());
            cx.notify();
        });
        window.focus(&self.focus, cx);
    }

    /// Makes an "Untitled" page at the end of the workspace (`project` none) or a project's pages,
    /// and opens it with its title selected.
    pub fn new_page(&mut self, project: Option<Uuid>, cx: &mut Context<Self>) {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown() else { return };
        let why = if !ui.store.writable() {
            Some("Offline: nothing can be changed until the connection is back.")
        } else if !ob_client::docs::can_create(snap, project, None) {
            Some(docs::cannot_create(snap, project))
        } else {
            None
        };
        if let Some(why) = why {
            self.toast(why, cx);
            return;
        }
        self.dropdown = None;
        self.ui.update(cx, |ui, cx| {
            ui.new_page(project, Utc::now());
            cx.notify();
        });
    }

    /// New Page: in the project the window is in, else in the workspace.
    fn new_page_here(&mut self, cx: &mut Context<Self>) {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown() else { return };
        let place = docs::new_page_place(snap, ui.view());
        self.new_page(place, cx);
    }

    /// The page in view, if any.
    fn current_page(&self, cx: &App) -> Option<Uuid> {
        match self.ui.read(cx).view() {
            View::Doc(id) => Some(id),
            _ => None,
        }
    }

    /// Whether the person can edit the page now, with why not when they can't.
    fn page_editable(&self, doc: Uuid, cx: &App) -> Result<(), &'static str> {
        let ui = self.ui.read(cx);
        let Some(snap) = ui.store.shown() else { return Err("Still loading.") };
        let Some(d) = snap.docs.get(&doc) else { return Err("Open a page first.") };
        if !ui.store.writable() {
            return Err("Offline: nothing can be changed until the connection is back.");
        }
        if ob_client::docs::level(snap, d) >= Level::Edit {
            return Ok(());
        }
        let project_archived =
            d.project_id.and_then(|p| snap.projects.get(&p)).is_some_and(|p| p.archived_at.is_some());
        Err(if project_archived {
            "This project is archived, so its pages are read-only."
        } else if d.archived_at.is_some() {
            "This page is archived, so it is read-only."
        } else {
            "You can view this page, not change it."
        })
    }

    /// Whether someone else holds the page's edit lease now.
    fn someone_else_editing(&self, doc: Uuid, cx: &App) -> bool {
        let ui = self.ui.read(cx);
        ui.store.shown().and_then(|s| ob_client::docs::editor(s, doc, Utc::now()).filter(|u| *u != s.me)).is_some()
    }

    /// Edit or View Page: switches the page in view between editing and reading.
    fn edit_or_view_page(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.current_page(cx) else {
            self.toast("Open a page first.", cx);
            return;
        };
        if let Err(why) = self.page_editable(doc, cx) {
            self.toast(why, cx);
            return;
        }
        if self.someone_else_editing(doc, cx) {
            self.toast("Someone else is editing this page. You can edit it when they stop.", cx);
            return;
        }
        self.ui.update(cx, |ui, cx| {
            let reading = !ui.doc_reading;
            ui.read_doc(reading, Utc::now());
            cx.notify();
        });
    }

    fn page_history(&mut self, cx: &mut Context<Self>) {
        match self.current_page(cx) {
            Some(doc) => {
                self.dropdown = None;
                self.ui.update(cx, |ui, cx| {
                    ui.open_history(doc);
                    cx.notify();
                });
            }
            None => self.toast("Open a page to see its history.", cx),
        }
    }

    fn move_page(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.current_page(cx) else {
            self.toast("Open a page to move it.", cx);
            return;
        };
        match self.page_editable(doc, cx) {
            Ok(()) => self.open(Overlay::MoveDoc(doc), cx),
            Err(why) => self.toast(why, cx),
        }
    }

    /// Moves a page under `parent` (or to the top of its place), last there, then closes Move.
    pub fn move_page_to(&mut self, doc: Uuid, parent: Option<Uuid>, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.ui.read(cx).store.shown().and_then(|s| s.docs.get(&doc)).map(|d| d.parent_id);
        if here.is_some_and(|here| here != parent) {
            self.change(Op::MoveDoc { id: doc, parent_id: parent, after: None, before: None }, cx);
        }
        self.close_overlay(window, cx);
    }

    /// Archive or Restore Page: archives the page in view (with the pages under it), or restores
    /// an archived one.
    fn archive_page(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.current_page(cx) else {
            self.toast("Open a page to archive it.", cx);
            return;
        };
        let archived =
            self.ui.read(cx).store.shown().and_then(|s| s.docs.get(&doc)).is_some_and(|d| d.archived_at.is_some());
        if archived {
            self.restore_page(doc, cx);
            return;
        }
        if let Err(why) = self.page_editable(doc, cx) {
            self.toast(why, cx);
            return;
        }
        // Not while someone else is editing it: it would turn read-only under their typing.
        if self.someone_else_editing(doc, cx) {
            self.toast("Someone else is editing this page. You can archive it when they stop.", cx);
            return;
        }
        self.archive_page_now(doc, cx);
    }

    /// Archives a page, saving what was typed in it first.
    pub fn archive_page_now(&mut self, doc: Uuid, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            ui.archive_doc(doc, Utc::now());
            cx.notify();
        });
    }

    /// Restores an archived page.
    pub fn restore_page(&mut self, doc: Uuid, cx: &mut Context<Self>) {
        self.ui.update(cx, |ui, cx| {
            ui.restore_doc(doc, Utc::now());
            cx.notify();
        });
    }

    /// Builds the open channel's or page's view when the window goes to one.
    fn sync_content(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.ui.read(cx).view();
        match view {
            View::Doc(id) => {
                if self.page.as_ref().is_none_or(|p| p.read(cx).doc != id) {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    self.page = Some(cx.new(|cx| PagePane::new(shell, ui, id, window, cx)));
                }
            }
            _ => self.page = None,
        }
        match view {
            View::Channel(id) => {
                if self.chat.as_ref().is_none_or(|p| p.read(cx).channel != id) {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let pane = cx.new(|cx| ChannelPane::new(shell, ui, id, window, cx));
                    // The composer takes the keys, unless something is open over the window.
                    if self.ui.read(cx).overlays.current().is_none() {
                        pane.update(cx, |p, cx| p.focus(window, cx));
                    }
                    self.chat = Some(pane);
                }
            }
            _ => self.chat = None,
        }
    }

    /// Lets the work item sheet go, saving what its fields hold: they go with it, before they can
    /// say they were left.
    /// The work item's sheet goes: what its fields hold that isn't saved is sent. Returns why
    /// a due date typed in it wasn't saved, if it wasn't (also said in a toast).
    fn leave_task_sheet(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let sheet = self.task_sheet.take()?;
        let (op, why) = sheet.read(cx).unsaved(cx);
        if let Some(op) = op {
            self.change(op, cx);
        }
        let why = why.map(|why| format!("The due date wasn't saved. {why}"));
        if let Some(why) = &why {
            self.ui.update(cx, |ui, cx| {
                ui.toast(why.clone(), Utc::now());
                cx.notify();
            });
        }
        why
    }

    /// Builds the open overlay's view when it changes.
    fn sync_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.ui.read(cx).overlays.current().cloned();
        match &current {
            Some(Overlay::Palette) => {
                if self.palette.is_none() {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let p = cx.new(|cx| Palette::new(shell, ui, window, cx));
                    p.update(cx, |p, cx| p.focus(window, cx));
                    self.palette = Some(p);
                }
            }
            _ => self.palette = None,
        }
        match &current {
            Some(Overlay::Task(id)) => {
                if self.task_sheet.as_ref().is_none_or(|s| s.read(cx).task != *id) {
                    self.leave_task_sheet(cx);
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let id = *id;
                    let api = self.api.clone();
                    self.task_sheet = Some(cx.new(|cx| TaskSheet::new(shell, ui, api, id, window, cx)));
                }
            }
            _ => {
                self.leave_task_sheet(cx);
            }
        }
        match &current {
            Some(Overlay::NewTask { project, lane }) => {
                if self.new_task.as_ref().is_none_or(|s| s.read(cx).project != *project) {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let (project, lane) = (*project, *lane);
                    let sheet = cx.new(|cx| NewTaskSheet::new(shell, ui, project, lane, window, cx));
                    sheet.update(cx, |s, cx| s.focus(window, cx));
                    self.new_task = Some(sheet);
                }
            }
            _ => self.new_task = None,
        }
        match &current {
            Some(Overlay::NewProject) => {
                if self.new_project.is_none() {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let sheet = cx.new(|cx| NewProjectSheet::new(shell, ui, window, cx));
                    sheet.update(cx, |s, cx| s.focus(window, cx));
                    self.new_project = Some(sheet);
                }
            }
            _ => self.new_project = None,
        }
        match &current {
            Some(Overlay::Invite) => {
                if self.invite.is_none() {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    self.invite = Some(cx.new(|cx| InviteSheet::new(shell, ui, cx)));
                }
            }
            _ => self.invite = None,
        }
        match &current {
            Some(Overlay::NewChannel) => {
                if self.new_channel.is_none() {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let sheet = cx.new(|cx| NewChannelSheet::new(shell, ui, window, cx));
                    sheet.update(cx, |s, cx| s.focus(window, cx));
                    self.new_channel = Some(sheet);
                }
            }
            _ => self.new_channel = None,
        }
        match &current {
            Some(Overlay::EditChannel(id)) => {
                if self.edit_channel.as_ref().is_none_or(|s| s.read(cx).channel != *id) {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let id = *id;
                    let sheet = cx.new(|cx| EditChannelSheet::new(shell, ui, id, window, cx));
                    sheet.update(cx, |s, cx| s.focus(window, cx));
                    self.edit_channel = Some(sheet);
                }
            }
            _ => self.edit_channel = None,
        }
        match &current {
            Some(Overlay::NewToken) => {
                if self.new_token.is_none() {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let sheet = cx.new(|cx| NewTokenSheet::new(shell, ui, window, cx));
                    sheet.update(cx, |s, cx| s.focus(window, cx));
                    self.new_token = Some(sheet);
                }
            }
            _ => self.new_token = None,
        }
        match &current {
            Some(Overlay::ProjectSettings(id)) => {
                if self.project_settings.as_ref().is_none_or(|s| s.read(cx).project != *id) {
                    let shell = cx.entity();
                    let ui = self.ui.clone();
                    let id = *id;
                    let sheet = cx.new(|cx| ProjectSettingsSheet::new(shell, ui, id, window, cx));
                    sheet.update(cx, |s, cx| s.focus(window, cx));
                    self.project_settings = Some(sheet);
                }
            }
            _ => self.project_settings = None,
        }
        match &current {
            Some(Overlay::ProjectIcon(id)) => {
                if self.icon_picker.as_ref().is_none_or(|(p, _)| p != id) {
                    let id = *id;
                    let icon = self.ui.read(cx).store.shown().and_then(|s| s.projects.get(&id)).map(|p| p.icon.clone());
                    let picker = cx.new(|cx| IconPicker::new(icon.unwrap_or_default(), window, cx));
                    let picked =
                        cx.subscribe(&picker, move |this, _, ev: &Picked, cx| this.set_icon(id, ev.0.clone(), cx));
                    self.icon_picker = Some((id, picker));
                    self.icon_picked = Some(picked);
                }
            }
            _ => {
                self.icon_picker = None;
                self.icon_picked = None;
            }
        }
        match &current {
            Some(Overlay::Theme(id)) => {
                if self.theme_editor.as_ref().is_none_or(|e| e.read(cx).project != *id) {
                    self.leave_theme_editor(cx);
                    let ui = self.ui.clone();
                    let id = *id;
                    self.theme_editor = Some(cx.new(|cx| ThemeEditor::new(ui, id, cx)));
                }
            }
            _ => self.leave_theme_editor(cx),
        }
    }

    fn render_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let current = self.ui.read(cx).overlays.current().cloned()?;
        let body: AnyElement = match current {
            Overlay::Palette => self.palette.clone()?.into_any_element(),
            Overlay::Task(_) => self.task_sheet.clone()?.into_any_element(),
            Overlay::NewTask { .. } => self.new_task.clone()?.into_any_element(),
            Overlay::NewProject => self.new_project.clone()?.into_any_element(),
            Overlay::NotesConflict { task, mine, theirs, theirs_version } => {
                self.conflict(task, mine, theirs, theirs_version, cx)
            }
            Overlay::Invite => self.invite.clone()?.into_any_element(),
            Overlay::InviteReady { link } => people::invite_ready(link, cx),
            Overlay::ResetReady { user, link } => {
                let name = self.ui.read(cx).store.shown().map(|s| people::name_of(s, user)).unwrap_or_default();
                people::reset_ready(name, link, cx)
            }
            Overlay::NewChannel => self.new_channel.clone()?.into_any_element(),
            Overlay::EditChannel(_) => self.edit_channel.clone()?.into_any_element(),
            Overlay::NewDm => {
                let snap = self.ui.read(cx).store.shown()?.clone();
                chat_sheets::new_dm(&snap, cx)
            }
            Overlay::ChannelMembers(id) => {
                let ui = self.ui.read(cx);
                let writable = ui.store.writable();
                let snap = ui.store.shown()?.clone();
                chat_sheets::channel_members(&snap, id, writable, cx)
            }
            Overlay::History(doc) => {
                let ui = self.ui.read(cx);
                let writable = ui.store.writable();
                let revisions = ui.revisions(doc).map(|r| r.to_vec());
                let snap = ui.store.shown()?.clone();
                docs::history(&snap, revisions, writable, doc, cx)
            }
            Overlay::DocConflict { mine, theirs, by, .. } => {
                let snap = self.ui.read(cx).store.shown().cloned();
                docs::conflict(snap.as_ref(), &mine, &theirs, by, cx)
            }
            Overlay::DocUnsaved { mine, why, .. } => docs::unsaved(mine, why, cx),
            Overlay::MoveDoc(doc) => {
                let snap = self.ui.read(cx).store.shown()?.clone();
                docs::move_page(&snap, doc, cx)
            }
            Overlay::ProjectSettings(_) => self.project_settings.clone()?.into_any_element(),
            // Under the project's icon, drawn by its header; beside the sidebar when the page isn't
            // in view.
            Overlay::ProjectIcon(id) => {
                let in_header = matches!(self.ui.read(cx).view(), View::Project { id: shown, .. } if shown == id);
                let picker = self.icon_picker.as_ref().map(|(_, p)| p.clone())?;
                return Some(popover_catcher((!in_header).then(|| icon_popover(picker)), cx));
            }
            Overlay::Theme(_) => {
                let editor = self.theme_editor.clone()?.into_any_element();
                return Some(popover_catcher(Some(editor), cx));
            }
            Overlay::ManageProjects => {
                let ui = self.ui.read(cx);
                let writable = ui.store.writable();
                let snap = ui.store.shown()?.clone();
                manage_projects::sheet(&snap, self.reorder, writable, cx)
            }
            Overlay::DeleteProject { id, from_manage } => {
                let ui = self.ui.read(cx);
                let writable = ui.store.writable();
                let snap = ui.store.shown()?.clone();
                manage_projects::delete_dialog(&snap, id, from_manage, writable, cx)
            }
            Overlay::Import => {
                let ui = self.ui.read(cx);
                let writable = ui.store.writable();
                let workspace = ui.store.shown()?.workspace.name.clone();
                let state = ui.import.clone()?;
                import::sheet(&state, &workspace, writable, cx)
            }
            Overlay::NewToken => self.new_token.clone()?.into_any_element(),
            Overlay::TokenReady { name, secret, scope, expires_at } => {
                let server = self.ui.read(cx).server.clone();
                tokens::ready(name, secret.0, scope, expires_at, &server, tokens::ob_place(), cx)
            }
            Overlay::Leaving => {
                let leaving = self.ui.read(cx).leaving.clone()?;
                leaving::sheet(&leaving, cx)
            }
        };
        // The scrim takes every click outside the sheet: nothing under it is clicked as well.
        let scrim = div()
            .id("scrim")
            .test_support()
            .occlude()
            .absolute()
            .inset_0()
            .bg(gpui_kit::hsla(0., 0., 0., 0.28))
            .flex()
            .justify_center()
            .pt(px(60.))
            .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)))
            .child(div().id("overlay").on_click(|_, _, cx| cx.stop_propagation()).child(body));
        Some(scrim.into_any_element())
    }

    fn conflict(
        &mut self,
        task: Uuid,
        mine: String,
        theirs: String,
        version: i64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let keep_both = format!("{theirs}\n\n{mine}");
        let snap = self.ui.read(cx).store.shown().cloned();
        let box_ = |text: &str| {
            let view = match &snap {
                Some(snap) => markdown_view_in(text, &Reader(snap)),
                None => markdown_view(text),
            };
            div().p_3().rounded(px(8.)).bg(style::panel()).border_1().border_color(style::line()).child(view)
        };
        sheet_frame(560.)
            .child(style::heading("Your save conflicted"))
            .child(style::note(
                "Someone saved these notes while your change was on its way. Nothing you typed is dropped: both texts are kept so you can merge them.",
            ))
            .child(style::note("Saved (current)"))
            .child(box_(&theirs))
            .child(style::note("Your text"))
            .child(box_(&mine))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("conflict-theirs", "Keep theirs", Look::Plain, true).on_click(cx.listener(
                        move |this, _, _, cx| this.open(Overlay::Task(task), cx),
                    )))
                    .child(button("conflict-both", "Keep both, mine below theirs", Look::Primary, true).on_click(
                        cx.listener(move |this, _, _, cx| {
                            let patch = ob_client::ops::TaskPatch {
                                notes: Some(keep_both.clone()),
                                notes_version: Some(version),
                                ..Default::default()
                            };
                            this.change(Op::UpdateTask { id: task, patch }, cx);
                            this.open(Overlay::Task(task), cx);
                        }),
                    )),
            )
            .into_any_element()
    }

    fn banner(&self, cx: &App) -> Option<AnyElement> {
        let ui = self.ui.read(cx);
        let text = match ui.store.conn() {
            Conn::Live => return None,
            Conn::Connecting if ui.store.shown().is_none() => "Loading…".to_string(),
            Conn::Connecting => {
                "Reconnecting… Showing what you saw last; nothing can be changed until the connection is back."
                    .to_string()
            }
            Conn::Offline { retry_in_secs, .. } => format!(
                "Disconnected. Showing what you saw last; nothing can be changed until the connection is back. Retrying in {retry_in_secs} s."
            ),
            Conn::SignedOut => {
                "You were signed out (your session ended or your account was deactivated). Sign in again to continue."
                    .to_string()
            }
        };
        Some(
            div()
                .id("banner")
                .test_support()
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .py_2()
                .bg(style::banner().0)
                .text_color(style::banner().1)
                .text_size(px(13.))
                .child(text)
                .into_any_element(),
        )
    }

    fn toasts(&self, cx: &mut Context<Self>) -> AnyElement {
        let toasts = self.ui.read(cx).toasts().to_vec();
        // As wide as the widest toast, at most 420; a longer one wraps onto more lines.
        div()
            .absolute()
            .bottom(px(16.))
            .right(px(16.))
            .max_w(px(420.))
            .flex()
            .flex_col()
            .gap_2()
            .children(toasts.into_iter().map(|t| {
                let id = t.id;
                div()
                    .id(gpui_kit::ElementId::Name(format!("toast-{id}").into()))
                    .test_support()
                    .p_3()
                    .rounded(px(8.))
                    .bg(style::ink())
                    .text_color(style::bg())
                    .text_size(px(13.))
                    .cursor_pointer()
                    .child(wrapped(t.text))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.ui.update(cx, |ui, cx| {
                            ui.dismiss(id);
                            cx.notify();
                        })
                    }))
            }))
            .into_any_element()
    }
}

/// What a popover opens over: nothing dimmed, and a click outside it closes it. `body` sits
/// beside the sidebar.
fn popover_catcher(body: Option<AnyElement>, cx: &mut Context<Shell>) -> AnyElement {
    div()
        .id("scrim")
        .test_support()
        .occlude()
        .absolute()
        .inset_0()
        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx)))
        .when_some(body, |d, body| {
            d.child(
                div()
                    .id("overlay")
                    .absolute()
                    .left(px(sidebar::WIDTH + 8.))
                    .top(px(56.))
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(body),
            )
        })
        .into_any_element()
}

/// Change Icon's picker in its popover.
pub fn icon_popover(picker: Entity<IconPicker>) -> AnyElement {
    div()
        .id("icon-popover")
        .test_support()
        .occlude()
        .rounded(px(12.))
        .bg(style::bg())
        .border_1()
        .border_color(style::line())
        .shadow_lg()
        .child(picker)
        .into_any_element()
}

/// The frame of a sheet over the window.
pub fn sheet_frame(width: f32) -> gpui_kit::Div {
    div()
        .w(px(width))
        .max_h(px(720.))
        .flex()
        .flex_col()
        .gap_3()
        .p_5()
        .rounded(px(12.))
        .bg(style::bg())
        .border_1()
        .border_color(style::line())
        .shadow_lg()
        .text_color(style::ink())
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Light or dark and the accent follow Settings (and the system, for System).
        let settings = self.ui.read(cx).settings.clone();
        style::apply_look(&settings, window, cx);
        // Shortcuts reach the shell through focus. It takes the keys when it first shows (the
        // sign-in field that had them is gone), when nothing has them, and when they are on what
        // holds the shell; an overlay opened now focuses its field after this. A field focused a
        // moment ago that isn't drawn yet (a message being edited) keeps them.
        let first = !self.watching_activation;
        let held_above = self.focus.within_focused(window, cx) && !self.focus.is_focused(window);
        if first || window.focused(cx).is_none() || held_above {
            window.focus(&self.focus, cx);
        }
        if first {
            self.watching_activation = true;
            // A focused field that goes away (its view left, its dialog closed) hands the keys
            // back to the shell.
            cx.on_focus_lost(window, |this, window, cx| window.focus(&this.focus, cx)).detach();
            // System appearance follows the computer's light or dark switch while the app runs.
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()).detach();
            // What the window shows counts as read only while it is the active window.
            cx.observe_window_activation(window, |this, window, cx| {
                let active = window.is_window_active();
                this.ui.update(cx, |ui, cx| {
                    ui.inactive = !active;
                    ui.mark_read(Utc::now());
                    cx.notify();
                });
            })
            .detach();
        }
        self.sync_overlay(window, cx);
        self.sync_content(window, cx);
        let overlay = self.render_overlay(cx);
        let banner = self.banner(cx);
        let toasts = self.toasts(cx);
        let loaded = self.ui.read(cx).store.shown().is_some();
        let main: AnyElement = if loaded {
            let view = self.ui.read(cx).view();
            match view {
                View::Project { id, tab } => project::view(self, id, tab, window, cx),
                View::Members => people::members(self, cx),
                View::Invites => people::invites(self, cx),
                View::Audit => people::audit(self, cx),
                View::Account => people::account(self, window, cx),
                View::Settings => settings::view(self, cx),
                View::Channel(_) => match self.chat.clone() {
                    Some(pane) => pane.into_any_element(),
                    None => div().into_any_element(),
                },
                View::Doc(_) => match self.page.clone() {
                    Some(pane) => pane.into_any_element(),
                    None => div().into_any_element(),
                },
                other => content::view(self, other, cx),
            }
        } else {
            div().p_5().child(style::note("Loading the workspace…")).into_any_element()
        };
        // The open project's theme tints the sidebar, and with "Sidebar and window" the window too
        // (Settings > Project themes). A light or dark theme draws the sidebar light or dark.
        let (tint, themes) = {
            let ui = self.ui.read(cx);
            let tint = ui.tinting_project().map(|p| look::Tint::of(p, &ui.theme_of(p)));
            (tint, ui.settings.project_themes)
        };
        let app_dark = style::is_dark();
        let side_tint = tint.clone().filter(|_| themes != ProjectThemes::Off);
        let wash = tint.filter(|_| themes == ProjectThemes::Window).map(|t| look::layers(&t, true, app_dark));
        let side_dark = side_tint.as_ref().map_or(app_dark, |t| t.sidebar_dark(app_dark));
        let side: AnyElement = if loaded {
            style::with_side(side_dark, side_tint.is_some(), || {
                let backdrop = side_tint.map(|t| look::layers(&t, false, side_dark));
                sidebar::view(self, backdrop, cx)
            })
        } else {
            div().w(px(sidebar::WIDTH)).bg(style::side()).into_any_element()
        };
        div()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .flex()
            .bg(style::bg())
            .text_color(style::ink())
            .font_family(crate::text::fonts::FAMILY)
            .text_size(px(14.))
            .on_action(cx.listener(|this, _: &OpenPalette, _, cx| {
                this.dropdown = None;
                this.ui.update(cx, |ui, cx| {
                    ui.overlays.toggle(Overlay::Palette);
                    cx.notify();
                });
            }))
            .on_action(cx.listener(|this, _: &NewTask, _, cx| this.new_task(None, cx)))
            .on_action(cx.listener(|this, _: &NewProject, _, cx| this.new_project(cx)))
            .on_action(cx.listener(|this, _: &NewPage, _, cx| this.new_page_here(cx)))
            .on_action(cx.listener(|this, _: &GoHome, _, cx| this.go(View::Home, cx)))
            .on_action(cx.listener(|this, _: &GoAssigned, _, cx| this.go(View::Assigned, cx)))
            .on_action(cx.listener(|this, _: &GoPinned, _, cx| this.go(View::Pinned, cx)))
            .on_action(cx.listener(|this, _: &ShowBoard, _, cx| this.show_tab(Tab::Board, cx)))
            .on_action(cx.listener(|this, _: &ShowOverview, _, cx| this.show_tab(Tab::Overview, cx)))
            .on_action(cx.listener(|this, _: &ShowDocs, _, cx| this.show_tab(Tab::Docs, cx)))
            .on_action(cx.listener(|this, _: &ShowArchive, _, cx| this.show_tab(Tab::Archive, cx)))
            .on_action(cx.listener(|this, _: &ShowLabels, _, cx| this.show_tab(Tab::LabelsAndModules, cx)))
            .on_action(cx.listener(|this, _: &ShowAccess, _, cx| this.show_tab(Tab::Access, cx)))
            .on_action(cx.listener(|this, _: &InvitePeople, _, cx| this.invite_people(cx)))
            .on_action(cx.listener(|this, _: &GoMembers, _, cx| this.go_staff(View::Members, cx)))
            .on_action(cx.listener(|this, _: &GoInvites, _, cx| this.go_staff(View::Invites, cx)))
            .on_action(cx.listener(|this, _: &GoAudit, _, cx| this.go_staff(View::Audit, cx)))
            .on_action(cx.listener(|this, _: &ShowAccount, _, cx| this.go(View::Account, cx)))
            .on_action(cx.listener(|this, _: &NewApiToken, _, cx| this.new_api_token(cx)))
            .on_action(cx.listener(|this, _: &ShowSettings, _, cx| this.go(View::Settings, cx)))
            .on_action(cx.listener(|this, _: &ToggleLayout, _, cx| this.toggle_layout(cx)))
            .on_action(
                cx.listener(|this, _: &ShowProjectSettings, _, cx| this.on_menu_project(Self::project_settings_of, cx)),
            )
            .on_action(cx.listener(|this, _: &ChangeIcon, _, cx| this.on_menu_project(Self::change_icon_of, cx)))
            .on_action(cx.listener(|this, _: &EditTheme, _, cx| this.on_menu_project(Self::edit_theme_of, cx)))
            .on_action(cx.listener(|this, _: &ManageProjects, _, cx| this.manage_projects(cx)))
            .on_action(
                cx.listener(|this, _: &ArchiveProject, _, cx| this.on_menu_project(Self::toggle_project_archived, cx)),
            )
            .on_action(cx.listener(|this, _: &DeleteProject, _, cx| {
                this.on_menu_project(|sh, id, cx| sh.ask_delete_project(id, false, cx), cx)
            }))
            .on_action(cx.listener(|this, _: &ImportFile, _, cx| this.import_file(cx)))
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| match this.current_task(cx) {
                Some(t) => this.toggle_pin(t, cx),
                None => this.toast("Open a work item to pin it.", cx),
            }))
            .on_action(cx.listener(|this, _: &ArchiveTask, _, cx| match this.current_task(cx) {
                Some(t) => this.toggle_archived(t, cx),
                None => this.toast("Open a work item to archive it.", cx),
            }))
            .on_action(cx.listener(|this, _: &NewChannel, _, cx| this.new_channel(cx)))
            .on_action(cx.listener(|this, _: &NewDirectMessage, _, cx| this.open(Overlay::NewDm, cx)))
            .on_action(cx.listener(|this, _: &ShowChannelMembers, _, cx| this.channel_members(cx)))
            .on_action(cx.listener(|this, _: &EditChannel, _, cx| this.edit_channel(cx)))
            .on_action(cx.listener(|this, _: &EditOrViewPage, _, cx| this.edit_or_view_page(cx)))
            .on_action(cx.listener(|this, _: &PageHistory, _, cx| this.page_history(cx)))
            .on_action(cx.listener(|this, _: &MovePage, _, cx| this.move_page(cx)))
            .on_action(cx.listener(|this, _: &ArchivePage, _, cx| this.archive_page(cx)))
            .on_action(cx.listener(|this, _: &CloseOverlay, window, cx| this.close_overlay(window, cx)))
            .on_action(cx.listener(|this, _: &SignOut, window, cx| this.sign_out(window, cx)))
            // Quit saves first; on the sign-in screen, where there's nothing to save, the app's
            // own handler quits at once.
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                this.leave(Leave::Quit, window, cx);
            }))
            .child(side)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .relative()
                    .flex()
                    .flex_col()
                    .when_some(wash, |d, w| d.child(w))
                    .when_some(banner, |d, b| d.child(b))
                    .child(div().flex_1().min_h(px(0.)).child(main)),
            )
            .when_some(overlay, |d, o| d.child(o))
            .child(toasts)
    }
}

/// The signed-in person's level in the project, and whether the window can change things now.
pub fn can_edit(snap: &Snapshot, project: Uuid, writable: bool) -> bool {
    writable && query::level(snap, project) >= Level::Edit
}
