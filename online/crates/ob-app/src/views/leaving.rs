//! Quit, Sign Out and closing the window wait for the last changes to reach the server: "Saving…"
//! while they go, and "Quit anyway?" (or "Sign out anyway?", "Close anyway?") when they can't,
//! saying why, before anything is lost.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder as _, px,
};

use super::shell::{Shell, sheet_frame};
use super::style::{Look, button};
use crate::state::ui::{Leaving, SAVE_WAIT, Stuck};
use crate::text::wrapped;

/// What the sheet says: its title and its text.
pub fn words(leaving: &Leaving) -> (String, String) {
    let why = leaving.why;
    match &leaving.stuck {
        None => ("Saving…".into(), why.once_saved().into()),
        Some(Stuck::Offline) => (
            why.question().into(),
            format!(
                "You're offline, so your last changes haven't reached the server. Stay, and they are saved \
                 when the connection is back. {}, and they are lost.",
                why.now()
            ),
        ),
        Some(Stuck::Slow) => (
            why.question().into(),
            format!(
                "The server hasn't confirmed your last changes in {} seconds. {}, and they may be lost.",
                SAVE_WAIT.num_seconds(),
                why.now()
            ),
        ),
        Some(Stuck::Refused(reasons)) => {
            let what = if reasons.len() == 1 { "A change wasn't saved" } else { "Some changes weren't saved" };
            (why.question().into(), format!("{what}: {}", reasons.join(" ")))
        }
    }
}

pub fn sheet(leaving: &Leaving, cx: &mut Context<Shell>) -> AnyElement {
    let asking = leaving.stuck.is_some();
    let anyway = leaving.why.anyway();
    let (title, text) = words(leaving);
    sheet_frame(460.)
        .id("leaving-sheet")
        .test_support()
        .child(div().text_size(px(16.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(title))
        .child(div().text_size(px(13.)).child(wrapped(text)))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    button("leave-cancel", if asking { "Stay" } else { "Cancel" }, Look::Plain, true)
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                )
                .when(asking, |d| {
                    d.child(button("leave-anyway", anyway, Look::Danger, true).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.ui.update(cx, |ui, cx| {
                                ui.leave_anyway();
                                cx.notify();
                            })
                        },
                    )))
                }),
        )
        .into_any_element()
}
