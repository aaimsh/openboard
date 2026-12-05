//! The window's state: the client store, where the window is, what is open over it, the
//! board filters and the toasts. No GPUI here, so its rules are tested as plain functions; the
//! views hold it in an entity and re-render when it changes.
use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ob_client::ops::Op;
use ob_client::query::Filter;
use ob_client::store::{Cmd, Notice, Store, Update};
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

use super::nav::View;
use super::overlay::{Overlay, Overlays};

/// How long a toast stays.
pub const TOAST_FOR: Duration = Duration::seconds(5);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: u64,
    pub text: String,
    pub at: DateTime<Utc>,
}

#[derive(Default)]
pub struct Ui {
    pub store: Store,
    cmds: Option<UnboundedSender<Cmd>>,
    view: View,
    pub overlays: Overlays,
    filters: HashMap<Uuid, Filter>,
    toasts: Vec<Toast>,
    next_toast: u64,
    /// Today in the person's time zone (Home's "overdue" and "this week").
    pub today: Option<NaiveDate>,
}

impl Ui {
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the store's commands go (the live session, or a test's channel).
    pub fn attach(&mut self, cmds: UnboundedSender<Cmd>) {
        self.cmds = Some(cmds);
    }

    fn send(&self, cmd: Cmd) {
        if let Some(tx) = &self.cmds {
            let _ = tx.send(cmd);
        }
    }

    pub fn receive(&mut self, update: Update, now: DateTime<Utc>) {
        for cmd in self.store.receive(update, now) {
            self.send(cmd);
        }
        for notice in self.store.take_notices() {
            match notice {
                Notice::Refused { message } => self.toast(message, now),
                Notice::NotesConflict { task, mine, theirs, theirs_version } => {
                    self.overlays.open(Overlay::NotesConflict { task, mine, theirs, theirs_version })
                }
            }
        }
    }

    /// Makes a change: shown at once and sent, or refused here with a toast. Returns whether it
    /// was sent.
    pub fn change(&mut self, op: Op, now: DateTime<Utc>) -> bool {
        match self.store.begin(op, now) {
            Ok(cmd) => {
                self.send(cmd);
                true
            }
            Err(refusal) => {
                self.toast(refusal.message().to_string(), now);
                false
            }
        }
    }

    /// The view to show, resolved against what the person can see.
    pub fn view(&self) -> View {
        match self.store.shown() {
            Some(s) => self.view.resolve(s),
            None => self.view,
        }
    }

    /// Goes to `view`, closing whatever was open over the window.
    pub fn go(&mut self, view: View) {
        self.view = view;
        self.overlays.close();
    }

    pub fn filter(&self, project: Uuid) -> Filter {
        self.filters.get(&project).cloned().unwrap_or_default()
    }

    pub fn set_filter(&mut self, project: Uuid, filter: Filter) {
        self.filters.insert(project, filter);
    }

    pub fn toast(&mut self, text: String, now: DateTime<Utc>) {
        self.next_toast += 1;
        self.toasts.push(Toast { id: self.next_toast, text, at: now });
        // At most four at once, newest last.
        let excess = self.toasts.len().saturating_sub(4);
        self.toasts.drain(..excess);
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    pub fn dismiss(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
    }

    /// Time passes: old toasts go, and accepted changes whose event never came are dropped.
    pub fn tick(&mut self, now: DateTime<Utc>) {
        self.toasts.retain(|t| now - t.at < TOAST_FOR);
        self.store.tick(now);
    }
}
