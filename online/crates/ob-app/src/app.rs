//! The window's root: the sign-in screens until a session exists, then the shell. A saved token
//! is tried first; if the server says it's no longer good, the sign-in screen comes back.
use gpui_kit::{AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Window, div};
use ob_sdk::auth::WorkspaceRef;
use ob_sdk::{Client, SdkError};
use uuid::Uuid;

use crate::net::{live, runtime};
use crate::state::prefs::Prefs;
use crate::state::ui::Ui;
use crate::text::label;
use crate::views::auth::{AuthView, Authenticated};
use crate::views::shell::{Shell, SignOutRequested};
use crate::views::style;

pub enum Screen {
    /// Checking a saved session.
    Opening,
    Auth(Entity<AuthView>),
    Shell(Entity<Shell>),
}

pub struct OpenBoard {
    pub screen: Screen,
    prefs: Prefs,
    client: Option<Client>,
    needs_auth: bool,
    _sub: Option<Subscription>,
}

/// The workspace to open: the one used last if it's still there, else the first.
pub fn pick_workspace(workspaces: &[WorkspaceRef], last: Option<Uuid>) -> Option<Uuid> {
    workspaces.iter().find(|w| Some(w.id) == last).or_else(|| workspaces.first()).map(|w| w.id)
}

impl OpenBoard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = Prefs::load();
        let mut this = Self { screen: Screen::Opening, prefs, client: None, needs_auth: false, _sub: None };
        match this.prefs.token.clone() {
            Some(token) if !this.prefs.server.is_empty() => {
                let client = Client::new(this.prefs.server.clone()).with_token(token);
                let me = cx.entity().downgrade();
                let probe = client.clone();
                runtime::spawn(cx, async move { probe.me().await }, move |result, cx| {
                    let Some(me) = me.upgrade() else { return };
                    me.update(cx, |this, cx| match result {
                        Ok(me) => match pick_workspace(&me.workspaces, this.prefs.workspace) {
                            Some(ws) => this.open_shell(client, ws, cx),
                            None => this.signed_out(cx),
                        },
                        // Can't reach the server now: open anyway; the shell shows it's offline
                        // and keeps trying.
                        Err(SdkError::Network(_)) => match this.prefs.workspace {
                            Some(ws) => this.open_shell(client, ws, cx),
                            None => this.signed_out(cx),
                        },
                        Err(_) => this.signed_out(cx),
                    });
                });
            }
            _ => this.show_auth(window, cx),
        }
        this
    }

    fn show_auth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (server, email) = (self.prefs.server.clone(), self.prefs.email.clone());
        let auth = cx.new(|cx| AuthView::new(server, email, window, cx));
        self._sub = Some(cx.subscribe(&auth, |this, _, ev: &Authenticated, cx| {
            let ws = pick_workspace(&ev.signed.workspaces, this.prefs.workspace);
            this.prefs.server = ev.client.base().to_string();
            this.prefs.email = ev.signed.user.email.clone();
            this.prefs.token = Some(ev.signed.token.clone());
            match ws {
                Some(ws) => this.open_shell(ev.client.clone(), ws, cx),
                None => this.prefs.save(),
            }
        }));
        self.screen = Screen::Auth(auth);
        cx.notify();
    }

    fn open_shell(&mut self, client: Client, ws: Uuid, cx: &mut Context<Self>) {
        self.prefs.workspace = Some(ws);
        self.prefs.save();
        let ui = cx.new(|_| Ui::new());
        live::start(&ui, client.clone(), ws, cx);
        let shell = cx.new(|cx| Shell::new(ui, Some(client.clone()), cx));
        self._sub = Some(cx.subscribe(&shell, |this, _, _: &SignOutRequested, cx| this.sign_out(cx)));
        self.client = Some(client);
        self.screen = Screen::Shell(shell);
        cx.notify();
    }

    /// Ends the session on the server (if it can be reached) and forgets the token.
    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        if let Some(client) = self.client.take() {
            runtime::spawn(cx, async move { client.logout().await }, |_, _| {});
        }
        self.signed_out(cx);
    }

    fn signed_out(&mut self, cx: &mut Context<Self>) {
        self.prefs.token = None;
        self.prefs.save();
        self.client = None;
        // The sign-in screen needs a window to build its fields; it is built on the next frame.
        self.screen = Screen::Opening;
        self._sub = None;
        self.needs_auth = true;
        cx.notify();
    }
}

impl Render for OpenBoard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.needs_auth {
            self.needs_auth = false;
            self.show_auth(window, cx);
        }
        match &self.screen {
            Screen::Opening => div()
                .size_full()
                .bg(style::bg())
                .flex()
                .items_center()
                .justify_center()
                .text_color(style::mute())
                .child(label("Opening OpenBoard Online…"))
                .into_any_element(),
            Screen::Auth(a) => a.clone().into_any_element(),
            Screen::Shell(s) => s.clone().into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(n: u128) -> WorkspaceRef {
        WorkspaceRef { id: Uuid::from_u128(n), name: format!("W{n}"), slug: format!("w{n}"), role: "member".into() }
    }

    #[test]
    fn the_last_workspace_opens_if_it_is_still_there() {
        let list = [ws(1), ws(2)];
        assert_eq!(pick_workspace(&list, Some(Uuid::from_u128(2))), Some(Uuid::from_u128(2)));
        assert_eq!(pick_workspace(&list, Some(Uuid::from_u128(9))), Some(Uuid::from_u128(1)));
        assert_eq!(pick_workspace(&list, None), Some(Uuid::from_u128(1)));
        assert_eq!(pick_workspace(&[], None), None);
    }
}
