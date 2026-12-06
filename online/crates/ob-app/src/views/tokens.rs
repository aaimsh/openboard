//! API tokens, on the Account screen: the person's tokens in this workspace, the New API Token
//! dialog (a name, what it may do, when it expires) and the sheet that shows a new token once, with
//! how to sign `ob` in with it and where this app's `ob` is.
use std::path::PathBuf;
use std::sync::OnceLock;

use chrono::{DateTime, Utc};
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AnyElement, AppContext, ClipboardItem, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_client::calls::Call;
use ob_client::place::{self, System};
use ob_shared::model::TokenScope;
use ob_shared::records::ApiTokenRecord;
use ob_shared::rules::tokens::{DEFAULT_TOKEN_DAYS, token_name};

use super::shell::{Shell, sheet_frame};
use super::style::{self, Col, Look, button, cell, table_head, table_row};
use crate::state::ui::Ui;
use crate::text::{field, label, link_text, wrapped};

/// How long a new token lasts: the choices, the default (90 days) second.
pub const EXPIRES: [(Option<i64>, &str); 4] =
    [(Some(30), "30 days"), (Some(DEFAULT_TOKEN_DAYS), "90 days"), (Some(365), "a year"), (None, "never")];

/// What the dialog holds besides the name: plain state, so its rule is tested alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenForm {
    pub scope: TokenScope,
    /// `None`: never expires.
    pub expires_in_days: Option<i64>,
}

impl Default for TokenForm {
    /// Read and change, for 90 days: what an agent doing work needs, for a while.
    fn default() -> Self {
        Self { scope: TokenScope::Write, expires_in_days: Some(DEFAULT_TOKEN_DAYS) }
    }
}

impl TokenForm {
    /// The token as the server gets it, or why it can't be asked for (the server's own rule for
    /// a name).
    pub fn request(&self, name: &str) -> Result<Call, String> {
        let name = token_name(name).map_err(|e| e.message)?;
        Ok(Call::MakeApiToken { name, scope: self.scope, expires_in_days: self.expires_in_days })
    }
}

pub struct NewTokenSheet {
    shell: Entity<Shell>,
    ui: Entity<Ui>,
    pub name: Entity<InputState>,
    pub form: TokenForm,
}

impl NewTokenSheet {
    pub fn new(shell: Entity<Shell>, ui: Entity<Ui>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&ui, |_, _, cx| cx.notify()).detach();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Claude on my laptop"));
        cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.create(window, cx);
            }
        })
        .detach();
        Self { shell, ui, name, form: TokenForm::default() }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut gpui_kit::App) {
        self.name.update(cx, |s, cx| s.focus(window, cx));
    }

    /// Asks the server for the token; a name it would refuse is refused here, and the field gets
    /// the keys back.
    pub fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ui.read(cx).calling(|c| matches!(c, Call::MakeApiToken { .. })) {
            return;
        }
        let request = self.form.request(&self.name.read(cx).value());
        let refused = request.is_err();
        self.ui.update(cx, |ui, cx| {
            match request {
                Ok(call) => {
                    ui.token_error = None;
                    ui.call(call);
                }
                Err(why) => ui.token_error = Some(why),
            }
            cx.notify();
        });
        if refused {
            self.focus(window, cx);
        }
    }
}

fn caption(text: &'static str) -> gpui_kit::Div {
    div().mt_1().text_size(px(12.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).text_color(style::mute()).child(text)
}

impl Render for NewTokenSheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = self.ui.read(cx);
        let creating = ui.calling(|c| matches!(c, Call::MakeApiToken { .. }));
        let error = ui.token_error.clone();
        let form = self.form.clone();
        let scopes = [
            (TokenScope::Write, "Read and change: works on what you can change, as you"),
            (TokenScope::Read, "Read only: never changes anything"),
        ]
        .into_iter()
        .map(|(scope, text)| {
            style::radio(
                ElementId::Name(format!("token-scope-{}", scope.as_str()).into()),
                text,
                form.scope == scope,
                true,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.form.scope = scope;
                cx.notify();
            }))
        });
        let expiries = EXPIRES.iter().map(|(days, text)| {
            let days = *days;
            let key = days.map_or_else(|| "never".to_string(), |d| d.to_string());
            button(
                ElementId::Name(format!("token-expires-{key}").into()),
                *text,
                if form.expires_in_days == days { Look::Primary } else { Look::Plain },
                true,
            )
            .h(px(24.))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.form.expires_in_days = days;
                cx.notify();
            }))
        });
        sheet_frame(540.)
            .id("token-sheet")
            .test_support()
            .child(style::heading("New API Token").text_size(px(16.)))
            .child(style::note(
                "For an agent or a script that works as you through ob, the command that comes with \
                 OpenBoard Online. It sees and changes what you can, in this workspace only.",
            ))
            .child(caption("Name"))
            .child(field(&self.name))
            .child(caption("What it may do"))
            .child(div().flex().flex_col().gap_1().children(scopes))
            .child(caption("Expires in"))
            .child(div().flex().items_center().gap_2().children(expiries))
            .when_some(error, |d, e| {
                d.child(
                    div().id("token-error").test_support().text_size(px(12.)).text_color(style::red()).child(label(e)),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button("token-cancel", "Cancel", Look::Plain, true).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.shell.update(cx, |sh, cx| sh.close_overlay(window, cx));
                        },
                    )))
                    .child(
                        button(
                            "token-create",
                            if creating { "Creating…" } else { "Create Token" },
                            Look::Primary,
                            !creating,
                        )
                        .when(!creating, |b| b.on_click(cx.listener(|this, _, window, cx| this.create(window, cx)))),
                    ),
            )
    }
}

