//! M3 end to end: the guest flow through two app windows against a real server, the way two
//! people on two computers do it. Maya (the owner) signs in and invites a guest to one project;
//! Noura joins from the link and sees only that project; Maya assigns her a task, adds her to a
//! second project and removes her again, and Noura's window follows each change at once.
//! Deactivating Noura sends her window back to the sign-in screen; a reset link lets her back in.
//!
//! M7: an API token Maya makes in her window works as her through the API (what `ob` uses) and
//! stops once she revokes it; closing her window while she types in a page saves the page first.
//!
//! Needs Postgres for the server (`DATABASE_URL`, from `eval "$(scripts/pg-dev.sh start)"`), so it
//! is ignored by default: `cargo test -p ob-app --test guest_flow -- --ignored`. Linux only, where
//! the server is a dev-dependency; CI runs it in the `e2e` job.
#![cfg(target_os = "linux")]
mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::Utc;
use common::{open_window, real_text_cx};
use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, ElementId, Entity, TestAppContext, Window, px, size, test::TestWindowExt,
};
use ob_app::app::{OpenBoard, Screen, device_label};
use ob_app::state::overlay::{Overlay, Secret};
use ob_app::state::ui::Ui;
use ob_app::views::actions;
use ob_app::views::auth::{AuthView, Step};
use ob_app::views::shell::Shell;
use ob_client::calls::SessionRow;
use ob_client::query;
use ob_client::store::Conn;
use ob_sdk::Client;
use ob_sdk::auth::{InviteInfo, InviteProjectInfo};
use ob_server::testing::TestServer;
use ob_shared::access::Level;
use ob_shared::model::WorkspaceRole;
use ob_shared::records::Snapshot;
use serde_json::{Value, json};
use uuid::Uuid;

/// How long a change may take to reach the other window. Each normally takes milliseconds.
const WAIT: Duration = Duration::from_secs(20);
const MAYA_PASSWORD: &str = "maya's long password";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Who {
    Maya,
    Noura,
}
use Who::{Maya, Noura};

/// One person's computer: the app's window and the folder it keeps its session in.
struct Computer {
    window: AnyWindowHandle,
    app: Entity<OpenBoard>,
    dir: PathBuf,
}

/// Both computers, on one test app, with the server on a runtime of its own.
struct Desk {
    cx: TestAppContext,
    maya: Computer,
    noura: Computer,
}

fn eid(s: &str) -> ElementId {
    ElementId::Name(s.to_string().into())
}

