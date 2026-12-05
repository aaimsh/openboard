//! Signing in, joining with an invite link, using a reset link, and first-time setup. There is no
//! email: links are passed on by people, and an admin makes reset links.
use gpui_kit::TestSupportExt as _;
use gpui_kit::{
    AppContext, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window,
    component::input::{InputEvent, InputState},
    div,
    prelude::FluentBuilder as _,
    px,
};
use ob_sdk::auth::{InviteInfo, LinkToken, SignedIn, parse_link};
use ob_sdk::{Client, SdkError};

use super::style::{self, Look, button};
use crate::net::runtime;
use crate::text::{field, label};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    SignIn,
    /// Paste an invite or reset link.
    Link,
    Join,
    Reset,
    Setup,
}

/// Signed in: the client carries the token.
pub struct Authenticated {
    pub client: Client,
    pub signed: SignedIn,
}

pub struct AuthView {
    pub step: Step,
    pub server: Entity<InputState>,
    pub email: Entity<InputState>,
    pub password: Entity<InputState>,
    pub name: Entity<InputState>,
    pub workspace: Entity<InputState>,
    pub setup_token: Entity<InputState>,
    pub link: Entity<InputState>,
    /// The server named by a pasted link, which wins over the field.
    link_server: Option<String>,
    invite: Option<(String, InviteInfo)>,
    reset: Option<String>,
    pub error: Option<String>,
    /// Why this screen came back (the server ended the session), until the person acts.
    pub notice: Option<String>,
    busy: bool,
}

impl EventEmitter<Authenticated> for AuthView {}

pub fn message(e: &SdkError, server: &str) -> String {
    match e {
        SdkError::Network(_) => format!("Couldn't reach a server at {server}. Check the address and your connection."),
        SdkError::Api(_) => e.to_string(),
        SdkError::Decode(_) => format!("{server} doesn't look like an OpenBoard Online server."),
        SdkError::Tls(why) => format!(
            "Couldn't check {server}'s certificate: this computer's trusted certificates couldn't be loaded ({why})."
        ),
    }
}

/// The server address as typed, with `https://` when no scheme was given.
pub fn normalized_server(typed: &str) -> String {
    let s = typed.trim().trim_end_matches('/');
    if s.contains("://") { s.to_string() } else { format!("https://{s}") }
}