// --- Where this app's `ob` is ---

/// This app's `ob`: how to type it in a terminal, and where it is (`None` when it isn't beside
/// the app, as in a test run).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObPlace {
    pub word: String,
    pub path: Option<PathBuf>,
}

/// Where this app's `ob` is, found once.
pub fn ob_place() -> &'static ObPlace {
    static PLACE: OnceLock<ObPlace> = OnceLock::new();
    PLACE.get_or_init(|| {
        let system = System::this();
        let path = std::env::current_exe().ok().map(|exe| place::ob_beside(&exe, system)).filter(|path| path.is_file());
        let word = match &path {
            Some(path) => place::ob_word(path, std::env::var_os("PATH").as_deref(), system),
            None => "ob".into(),
        };
        ObPlace { word, path }
    })
}

/// The lines that sign `ob` in to `server` and add it to Claude Code (any MCP client takes the
/// same command). The token isn't in them: `ob login` asks for it.
pub fn commands(ob: &str, server: &str) -> String {
    format!("{ob} login {server}\nclaude mcp add openboard-online -- {ob} mcp")
}

/// A token's end, to follow "as you, in this workspace,": "until Mar 6", "and never expires".
fn expiry_words(expires_at: Option<DateTime<Utc>>) -> String {
    match expires_at {
        Some(at) => format!("until {}", style::short_date(at.with_timezone(&chrono::Local).date_naive())),
        None => "and never expires".into(),
    }
}

