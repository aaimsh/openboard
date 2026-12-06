//! The window's root: the sign-in screens until a session exists, then the shell. A saved token
//! is tried first; if the server says it's no longer good, the sign-in screen comes back. So it
//! does when the live session's token stops working (signed out elsewhere, deactivated). Quit,
//! Sign Out and the window's close button go through the shell, which saves what is being typed
//! first and says when the app can go.
use std::path::PathBuf;

use gpui_kit::{
    AnyWindowHandle, App, AppContext, Context, Entity, Global, IntoElement, ParentElement, Render, Styled,
    Subscription, WeakEntity, Window, div,
};
use ob_client::store::Conn;
use ob_sdk::auth::WorkspaceRef;
use ob_sdk::{Client, SdkError};
use uuid::Uuid;

use crate::net::{live, runtime};
use crate::state::prefs::{self, Prefs};
use crate::state::settings::Settings;
use crate::state::ui::Leave;
use crate::state::ui::Ui;
use crate::text::label;
use crate::views::auth::{AuthView, Authenticated};
use crate::views::shell::Shell;
use crate::views::style;

pub enum Screen {
    /// Checking a saved session.
    Opening,
    Auth(Entity<AuthView>),
    Shell(Entity<Shell>),
}

pub struct OpenBoard {
    pub screen: Screen,
    /// Where the session is kept; `None` keeps nothing.
    prefs_dir: Option<PathBuf>,
    prefs: Prefs,
    /// This computer's Settings: how the sign-in screens look before a shell takes them over.
    settings: Settings,
    client: Option<Client>,
    needs_auth: bool,
    /// Why the sign-in screen came back, shown on it.
    notice: Option<String>,
    _sub: Option<Subscription>,
    /// Watches the live session for a token that stopped working.
    _watch: Option<Subscription>,
    /// The shell has saved everything after the close button: the window goes on its next frame.
    closing: bool,
}

/// The app's windows, so Quit from the menu reaches each one even when none is active (the
/// shell's own handler hears it only through the focused window).
#[derive(Default)]
struct Boards(Vec<(AnyWindowHandle, WeakEntity<OpenBoard>)>);

impl Global for Boards {}

/// Quit, from the menu or its shortcut when no window took it: a signed-in window saves first and
/// quits the app once its last changes have reached the server (or the person says to go
/// anyway); with none, the app quits now.
pub fn quit(cx: &mut App) {
    let boards = cx.try_global::<Boards>().map(|b| b.0.clone()).unwrap_or_default();
    let mut saving = false;
    for (handle, board) in boards {
        saving |= handle
            .update(cx, |_, window, cx| board.update(cx, |b, cx| b.quit_here(window, cx)).unwrap_or(false))
            .unwrap_or(false);
    }
    if !saving {
        cx.quit();
    }
}

/// How long an app quitting without asking (the Dock's Quit, the computer shutting down) gives
/// what was typed to leave for the server: GPUI waits at most 200 ms for it.
const QUIT_GRACE: std::time::Duration = std::time::Duration::from_millis(150);

/// What the sign-in screen says when the server ended the session.
pub const SIGNED_OUT: &str =
    "You were signed out: your session ended or your account was deactivated. Sign in again to continue.";