impl AuthView {
    pub fn new(server: String, email: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |placeholder: &'static str, value: String, masked: bool| {
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).masked(masked).default_value(value))
        };
        let this = Self {
            step: Step::SignIn,
            server: input("board.example.com", server, false),
            email: input("you@example.com", email, false),
            password: input("Password (at least 10 characters)", String::new(), true),
            name: input("Your name", String::new(), false),
            workspace: input("Workspace name", String::new(), false),
            setup_token: input("Setup token (from the server log)", String::new(), false),
            link: input("https://board.example.com/join#…", String::new(), false),
            link_server: None,
            invite: None,
            reset: None,
            error: None,
            notice: None,
            busy: false,
        };
        for input in [&this.password, &this.link] {
            cx.subscribe_in(input, window, |this, _, ev: &InputEvent, _, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    this.submit(cx);
                }
            })
            .detach();
        }
        this
    }

    fn value(input: &Entity<InputState>, cx: &gpui_kit::App) -> String {
        input.read(cx).value().trim().to_string()
    }

    pub fn go(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        self.error = None;
        self.notice = None;
        self.invite = None;
        self.reset = None;
        self.link_server = None;
        cx.notify();
    }

    fn server(&self, cx: &gpui_kit::App) -> String {
        self.link_server.clone().unwrap_or_else(|| normalized_server(&Self::value(&self.server, cx)))
    }

    /// Runs a sign-in call and hands its answer to `finish`.
    fn call<F>(&mut self, cx: &mut Context<Self>, work: impl FnOnce(Client) -> F)
    where
        F: std::future::Future<Output = Result<SignedIn, SdkError>> + Send + 'static,
    {
        let server = self.server(cx);
        let client = Client::new(server.clone()).with_device(crate::app::device_label());
        self.busy = true;
        self.error = None;
        self.notice = None;
        let me = cx.entity().downgrade();
        let future = work(client.clone());
        runtime::spawn(cx, future, move |result, cx| {
            if let Some(me) = me.upgrade() {
                me.update(cx, |this, cx| {
                    this.busy = false;
                    match result {
                        Ok(signed) => {
                            let client = client.with_token(signed.token.clone());
                            cx.emit(Authenticated { client, signed });
                        }
                        Err(e) => this.error = Some(message(&e, &server)),
                    }
                    cx.notify();
                });
            }
        });
        cx.notify();
    }

    /// The step's main button.
    pub fn submit(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let email = Self::value(&self.email, cx);
        let password = self.password.read(cx).value().to_string();
        let name = Self::value(&self.name, cx);
        match self.step {
            Step::SignIn => {
                if email.is_empty() || password.is_empty() {
                    self.error = Some("Enter your email and password.".into());
                    return cx.notify();
                }
                // The session is named by the client's device ("Mac · OpenBoard Online 0.1").
                self.call(cx, move |c| async move { c.login(&email, &password, "").await });
            }
            Step::Setup => {
                let token = Self::value(&self.setup_token, cx);
                let ws = Self::value(&self.workspace, cx);
                self.call(cx, move |c| async move { c.setup(&token, &ws, &name, &email, &password).await });
            }
            Step::Link => self.read_link(cx),
            Step::Join => {
                let Some((token, _)) = self.invite.clone() else { return };
                self.call(cx, move |c| async move { c.accept_invite(&token, &name, &email, &password).await });
            }
            Step::Reset => {
                let Some(token) = self.reset.clone() else { return };
                self.call(cx, move |c| async move { c.use_reset(&token, &password).await });
            }
        }
    }

    fn read_link(&mut self, cx: &mut Context<Self>) {
        let text = self.link.read(cx).value().to_string();
        let Some((link_server, token)) = parse_link(&text) else {
            self.error = Some("That isn't an invite or reset link.".into());
            return cx.notify();
        };
        self.link_server = link_server;
        self.error = None;
        match token {
            LinkToken::Reset(t) => {
                self.step = Step::Reset;
                self.reset = Some(t);
                cx.notify();
            }
            LinkToken::Invite(t) => {
                let server = self.server(cx);
                let client = Client::new(server.clone());
                self.busy = true;
                let me = cx.entity().downgrade();
                let token = t.clone();
                runtime::spawn(cx, async move { client.invite(&token).await }, move |result, cx| {
                    let Some(me) = me.upgrade() else { return };
                    me.update(cx, |this, cx| {
                        this.busy = false;
                        match result {
                            Ok(info) => {
                                this.step = Step::Join;
                                this.invite = Some((t, info));
                            }
                            Err(e) if e.status() == Some(404) => {
                                this.error = Some("This invite link no longer works: it was used, revoked or has expired. Ask an admin for a new one.".into())
                            }
                            Err(e) => this.error = Some(message(&e, &server)),
                        }
                        cx.notify();
                    });
                });
                cx.notify();
            }
        }
    }
}

fn labelled(name: &'static str, input: &Entity<InputState>) -> gpui_kit::Div {
    div().flex().flex_col().gap_1().child(style::note(name)).child(field(input))
}