fn computer(cx: &mut TestAppContext, name: &str) -> Computer {
    let dir = std::env::temp_dir().join(format!("ob-e2e-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let prefs = dir.clone();
    let (window, app) = open_window(cx, size(px(1400.), px(900.)), move |window, cx| {
        cx.new(|cx| OpenBoard::with_prefs_dir(Some(prefs), window, cx))
    });
    Computer { window: window.into(), app, dir }
}

fn keys(snap: &Snapshot) -> Vec<String> {
    let mut keys: Vec<String> = snap.projects.values().map(|p| p.key.clone()).collect();
    keys.sort();
    keys
}

impl Desk {
    fn computer(&self, who: Who) -> &Computer {
        match who {
            Maya => &self.maya,
            Noura => &self.noura,
        }
    }

    /// Runs what is ready and draws a frame in each window still open.
    fn settle(&mut self) {
        self.cx.run_until_parked();
        for w in [self.maya.window, self.noura.window] {
            let _ = self.cx.update_window(w, |_, w, cx| w.render_frame(cx));
        }
    }

    /// Whether the window is still open.
    fn open(&mut self, who: Who) -> bool {
        let window = self.computer(who).window;
        self.cx.update_window(window, |_, _, _| ()).is_ok()
    }

    fn act(&mut self, who: Who, f: impl FnOnce(&mut Window, &mut App)) {
        let window = self.computer(who).window;
        self.cx
            .update_window(window, |_, w, cx| {
                w.render_frame(cx);
                f(w, cx);
            })
            .unwrap();
        self.settle();
    }

    fn click(&mut self, who: Who, target: &str) {
        let t = target.to_string();
        self.act(who, move |w, cx| w.click(eid(&t), cx));
    }

    fn press(&mut self, who: Who, key: &str) {
        let k = key.to_string();
        self.act(who, move |w, cx| w.press(&k, cx));
    }

    fn shows(&mut self, who: Who, target: &str) -> bool {
        let window = self.computer(who).window;
        let t = target.to_string();
        self.cx.update_window(window, |_, w, _| w.try_find(eid(&t)).is_some()).unwrap()
    }

    /// Waits until `done` holds, in real time: the server and the network run on threads of
    /// their own.
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Desk) -> bool) {
        let start = Instant::now();
        loop {
            self.settle();
            if done(self) {
                return;
            }
            assert!(start.elapsed() < WAIT, "timed out waiting until {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// The sign-in screen, if that is what the window shows.
    fn auth(&mut self, who: Who) -> Option<Entity<AuthView>> {
        let app = self.computer(who).app.clone();
        self.cx.read(|cx| match &app.read(cx).screen {
            Screen::Auth(a) => Some(a.clone()),
            _ => None,
        })
    }

    fn step(&mut self, who: Who) -> Option<Step> {
        let auth = self.auth(who)?;
        Some(self.cx.read(|cx| auth.read(cx).step))
    }

    /// What the Join step learned from the link: who sent it, to what, and to which projects.
    fn invite(&mut self, who: Who) -> Option<InviteInfo> {
        let auth = self.auth(who)?;
        self.cx.read(|cx| auth.read(cx).invite.as_ref().map(|(_, info)| info.clone()))
    }

    /// Whose password the reset step sets.
    fn reset_for(&mut self, who: Who) -> Option<String> {
        let auth = self.auth(who)?;
        self.cx.read(|cx| auth.read(cx).reset.as_ref().map(|(_, info)| info.name.clone()))
    }

    fn shell(&mut self, who: Who) -> Option<Entity<Shell>> {
        let app = self.computer(who).app.clone();
        self.cx.read(|cx| match &app.read(cx).screen {
            Screen::Shell(s) => Some(s.clone()),
            _ => None,
        })
    }

    fn ui(&mut self, who: Who) -> Option<Entity<Ui>> {
        let shell = self.shell(who)?;
        Some(self.cx.read(|cx| shell.read(cx).ui.clone()))
    }

    /// What the window shows of the workspace, once its connection is live.
    fn live(&mut self, who: Who) -> Option<Snapshot> {
        let ui = self.ui(who)?;
        self.cx.read(|cx| {
            let ui = ui.read(cx);
            if *ui.store.conn() == Conn::Live { ui.store.shown().cloned() } else { None }
        })
    }

    fn overlay(&mut self, who: Who) -> Option<Overlay> {
        let ui = self.ui(who)?;
        self.cx.read(|cx| ui.read(cx).overlays.current().cloned())
    }

    fn sessions(&mut self, who: Who) -> Option<Vec<SessionRow>> {
        let ui = self.ui(who)?;
        self.cx.read(|cx| ui.read(cx).sessions.clone())
    }

    /// Types into one of the sign-in screen's fields, as a person does: click into it, then type.
    fn type_in(&mut self, who: Who, field: fn(&AuthView) -> Entity<InputState>, text: &str) {
        let auth = self.auth(who).expect("the sign-in screen");
        let t = text.to_string();
        self.act(who, move |w, cx| {
            let input = field(auth.read(cx));
            input.update(cx, |i, cx| i.focus(w, cx));
            w.input(&t, cx);
        });
    }

    /// Pastes what was copied into one of the sign-in screen's fields.
    fn paste_in(&mut self, who: Who, field: fn(&AuthView) -> Entity<InputState>) {
        let auth = self.auth(who).expect("the sign-in screen");
        self.act(who, move |w, cx| {
            let input = field(auth.read(cx));
            input.update(cx, |i, cx| i.focus(w, cx));
        });
        self.press(who, "ctrl-v");
    }
}

/// Both computers' app windows, on one test app with the app's runtime. `test` keeps each test's
/// folders apart (tests run at the same time).
fn desk(test: &str) -> Desk {
    let mut cx = real_text_cx();
    cx.update(|cx| {
        gpui_kit::init(cx);
        actions::bind_keys(cx);
        ob_app::net::runtime::init(cx);
    });
    let maya = computer(&mut cx, &format!("{test}-maya"));
    let noura = computer(&mut cx, &format!("{test}-noura"));
    Desk { cx, maya, noura }
}

/// Maya signs in on her computer.
fn sign_in_maya(d: &mut Desk, base: &str) {
    d.settle();
    assert_eq!(d.step(Maya), Some(Step::SignIn), "a new app opens on the sign-in screen");
    d.type_in(Maya, |a| a.server.clone(), base);
    d.type_in(Maya, |a| a.email.clone(), "maya@acme.test");
    d.type_in(Maya, |a| a.password.clone(), MAYA_PASSWORD);
    d.click(Maya, "auth-submit");
    d.until("Maya's workspace is live", |d| d.live(Maya).is_some());
}

async fn project(owner: &Client, ws: Uuid, name: &str, key: &str) -> Uuid {
    let p: Value =
        owner.post(&format!("/workspaces/{ws}/projects"), &json!({ "name": name, "key": key })).await.unwrap();
    p["id"].as_str().unwrap().parse().unwrap()
}

#[test]
#[ignore = "needs Postgres: set DATABASE_URL (scripts/pg-dev.sh)"]
fn a_guest_joins_by_link_sees_only_her_projects_and_follows_every_access_change() {
    // The server, with a workspace made through its API: Maya owns it; Website has a task.
    let net = tokio::runtime::Runtime::new().unwrap();
    let (server, web, doc, task) = net.block_on(async {
        let server = TestServer::start().await;
        let signed = Client::new(&server.base)
            .setup(&server.setup_token, "Acme", "Maya Owner", "maya@acme.test", MAYA_PASSWORD)
            .await
            .unwrap();
        let maya = Client::new(&server.base).with_token(signed.token);
        let ws = signed.workspaces[0].id;
        let web = project(&maya, ws, "Website", "WEB").await;
        let doc = project(&maya, ws, "Docs", "DOC").await;
        let bundle: Value = maya.get(&format!("/projects/{web}/snapshot")).await.unwrap();
        let todo = bundle["lanes"].as_array().unwrap().iter().find(|l| l["status"] == "todo").unwrap()["id"].clone();
        let t: Value = maya
            .post(&format!("/projects/{web}/tasks"), &json!({ "lane_id": todo, "title": "Fix the header" }))
            .await
            .unwrap();
        let task: Uuid = t["id"].as_str().unwrap().parse().unwrap();
        (server, web, doc, task)
    });
    let base = server.base.clone();
    let mut d = desk("guest");
    sign_in_maya(&mut d, &base);
    assert_eq!(keys(&d.live(Maya).unwrap()), ["DOC", "WEB"]);

    // Her session is named after her computer and the app, as the prototype's Account screen shows.
    // (Account is Cmd-Option-U since Settings took Cmd-, in M6; this runs on Linux, so Ctrl.)
    d.press(Maya, "ctrl-alt-u");
    d.until("Maya's sessions are read", |d| d.sessions(Maya).is_some());
    let labels: Vec<String> = d.sessions(Maya).unwrap().into_iter().filter(|s| s.current).map(|s| s.label).collect();
    assert_eq!(labels, [device_label()]);

    // Maya invites a guest to Website and copies the link.
    d.click(Maya, "nav-invites");
    d.click(Maya, "invite-people");
    assert!(d.shows(Maya, "invite-sheet"));
    d.click(Maya, &format!("invite-project-{web}"));
    d.click(Maya, "invite-create");
    d.until("the link is made", |d| matches!(d.overlay(Maya), Some(Overlay::InviteReady { .. })));
    let Some(Overlay::InviteReady { link }) = d.overlay(Maya) else { unreachable!() };
    assert!(link.starts_with(&format!("{base}/join#")), "{link}");
    d.click(Maya, "link-copy");
    d.click(Maya, "link-done");
    d.until("the invite is listed", |d| d.live(Maya).is_some_and(|s| query::open_invites(&s, Utc::now()).len() == 1));

    // Noura pastes it on her computer, sees who invited her, and joins as a guest.
    d.click(Noura, "auth-link");
    d.paste_in(Noura, |a| a.link.clone());
    d.click(Noura, "auth-submit");
    d.until("the invite is read", |d| d.step(Noura) == Some(Step::Join));
    let invite = d.invite(Noura).unwrap();
    assert_eq!(
        (invite.invited_by.as_str(), invite.workspace_name.as_str(), invite.role.as_str()),
        ("Maya Owner", "Acme", "guest")
    );
    assert_eq!(invite.projects, [InviteProjectInfo { name: "Website".into(), role: "editor".into() }]);
    assert!(d.shows(Noura, "join-projects"), "the projects the link gives are listed");
    d.type_in(Noura, |a| a.name.clone(), "نورة الحربي");
    d.type_in(Noura, |a| a.email.clone(), "noura@client.test");
    d.type_in(Noura, |a| a.password.clone(), "noura's long password");
    d.click(Noura, "auth-submit");
    d.until("Noura's workspace is live", |d| d.live(Noura).is_some());
    let snap = d.live(Noura).unwrap();
    let noura = snap.me;
    assert_eq!(keys(&snap), ["WEB"], "a guest sees only the project she was invited to");
    assert_eq!(query::level(&snap, web), Level::Edit);
    assert!(d.shows(Noura, &format!("nav-project-{web}")));
    assert!(!d.shows(Noura, &format!("nav-project-{doc}")));
    assert!(!d.shows(Noura, "nav-members"), "guests have no workspace section");

    // Maya's window shows her at once; the link, made for one use, is no longer open.
    d.until("Maya sees Noura", |d| {
        d.live(Maya).is_some_and(|s| s.people.get(&noura).is_some_and(|p| p.role == WorkspaceRole::Guest))
    });
    d.until("the link is used up", |d| d.live(Maya).is_some_and(|s| query::open_invites(&s, Utc::now()).is_empty()));

    // Maya assigns her the task: it shows under "Assigned to me" in Noura's window.
    d.click(Maya, &format!("nav-project-{web}"));
    d.click(Maya, &format!("card-{task}"));
    d.click(Maya, "prop-Assignee");
    d.click(Maya, &format!("opt-assignee-{noura}"));
    d.press(Maya, "escape");
    d.until("the task is Noura's", |d| {
        d.live(Noura).is_some_and(|s| query::assigned_to_me(&s).iter().any(|t| t.id == task))
    });
    d.click(Noura, "nav-assigned");
    assert!(d.shows(Noura, &format!("row-{task}")));

    // Maya adds her to Docs as a viewer from its Members & access tab: Docs appears for Noura.
    d.click(Maya, &format!("nav-project-{doc}"));
    d.click(Maya, "tab-Access");
    d.click(Maya, "add-person");
    d.click(Maya, &format!("add-person-{noura}"));
    d.click(Maya, "add-role");
    d.click(Maya, "add-role-viewer");
    d.click(Maya, "add-to-project");
    d.until("Docs shows for Noura", |d| d.shows(Noura, &format!("nav-project-{doc}")));
    assert_eq!(query::level(&d.live(Noura).unwrap(), doc), Level::View);

    // Removed from it, Docs goes from her window.
    d.click(Maya, &format!("premove-{noura}"));
    d.until("Docs is gone for Noura", |d| {
        !d.shows(Noura, &format!("nav-project-{doc}")) && d.live(Noura).is_some_and(|s| !s.projects.contains_key(&doc))
    });

    // Deactivated, she is sent back to the sign-in screen, which says why; her task is unassigned.
    d.click(Maya, "nav-members");
    d.click(Maya, &format!("deactivate-{noura}"));
    d.until("Noura is signed out", |d| d.auth(Noura).is_some());
    assert!(d.shows(Noura, "auth-notice"));
    d.until("the task is unassigned", |d| d.live(Maya).is_some_and(|s| s.tasks[&task].assignee_id.is_none()));
    let saved = std::fs::read_to_string(d.noura.dir.join("session.json")).unwrap();
    assert!(!saved.contains("\"token\": \""), "her computer forgets the token: {saved}");

    // Reactivated, she gets back in with a reset link Maya makes for her.
    d.click(Maya, &format!("reactivate-{noura}"));
    d.until("Noura is active again", |d| d.live(Maya).is_some_and(|s| !s.people[&noura].deactivated));
    d.click(Maya, &format!("reset-link-{noura}"));
    d.until("the reset link is made", |d| matches!(d.overlay(Maya), Some(Overlay::ResetReady { .. })));
    d.click(Maya, "link-copy");
    d.click(Maya, "link-done");
    d.click(Noura, "auth-link");
    d.paste_in(Noura, |a| a.link.clone());
    d.click(Noura, "auth-submit");
    d.until("the reset link is read", |d| d.step(Noura) == Some(Step::Reset));
    assert_eq!(d.reset_for(Noura).as_deref(), Some("نورة الحربي"), "the link says whose password it sets");
    assert!(d.shows(Noura, "reset-for"));
    d.type_in(Noura, |a| a.password.clone(), "noura's new password");
    d.click(Noura, "auth-submit");
    d.until("Noura is back", |d| d.live(Noura).is_some());
    assert_eq!(keys(&d.live(Noura).unwrap()), ["WEB"], "her project row stayed while she was away");

    // Signed out, she signs in again with the new password; the app kept her server and email.
    d.click(Noura, "sign-out");
    d.until("Noura's sign-in screen", |d| d.step(Noura) == Some(Step::SignIn));
    d.type_in(Noura, |a| a.password.clone(), "noura's new password");
    d.click(Noura, "auth-submit");
    d.until("Noura is back again", |d| d.live(Noura).is_some());

    for dir in [&d.maya.dir, &d.noura.dir] {
        let _ = std::fs::remove_dir_all(dir);
    }
    drop(d);
    drop(server);
    drop(net);
}

#[test]
#[ignore = "needs Postgres (DATABASE_URL); run with --ignored"]
fn an_api_token_made_in_the_app_acts_as_its_person_and_closing_the_window_saves_the_page_first() {
    // Maya's workspace: Website with a task, and a page.
    let net = tokio::runtime::Runtime::new().unwrap();
    let (server, owner, ws, task, page) = net.block_on(async {
        let server = TestServer::start().await;
        let signed = Client::new(&server.base)
            .setup(&server.setup_token, "Acme", "Maya Owner", "maya@acme.test", MAYA_PASSWORD)
            .await
            .unwrap();
        let owner = Client::new(&server.base).with_token(signed.token);
        let ws = signed.workspaces[0].id;
        let web = project(&owner, ws, "Website", "WEB").await;
        let bundle: Value = owner.get(&format!("/projects/{web}/snapshot")).await.unwrap();
        let todo = bundle["lanes"].as_array().unwrap().iter().find(|l| l["status"] == "todo").unwrap()["id"].clone();
        let t: Value = owner
            .post(&format!("/projects/{web}/tasks"), &json!({ "lane_id": todo, "title": "Fix the header" }))
            .await
            .unwrap();
        let p: Value = owner
            .post(&format!("/workspaces/{ws}/docs"), &json!({ "title": "Notes", "content": "# Notes" }))
            .await
            .unwrap();
        let id = |v: &Value| -> Uuid { v["id"].as_str().unwrap().parse().unwrap() };
        (server, owner, ws, id(&t), id(&p))
    });
    let base = server.base.clone();
    let mut d = desk("token");
    sign_in_maya(&mut d, &base);

    // New API Token… (Ctrl-Alt-T here; Cmd-Option-T on a Mac) opens Account with the dialog.
    d.press(Maya, "ctrl-alt-t");
    assert_eq!(d.overlay(Maya), Some(Overlay::NewToken));
    let shell = d.shell(Maya).unwrap();
    d.act(Maya, move |w, cx| {
        let name = shell.read(cx).new_token.as_ref().expect("the dialog").read(cx).name.clone();
        name.update(cx, |i, cx| i.focus(w, cx));
        w.input("Claude on my laptop", cx);
    });
    d.click(Maya, "token-expires-30");
    d.click(Maya, "token-create");
    d.until("the token is made", |d| matches!(d.overlay(Maya), Some(Overlay::TokenReady { .. })));
    let Some(Overlay::TokenReady { secret: Secret(secret), .. }) = d.overlay(Maya) else { unreachable!() };
    assert!(secret.starts_with("obo_") && secret.len() == 47, "{} characters", secret.len());
    d.click(Maya, "token-done");
    let listed = |d: &mut Desk| {
        let ui = d.ui(Maya).unwrap();
        d.cx.read(|cx| ui.read(cx).api_tokens.clone()).unwrap_or_default()
    };
    let tokens = listed(&mut d);
    assert_eq!(tokens.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Claude on my laptop"]);
    let token = tokens[0].id;

    // An agent with it is Maya, by its name; what it changes shows in her window at once.
    let agent = Client::new(&base).with_token(secret.clone());
    let me: Value = net.block_on(agent.get("/me")).unwrap();
    assert_eq!(
        (me["user"]["email"].as_str(), me["token"]["name"].as_str()),
        (Some("maya@acme.test"), Some("Claude on my laptop"))
    );
    let _: Value =
        net.block_on(agent.patch(&format!("/tasks/{task}"), &json!({ "title": "Fix the header (agent)" }))).unwrap();
    d.until("the agent's change shows in Maya's window", |d| {
        d.live(Maya).is_some_and(|s| s.tasks.get(&task).is_some_and(|t| t.title == "Fix the header (agent)"))
    });

    // Revoked in the app, it stops at once.
    d.click(Maya, &format!("token-revoke-{token}"));
    d.until("the token is revoked", |d| listed(d).is_empty());
    let refused = net.block_on(agent.get::<Value>("/me")).unwrap_err();
    assert_eq!(refused.status(), Some(401), "{refused}");

    // She types in the page and closes the window before the pause that saves it: the window
    // waits for the save, then closes, and the page is let go.
    d.click(Maya, &format!("nav-page-{page}"));
    d.until("Maya edits the page", |d| {
        let ui = d.ui(Maya).unwrap();
        d.cx.read(|cx| ui.read(cx).store.doc_editing(page).is_some())
    });
    d.click(Maya, "page-editor");
    d.press(Maya, "ctrl-end");
    d.act(Maya, |w, cx| w.input(". Typed", cx));
    // Quit from the menu while no window is active (the app's own handler, not the shell's)
    // saves first too.
    d.cx.update(ob_app::app::quit);
    assert_eq!(d.overlay(Maya), Some(Overlay::Leaving), "Saving…");
    d.until("the page is saved", |d| d.overlay(Maya).is_none());
    let saved: Value = net.block_on(owner.get(&format!("/docs/{page}"))).unwrap();
    assert_eq!(saved["content"], "# Notes. Typed");
    d.click(Maya, "page-editor");
    d.press(Maya, "ctrl-end");
    d.act(Maya, |w, cx| w.input(" just before closing.", cx));
    let window = d.maya.window;
    let closed_at_once = gpui_kit::VisualTestContext::from_window(window, &d.cx).simulate_close();
    assert!(!closed_at_once, "not while the page has text to save");
    d.until("the window closes once the server has the text", |d| !d.open(Maya));
    let saved: Value = net.block_on(owner.get(&format!("/docs/{page}"))).unwrap();
    assert_eq!(saved["content"], "# Notes. Typed just before closing.");
    let start = Instant::now();
    loop {
        let snap: Snapshot = net.block_on(owner.get(&format!("/workspaces/{ws}/snapshot"))).unwrap();
        if snap.leases.is_empty() {
            break;
        }
        assert!(start.elapsed() < WAIT, "the page is still held: {:?}", snap.leases);
        std::thread::sleep(Duration::from_millis(50));
    }

    for dir in [&d.maya.dir, &d.noura.dir] {
        let _ = std::fs::remove_dir_all(dir);
    }
    drop(d);
    drop(server);
    drop(net);
}