/// How this app's sessions are named on the Account screen: "Mac · OpenBoard Online 0.1".
pub fn device_label() -> String {
    let os = if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(target_os = "windows") {
        "Windows PC"
    } else {
        "Linux"
    };
    format!("{os} · OpenBoard Online {}.{}", env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"))
}

/// The workspace to open: the one used last if it's still there, else the first.
pub fn pick_workspace(workspaces: &[WorkspaceRef], last: Option<Uuid>) -> Option<Uuid> {
    workspaces.iter().find(|w| Some(w.id) == last).or_else(|| workspaces.first()).map(|w| w.id)
}

impl OpenBoard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_prefs_dir(prefs::dir(), window, cx)
    }

    /// The app keeping its session in `dir` (each test computer has its own).
    pub fn with_prefs_dir(dir: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let prefs = dir.as_deref().map(Prefs::load_from).unwrap_or_default();
        let settings = dir.as_deref().map(Settings::load_from).unwrap_or_default();
        // System appearance follows the computer's light or dark switch on the sign-in screens too.
        cx.observe_window_appearance(window, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            screen: Screen::Opening,
            prefs_dir: dir,
            prefs,
            settings,
            client: None,
            needs_auth: false,
            notice: None,
            _sub: None,
            _watch: None,
            closing: false,
        };
        let me = cx.entity().downgrade();
        cx.default_global::<Boards>().0.push((window.window_handle(), me.clone()));
        // The close button saves first, like Quit: the shell says whether the window can go now.
        window.on_window_should_close(cx, move |window, cx| {
            me.update(cx, |this, cx| this.should_close(window, cx)).unwrap_or(true)
        });
        // Quitting without the app's own Quit (the Dock, logging out of the computer): what was
        // typed is sent at once; there is no time to wait for its answer.
        cx.on_app_quit(|this, cx| {
            let saved = match &this.screen {
                Screen::Shell(shell) => shell.update(cx, |sh, cx| sh.flush(cx)),
                _ => true,
            };
            let grace = cx.background_executor().timer(QUIT_GRACE);
            async move {
                if !saved {
                    grace.await;
                }
            }
        })
        .detach();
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
                        // and keeps trying. (Nor when this computer can't check its certificate:
                        // the session isn't at fault, so it is kept.)
                        Err(SdkError::Network(_) | SdkError::Tls(_)) => match this.prefs.workspace {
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

    fn save_prefs(&self) {
        if let Some(dir) = &self.prefs_dir {
            let _ = self.prefs.save_to(dir);
        }
    }

    fn show_auth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (server, email) = (self.prefs.server.clone(), self.prefs.email.clone());
        let notice = self.notice.take();
        let auth = cx.new(|cx| {
            let mut auth = AuthView::new(server, email, window, cx);
            auth.notice = notice;
            auth
        });
        self._sub = Some(cx.subscribe(&auth, |this, _, ev: &Authenticated, cx| {
            let ws = pick_workspace(&ev.signed.workspaces, this.prefs.workspace);
            this.prefs.server = ev.client.base().to_string();
            this.prefs.email = ev.signed.user.email.clone();
            this.prefs.token = Some(ev.signed.token.clone());
            match ws {
                Some(ws) => this.open_shell(ev.client.clone(), ws, cx),
                None => this.save_prefs(),
            }
        }));
        self.screen = Screen::Auth(auth);
        cx.notify();
    }

    fn open_shell(&mut self, client: Client, ws: Uuid, cx: &mut Context<Self>) {
        self.prefs.workspace = Some(ws);
        self.save_prefs();
        let server = client.base().to_string();
        // Read again: a shell before this one may have changed them.
        self.settings = self.prefs_dir.as_deref().map(Settings::load_from).unwrap_or_default();
        let (settings, dir) = (self.settings.clone(), self.prefs_dir.clone());
        let ui = cx.new(|_| {
            let mut ui = Ui::with_settings(settings, dir);
            // Invite and reset links made here point at this server.
            ui.server = server;
            ui
        });
        live::start(&ui, client.clone(), ws, cx);
        self._watch = Some(cx.observe(&ui, |this, ui, cx| {
            if *ui.read(cx).store.conn() == Conn::SignedOut {
                this.notice = Some(SIGNED_OUT.into());
                this.signed_out(cx);
            }
        }));
        let shell = cx.new(|cx| Shell::new(ui, Some(client.clone()), cx));
        self._sub = Some(cx.subscribe(&shell, |this, _, why: &Leave, cx| match why {
            Leave::Quit => cx.quit(),
            Leave::SignOut => this.sign_out(cx),
            Leave::Close => {
                this.closing = true;
                cx.notify();
            }
        }));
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

    /// Quit reached this window from the app: the signed-in shell takes it (it quits the app once
    /// everything has reached the server). Returns whether it did.
    fn quit_here(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match &self.screen {
            Screen::Shell(shell) => {
                shell.clone().update(cx, |sh, cx| sh.leave(Leave::Quit, window, cx));
                true
            }
            _ => false,
        }
    }

    /// The window's close button: the shell saves first and says whether the window can go now;
    /// if not, it goes once everything has reached the server.
    fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match &self.screen {
            Screen::Shell(shell) if !self.closing => {
                shell.clone().update(cx, |sh, cx| sh.leave(Leave::Close, window, cx))
            }
            _ => true,
        }
    }

    fn signed_out(&mut self, cx: &mut Context<Self>) {
        self.prefs.token = None;
        self.save_prefs();
        // The sign-in screens keep the look the shell had.
        if let Screen::Shell(shell) = &self.screen {
            self.settings = shell.read(cx).ui.read(cx).settings.clone();
        }
        self.client = None;
        // The sign-in screen needs a window to build its fields; it is built on the next frame.
        self.screen = Screen::Opening;
        self._sub = None;
        self._watch = None;
        self.needs_auth = true;
        cx.notify();
    }
}

impl Render for OpenBoard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.closing {
            window.remove_window();
        }
        if self.needs_auth {
            self.needs_auth = false;
            self.show_auth(window, cx);
        }
        // The shell applies its own Settings; before it, this computer's.
        if !matches!(self.screen, Screen::Shell(_)) {
            style::apply_look(&self.settings, window, cx);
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
    fn sessions_are_named_by_the_computer_and_the_app_version() {
        let label = device_label();
        assert!(label.ends_with(" · OpenBoard Online 0.1"), "{label}");
        let os = if cfg!(target_os = "macos") {
            "Mac"
        } else if cfg!(target_os = "windows") {
            "Windows PC"
        } else {
            "Linux"
        };
        assert!(label.starts_with(os), "{label}");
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
