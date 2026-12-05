//! Connects the window's state to a live session: the session's updates are applied on the UI
//! thread inside a GPUI update, and the state's commands go back to the session. A ticker lets
//! time pass (toasts go, unanswered changes expire).
use std::time::Duration;

use chrono::Utc;
use gpui_kit::{App, Entity};
use ob_client::session::{self, Link};
use ob_sdk::Client;
use uuid::Uuid;

use super::runtime;
use crate::state::ui::Ui;

/// Starts the live session for workspace `ws` and feeds it into `ui`.
pub fn start(ui: &Entity<Ui>, client: Client, ws: Uuid, cx: &mut App) {
    let link = session::start(&runtime::handle(cx), client, ws);
    attach(ui, link, cx);
}

/// Feeds `link`'s updates into `ui` and sends `ui`'s commands to it, until either side goes.
pub fn attach(ui: &Entity<Ui>, link: Link, cx: &mut App) {
    let Link { cmds, mut updates } = link;
    ui.update(cx, |ui, _| ui.attach(cmds));
    let weak = ui.downgrade();
    cx.spawn(async move |cx| {
        while let Some(update) = updates.recv().await {
            let applied = weak.update(cx, |ui, cx| {
                ui.receive(update, Utc::now());
                cx.notify();
            });
            if applied.is_err() {
                break;
            }
        }
    })
    .detach();
    let weak = ui.downgrade();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let ticked = weak.update(cx, |ui, cx| {
                // Toasts going, changes dropped, typing that stopped, a channel read.
                let before = (ui.toasts().len(), ui.store.pending_count(), ui.store.revision);
                ui.tick(Utc::now());
                if before != (ui.toasts().len(), ui.store.pending_count(), ui.store.revision) {
                    cx.notify();
                }
            });
            if ticked.is_err() {
                break;
            }
        }
    })
    .detach();
}
