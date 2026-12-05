//! Import (File > Import…, ⌘O; the owner and admins): an OpenBoard export file, merged into the
//! workspace or replacing every project in it (asked twice, as the Mac app asks once), with who
//! sees the projects it makes. Then what came in. Every window reloads (`import.done`).
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder as _, px,
};
use ob_client::calls::ImportMode;
use ob_shared::model::Visibility;

use super::shell::{Shell, sheet_frame};
use super::style::{self, Look, button, radio};
use crate::state::ui::{Import, ImportStep};
use crate::text::{label, wrapped};

fn title(text: String) -> impl IntoElement {
    div().text_size(px(16.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(label(text))
}

fn text(s: &'static str) -> impl IntoElement {
    div().text_size(px(13.)).child(s)
}

pub fn sheet(import: &Import, workspace: &str, writable: bool, cx: &mut Context<Shell>) -> AnyElement {
    let frame = sheet_frame(500.).id("import").test_support();
    let body = match &import.step {
        ImportStep::Choose | ImportStep::Sending => {
            let sending = import.step == ImportStep::Sending;
            let open = import.visibility == Visibility::Open;
            let choice = |id: &'static str, text: &'static str, v: Visibility, on: bool, cx: &mut Context<Shell>| {
                radio(id, text, on, !sending).on_click(cx.listener(move |this, _, _, cx| {
                    this.ui.update(cx, |ui, cx| {
                        if let Some(i) = ui.import.as_mut().filter(|i| i.step == ImportStep::Choose) {
                            i.visibility = v;
                        }
                        cx.notify();
                    })
                }))
            };
            frame
                .child(title(format!("Import “{}”?", import.name)))
                .child(text(
                    "Merge adds the file's projects and work items to this workspace, and updates the ones an earlier import of this file brought in. Replace All deletes every project in the workspace first.",
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(style::note("New projects are"))
                        .child(choice("import-open", "Open: every member", Visibility::Open, open, cx))
                        .child(choice("import-private", "Private: only people you add", Visibility::Private, !open, cx)),
                )
                .when_some(import.error.clone(), |d, e| {
                    d.child(
                        div()
                            .id("import-error")
                            .test_support()
                            .text_size(px(13.))
                            .text_color(style::red())
                            .child(wrapped(e)),
                    )
                })
                .child(if sending {
                    div()
                        .id("import-working")
                        .test_support()
                        .flex()
                        .justify_end()
                        .child(style::note("Importing… Every window reloads when it is done."))
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            button("import-cancel", "Cancel", Look::Ghost, true)
                                .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                        )
                        .child(button("import-replace", "Replace All…", Look::Danger, writable).on_click(
                            cx.listener(|this, _, _, cx| this.import_step(ImportStep::ConfirmReplace, cx)),
                        ))
                        .child(
                            button("import-merge", "Merge", Look::Primary, writable)
                                .on_click(cx.listener(|this, _, _, cx| this.send_import(ImportMode::Merge, cx))),
                        )
                        .into_any_element()
                })
        }
        ImportStep::ConfirmReplace => frame
            .child(title(format!("Replace every project in {workspace}?")))
            .child(div().id("import-replace-note").test_support().child(text(
                "Replace All deletes every project in the workspace, with its work items, pages and channel, for everyone, and then imports the file. You can't undo this.",
            )))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("import-replace-back", "Go Back", Look::Ghost, true)
                            .on_click(cx.listener(|this, _, _, cx| this.import_step(ImportStep::Choose, cx))),
                    )
                    .child(
                        button("import-replace-confirm", "Delete All and Import", Look::Danger, writable)
                            .on_click(cx.listener(|this, _, _, cx| this.send_import(ImportMode::Replace, cx))),
                    ),
            ),
        ImportStep::Done(summary) => frame
            .child(title("Import complete".into()))
            .child(div().id("import-summary").test_support().text_size(px(13.)).child(wrapped(summary.clone())))
            .child(style::note("Every window in the workspace reloads to show it."))
            .child(
                div().flex().justify_end().child(
                    button("import-done", "Done", Look::Primary, true)
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                ),
            ),
    };
    body.into_any_element()
}