impl Render for AuthView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let link = |id: &'static str, text: &'static str, step: Step, cx: &mut Context<Self>| {
            div()
                .id(id)
                .test_support()
                .text_size(px(13.))
                .text_color(style::accent())
                .cursor_pointer()
                .child(text)
                .on_click(cx.listener(move |this, _, _, cx| this.go(step, cx)))
        };
        let back = link("auth-back", "Back to sign in", Step::SignIn, cx);
        let mut form = div().w(px(400.)).flex().flex_col().gap_3().when_some(self.notice.clone(), |d, n| {
            d.child(
                div()
                    .id("auth-notice")
                    .test_support()
                    .p_3()
                    .rounded(px(8.))
                    .bg(style::warn().opacity(0.12))
                    .text_color(style::warn())
                    .text_size(px(13.))
                    .child(n),
            )
        });
        let main_label;
        match self.step {
            Step::SignIn => {
                main_label = "Sign in";
                form = form
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(style::project_glyph("O", "indigo", 26.))
                            .child(style::heading("OpenBoard Online")),
                    )
                    .child(div().text_size(px(24.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Sign in"))
                    .child(labelled("Server", &self.server))
                    .child(labelled("Email", &self.email))
                    .child(labelled("Password", &self.password));
            }
            Step::Link => {
                main_label = "Continue";
                form = form
                    .child(div().text_size(px(24.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child("Use a link"))
                    .child(style::note("Paste the invite link or password reset link someone gave you."))
                    .child(labelled("Link", &self.link))
                    .child(labelled("Server (if the link has none)", &self.server));
            }
            Step::Join => {
                main_label = "Join";
                let (role, by, ws) = self
                    .invite
                    .as_ref()
                    .map(|(_, i)| (i.role.clone(), i.invited_by.clone(), i.workspace_name.clone()))
                    .unwrap_or_default();
                form = form
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_1()
                            .child(label(by))
                            .child(style::note("invited you to"))
                            .child(label(ws)),
                    )
                    .child(div().text_size(px(24.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(
                        if role == "guest" { "Join as a guest".to_string() } else { format!("Join as a {role}") },
                    ))
                    .when(role == "guest", |d| {
                        d.child(style::note(
                            "As a guest you see only the projects you were added to and the people on them.",
                        ))
                    })
                    .child(labelled("Your name", &self.name))
                    .child(labelled("Email", &self.email))
                    .child(labelled("Password (at least 10 characters)", &self.password));
            }
            Step::Reset => {
                main_label = "Save and sign in";
                form = form
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Choose a new password"),
                    )
                    .child(style::note(
                        "This link works once and for 24 hours. Every other session of yours is signed out.",
                    ))
                    .child(labelled("New password", &self.password));
            }
            Step::Setup => {
                main_label = "Create workspace";
                form = form
                    .child(
                        div()
                            .text_size(px(24.))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child("Set up OpenBoard Online"),
                    )
                    .child(style::note("Runs once on a new server. The first account becomes the workspace owner."))
                    .child(labelled("Server", &self.server))
                    .child(labelled("Setup token (from the server log)", &self.setup_token))
                    .child(labelled("Workspace name", &self.workspace))
                    .child(labelled("Your name", &self.name))
                    .child(labelled("Email", &self.email))
                    .child(labelled("Password (at least 10 characters)", &self.password));
            }
        }
        form = form
            .when_some(self.error.clone(), |d, e| {
                d.child(div().id("auth-error").text_size(px(13.)).text_color(style::red()).child(label(e)))
            })
            .child(
                button("auth-submit", if self.busy { "Working…" } else { main_label }, Look::Primary, !self.busy)
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
            );
        form = match self.step {
            Step::SignIn => form
                .child(style::note(
                    "Forgot your password? An admin makes a one-time reset link for you; there is no email.",
                ))
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(link("auth-link", "I have an invite or reset link", Step::Link, cx))
                        .child(link("auth-setup", "First-time setup", Step::Setup, cx)),
                ),
            _ => form.child(back),
        };
        div()
            .id("auth")
            .test_support()
            .size_full()
            .overflow_y_scroll()
            .flex()
            .justify_center()
            .pt(px(80.))
            .bg(style::bg())
            .text_color(style::ink())
            .font_family(crate::text::fonts::FAMILY)
            .text_size(px(14.))
            .child(form)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_server_gets_https_unless_it_says_otherwise() {
        assert_eq!(normalized_server(" board.acme.test/ "), "https://board.acme.test");
        assert_eq!(normalized_server("http://127.0.0.1:8787"), "http://127.0.0.1:8787");
    }

    #[test]
    fn a_certificate_that_cant_be_checked_is_not_called_an_unreachable_server() {
        let why = "No CA certificates were loaded from the system".to_string();
        assert_eq!(
            message(&SdkError::Tls(why), "https://board.acme.test"),
            "Couldn't check https://board.acme.test's certificate: this computer's trusted certificates couldn't \
             be loaded (No CA certificates were loaded from the system)."
        );
    }
}