/// A new token, shown once, with how to use it.
pub fn ready(
    name: String,
    secret: String,
    scope: TokenScope,
    expires_at: Option<DateTime<Utc>>,
    server: &str,
    ob: &ObPlace,
    cx: &mut Context<Shell>,
) -> AnyElement {
    let can = match scope {
        TokenScope::Write => "It reads and changes what you can",
        TokenScope::Read => "It only reads what you can see",
    };
    let lines = commands(&ob.word, server);
    let copied_lines = lines.clone();
    let copied_secret = secret.clone();
    let where_ob = match &ob.path {
        Some(path) => format!("ob is at {}.", path.display()),
        None => "ob comes with OpenBoard Online; on another computer, use the ob from its download.".into(),
    };
    let powershell = ob.word.starts_with('"');
    let mono_box = |id: &'static str| {
        div()
            .id(id)
            .test_support()
            .p_3()
            .rounded(px(8.))
            .bg(style::panel())
            .border_1()
            .border_color(style::line())
            .text_size(px(13.))
            .flex()
            .flex_col()
            .gap_1()
    };
    let copy = |id: &'static str, text: &'static str, look: Look, value: String| {
        button(id, text, look, true).on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
            this.ui.update(cx, |ui, cx| {
                ui.toast("Copied.".into(), Utc::now());
                cx.notify();
            });
        }))
    };
    sheet_frame(600.)
        .id("token-ready")
        .test_support()
        .child(
            div()
                .text_size(px(16.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(label(format!("“{name}” is ready"))),
        )
        .child(div().text_size(px(13.)).child(wrapped(format!(
            "Copy the token now: this is the only time it is shown. {can}, as you, in this workspace, {}.",
            expiry_words(expires_at)
        ))))
        .child(mono_box("token-secret").child(link_text(secret)))
        .child(div().text_size(px(13.)).child(wrapped(
            "On the computer the agent runs on, sign ob in and paste the token when it asks. Then add ob to \
             Claude Code, or any MCP client, with the second line:",
        )))
        .child(mono_box("token-commands").children(lines.lines().map(|l| link_text(l.to_string()))))
        .child(div().id("token-where").test_support().text_size(px(12.)).text_color(style::mute()).child(wrapped(
            if powershell { format!("{where_ob} In PowerShell, put & before a quoted path.") } else { where_ob },
        )))
        .child(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(copy("token-copy-commands", "Copy Commands", Look::Plain, copied_lines))
                .child(
                    button("token-done", "Done", Look::Plain, true)
                        .on_click(cx.listener(|this, _, window, cx| this.close_overlay(window, cx))),
                )
                .child(copy("token-copy", "Copy Token", Look::Primary, copied_secret)),
        )
        .into_any_element()
}

// --- The Account screen's list ---

/// The API Tokens section: what tokens are for, the button for a new one, and the person's
/// tokens with when each was made, last used and expires, and Revoke.
pub fn section(
    tokens: Option<Vec<ApiTokenRecord>>,
    writable: bool,
    revoking: &dyn Fn(uuid::Uuid) -> bool,
    now: DateTime<Utc>,
    cx: &mut Context<Shell>,
) -> Vec<AnyElement> {
    // The name gets the room; what the token may do and when it was made go under it.
    let cols = [
        (Col::Grow(160.), "Token"),
        (Col::Fixed(84.), "Last used"),
        (Col::Fixed(112.), "Expires"),
        (Col::Fixed(84.), ""),
    ];
    let date = |at: DateTime<Utc>| style::short_date(at.with_timezone(&chrono::Local).date_naive());
    let mut out: Vec<AnyElement> = vec![
        div()
            .mt_4()
            .flex()
            .items_center()
            .justify_between()
            .child(style::heading("API Tokens"))
            .child(
                button("token-new", "New API Token…", Look::Plain, writable)
                    .when(writable, |b| b.on_click(cx.listener(|this, _, _, cx| this.new_api_token(cx)))),
            )
            .into_any_element(),
        style::note(
            "Agents and scripts sign in with a token through ob. A token acts as you, with your access, in this \
             workspace only. Revoking one stops it at once.",
        )
        .into_any_element(),
        table_head(&cols).into_any_element(),
    ];
    match tokens {
        None => out.push(style::note("Loading…").py_2().px_2().into_any_element()),
        Some(list) if list.is_empty() => out.push(
            div()
                .id("tokens-empty")
                .test_support()
                .py_2()
                .px_2()
                .child(style::note("No API tokens yet."))
                .into_any_element(),
        ),
        Some(list) => {
            for t in list {
                let id = t.id;
                let used = t.last_used_at.map_or_else(|| "never".to_string(), |at| style::ago(at, now));
                let expires: AnyElement = match t.expires_at {
                    Some(at) if at <= now => div()
                        .id(ElementId::Name(format!("token-expired-{id}").into()))
                        .test_support()
                        .text_color(style::red())
                        .child(format!("expired {}", date(at)))
                        .into_any_element(),
                    Some(at) => div().child(date(at)).into_any_element(),
                    None => div().text_color(style::mute()).child("never").into_any_element(),
                };
                let busy = revoking(id);
                out.push(
                    table_row(ElementId::Name(format!("token-{id}").into()))
                        .child(
                            cell(cols[0].0).child(
                                div()
                                    .min_w(px(0.))
                                    .flex()
                                    .flex_col()
                                    .child(div().overflow_hidden().child(label(t.name.clone())))
                                    .child(div().text_size(px(12.)).text_color(style::mute()).child(format!(
                                        "{} · made {}",
                                        t.scope.display(),
                                        date(t.created_at)
                                    ))),
                            ),
                        )
                        .child(cell(cols[1].0).text_color(style::mute()).child(used))
                        .child(cell(cols[2].0).child(expires))
                        .child(
                            cell(cols[3].0).child(
                                button(
                                    ElementId::Name(format!("token-revoke-{id}").into()),
                                    if busy { "Revoking…" } else { "Revoke" },
                                    Look::Danger,
                                    writable && !busy,
                                )
                                .when(writable && !busy, |b| {
                                    b.on_click(cx.listener(move |this, _, _, cx| {
                                        this.ui.update(cx, |ui, cx| {
                                            ui.call(Call::RevokeApiToken { id });
                                            cx.notify();
                                        })
                                    }))
                                }),
                            ),
                        )
                        .into_any_element(),
                );
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_needs_a_name_and_reads_and_changes_for_ninety_days_unless_picked_otherwise() {
        let form = TokenForm::default();
        assert_eq!(
            form.request("  Claude on my laptop "),
            Ok(Call::MakeApiToken {
                name: "Claude on my laptop".into(),
                scope: TokenScope::Write,
                expires_in_days: Some(90)
            })
        );
        assert_eq!(form.request("   "), Err("Name the token, such as the agent or computer that uses it.".into()));
        assert!(form.request(&"x".repeat(61)).is_err());
        let form = TokenForm { scope: TokenScope::Read, expires_in_days: None };
        assert_eq!(
            form.request("CI"),
            Ok(Call::MakeApiToken { name: "CI".into(), scope: TokenScope::Read, expires_in_days: None })
        );
    }

    #[test]
    fn the_commands_sign_ob_in_and_add_it_to_claude_code_without_the_secret() {
        assert_eq!(
            commands("'/Applications/OpenBoard Online.app/Contents/Helpers/ob'", "https://board.acme.test"),
            "'/Applications/OpenBoard Online.app/Contents/Helpers/ob' login https://board.acme.test\n\
             claude mcp add openboard-online -- '/Applications/OpenBoard Online.app/Contents/Helpers/ob' mcp"
        );
    }
}
