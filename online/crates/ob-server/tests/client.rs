//! M2: the desktop client's state, driven against a real server without a window. Each `App` is
//! what one running app keeps: its store and its live session.
mod common;

use std::time::Duration;

use chrono::Utc;
use common::{PASSWORD, World, id};
use ob_client::calls::{AuditRow, Call, CallId, MadeLink, SessionRow};
use ob_client::chat;
use ob_client::docs::{SaveState, Settle};
use ob_client::ops::{NewChannel, NewDoc, NewTask, Op, TaskPatch};
use ob_client::query;
use ob_client::session::{self, Link};
use ob_client::store::{Cmd, Conn, Notice, Store, Update};
use ob_sdk::{Client, SdkError};
use ob_shared::chat::person_mention;
use ob_shared::model::{ChannelKind, Priority, ProjectRole, TaskKind, WorkspaceRole};
use ob_shared::records::InviteProjectRecord;
use serde_json::{Value, json};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

struct App {
    store: Store,
    link: Link,
    /// Answers to calls, as they came.
    answers: Vec<(CallId, Result<Value, SdkError>)>,
    next_call: CallId,
}

impl App {
    fn start(client: Client, ws: Uuid) -> Self {
        Self {
            store: Store::new(),
            link: session::start(&tokio::runtime::Handle::current(), client, ws),
            answers: Vec::new(),
            next_call: 0,
        }
    }

    /// Makes a call and waits for its answer, keeping the store current meanwhile.
    async fn call(&mut self, call: Call) -> Result<Value, SdkError> {
        self.next_call += 1;
        let id = self.next_call;
        self.link.cmds.send(Cmd::Call { id, call }).unwrap();
        let result = tokio::time::timeout(WAIT, async {
            loop {
                if let Some(i) = self.answers.iter().position(|(a, _)| *a == id) {
                    return self.answers.remove(i).1;
                }
                self.take_one().await;
            }
        })
        .await;
        result.expect("the call was answered")
    }

    /// Takes one update from the session into the store (answers are kept aside).
    async fn take_one(&mut self) {
        let update = self.link.updates.recv().await.expect("the session is running");
        self.take(update);
    }

    fn take(&mut self, update: Update) {
        match update {
            Update::Answer { id, result } => self.answers.push((id, result)),
            update => {
                for cmd in self.store.receive(update, Utc::now()) {
                    self.link.cmds.send(cmd).unwrap();
                }
            }
        }
    }

    /// Like [`App::until`], letting time pass every 50 ms as the app's ticker does while a page
    /// is being edited (typed text goes out, and is saved).
    async fn until_ticking(&mut self, what: &str, done: impl Fn(&Store) -> bool) {
        let result = tokio::time::timeout(WAIT, async {
            while !done(&self.store) {
                if let Ok(update) = tokio::time::timeout(Duration::from_millis(50), self.link.updates.recv()).await {
                    self.take(update.expect("the session is running"));
                }
                for cmd in self.store.tick(Utc::now()) {
                    self.link.cmds.send(cmd).unwrap();
                }
            }
        })
        .await;
        assert!(result.is_ok(), "timed out waiting until {what}");
    }

    fn send_all(&mut self, cmds: Vec<Cmd>) {
        for cmd in cmds {
            self.link.cmds.send(cmd).unwrap();
        }
    }

    /// Starts a new session for this app's store, as after a restart of the connection.
    fn reconnect(&mut self, client: Client, ws: Uuid) {
        self.link = session::start(&tokio::runtime::Handle::current(), client, ws);
    }

    /// Ends the session, as when the network goes.
    fn disconnect(&mut self) {
        let (cmds, _) = tokio::sync::mpsc::unbounded_channel();
        let (_, updates) = tokio::sync::mpsc::unbounded_channel();
        self.link = Link { cmds, updates };
    }

    /// Takes updates until `done` holds.
    async fn until(&mut self, what: &str, done: impl Fn(&Store) -> bool) {
        let result = tokio::time::timeout(WAIT, async {
            while !done(&self.store) {
                self.take_one().await;
            }
        })
        .await;
        assert!(result.is_ok(), "timed out waiting until {what}");
    }

    async fn live(&mut self) {
        self.until("live", |s| s.writable()).await;
    }

    fn begin(&mut self, op: Op) {
        let cmd = self.store.begin(op, Utc::now()).expect("allowed");
        self.link.cmds.send(cmd).unwrap();
    }

    /// Sends what the store asked for, if anything (a page of messages, a typing frame).
    fn send(&mut self, cmd: Option<Cmd>) {
        if let Some(cmd) = cmd {
            self.link.cmds.send(cmd).unwrap();
        }
    }

    fn bodies(&self, channel: Uuid) -> Vec<String> {
        self.store.messages(channel).unwrap_or_default().into_iter().map(|m| m.record.body).collect()
    }

    fn title(&self, task: Uuid) -> Option<String> {
        self.store.shown().and_then(|s| s.tasks.get(&task)).map(|t| t.title.clone())
    }

    fn lane_titles(&self, project: Uuid, lane: usize) -> Vec<String> {
        let s = self.store.shown().unwrap();
        query::board(s, project, &Default::default(), None)[lane].cards.iter().map(|t| t.title.clone()).collect()
    }
}

fn settled(s: &Store) -> bool {
    s.pending_count() == 0
}

fn new_task(id: Uuid, project: Uuid, lane: Uuid, title: &str) -> Op {
    Op::CreateTask(NewTask {
        id,
        project_id: project,
        lane_id: lane,
        title: title.into(),
        notes: String::new(),
        kind: TaskKind::Task,
        priority: Priority::NoPriority,
        due_date: None,
        module_id: None,
        label_ids: vec![],
        assignee_id: None,
        on_top: true,
    })
}

#[tokio::test]
async fn two_apps_stay_in_sync() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, web, "todo").await;
    let doing = w.lane(&w.owner, web, "doing").await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let mut a = App::start(w.owner.clone(), w.ws);
    let mut b = App::start(member, w.ws);
    a.live().await;
    b.live().await;

    // A creates a task: it shows in A at once, before the server has answered.
    let t1 = Uuid::new_v4();
    a.begin(new_task(t1, web, todo, "Header ترويسة"));
    assert_eq!(a.title(t1).as_deref(), Some("Header ترويسة"));
    let t2 = Uuid::new_v4();
    a.begin(new_task(t2, web, todo, "Footer"));
    b.until("B sees both tasks", |s| s.shown().is_some_and(|x| x.tasks.len() == 2)).await;

    // B moves the first one; A renames the second, at the same time.
    b.begin(Op::MoveTask { id: t1, lane_id: doing, after: None, before: None });
    let patch = TaskPatch { title: Some("Footer v2".into()), ..Default::default() };
    a.begin(Op::UpdateTask { id: t2, patch });
    a.until("A has B's move and its own rename settled", |s| {
        settled(s) && s.shown().is_some_and(|x| x.tasks[&t1].lane_id == doing)
    })
    .await;
    b.until("B has A's rename and its own move settled", |s| {
        settled(s) && s.shown().is_some_and(|x| x.tasks[&t2].title == "Footer v2")
    })
    .await;
    assert_eq!(a.store.shown().unwrap().tasks, b.store.shown().unwrap().tasks, "the two apps show the same");
    assert_eq!(a.lane_titles(web, 2), ["Header ترويسة"]);
    let numbers: Vec<i64> = a.store.shown().unwrap().tasks.values().map(|t| t.number).collect();
    assert!(numbers.iter().all(|n| *n > 0), "the server numbered them");
}

#[tokio::test]
async fn a_refused_change_is_taken_back() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, web, "todo").await;
    let task = id(&w.task(&w.owner, todo, web, "Header").await);
    let mut a = App::start(w.owner.clone(), w.ws);
    a.live().await;
    a.begin(Op::UpdateTask { id: task, patch: TaskPatch { title: Some("   ".into()), ..Default::default() } });
    assert_eq!(a.title(task).as_deref(), Some(""));
    a.until("the refusal came back", settled).await;
    assert_eq!(a.title(task).as_deref(), Some("Header"));
    let notices = a.store.take_notices();
    assert!(matches!(&notices[..], [Notice::Refused { .. }]), "{notices:?}");
}

#[tokio::test]
async fn a_stale_notes_save_keeps_both_texts() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, web, "todo").await;
    let task = id(&w.task(&w.owner, todo, web, "Header").await);
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let mut a = App::start(w.owner.clone(), w.ws);
    let mut b = App::start(member, w.ws);
    a.live().await;
    b.live().await;
    let notes = |text: &str| TaskPatch { notes: Some(text.into()), notes_version: Some(0), ..Default::default() };
    a.begin(Op::UpdateTask { id: task, patch: notes("A's notes") });
    a.until("A's save settled", settled).await;
    b.begin(Op::UpdateTask { id: task, patch: notes("ملاحظات B") });
    b.until("B's save came back", settled).await;
    let notices = b.store.take_notices();
    assert_eq!(
        notices,
        vec![Notice::NotesConflict {
            task, mine: "ملاحظات B".into(), theirs: "A's notes".into(), theirs_version: 1
        }]
    );
    b.until("B shows A's notes", |s| s.shown().is_some_and(|x| x.tasks[&task].notes == "A's notes")).await;
}

#[tokio::test]
async fn an_app_catches_up_after_its_connection_comes_back() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let todo = w.lane(&w.owner, web, "todo").await;
    let (member, _) = w.join("Mia Member", "member", &[]).await;
    let mut b = App::start(member.clone(), w.ws);
    b.live().await;
    let head = b.store.replica().unwrap().head_seq;
    b.disconnect();
    // While B is away, work goes on.
    let task = id(&w.task(&w.owner, todo, web, "While you were away").await);
    w.owner.patch::<_, Value>(&format!("/tasks/{task}"), &json!({ "priority": "high" })).await.unwrap();
    b.reconnect(member, w.ws);
    b.until("B caught up", |s| s.shown().is_some_and(|x| x.tasks.contains_key(&task))).await;
    let shown = b.store.shown().unwrap();
    assert!(shown.head_seq > head);
    assert_eq!(shown.tasks[&task].priority, Priority::High);
}

#[tokio::test]
async fn a_deactivated_person_is_signed_out() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let mut b = App::start(member, w.ws);
    b.live().await;
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/members/{member_id}/deactivate", w.ws), &json!({}))
        .await
        .unwrap();
    b.until("signed out", |s| *s.conn() == Conn::SignedOut).await;
    assert!(!b.store.writable());
}

/// The owner's day with people, from the app: an invite link, the guest who uses it, their
/// project role, a reset link, deactivation, the audit log, and the owner's own account.
#[tokio::test]
async fn people_and_access_are_managed_from_the_app() {
    let w = World::new().await;
    let web = id(&w.project(&w.owner, "Website").await);
    let mut a = App::start(w.owner.clone(), w.ws);
    a.live().await;
    let shown = |a: &App| a.store.shown().unwrap().clone();

    // An invite link, shown once; the list follows by event.
    let made = a
        .call(Call::CreateInvite {
            role: WorkspaceRole::Guest,
            projects: vec![InviteProjectRecord { project_id: web, role: ProjectRole::Viewer }],
            max_uses: 1,
        })
        .await
        .unwrap();
    let invite = id(&made);
    let link: MadeLink = serde_json::from_value(made).unwrap();
    a.until("the invite is listed", |s| s.shown().is_some_and(|x| x.invites.contains_key(&invite))).await;
    let joined: Value = w
        .anon()
        .post(
            &format!("/invites/{}/accept", link.token),
            &json!({ "name": "نورة", "email": "noura@example.com", "password": PASSWORD }),
        )
        .await
        .unwrap();
    let noura = id(&joined["user"]);
    let guest = w.anon().with_token(joined["token"].as_str().unwrap());
    a.until("the guest joined and the invite is used", |s| {
        s.shown().is_some_and(|x| x.people.contains_key(&noura) && x.invites[&invite].uses == 1)
    })
    .await;
    assert!(query::open_invites(&shown(&a), Utc::now()).is_empty());

    // Their project role, from the access tab.
    a.begin(Op::SetProjectMember { project_id: web, user: noura, role: ProjectRole::Editor });
    a.until("the new role settled", settled).await;
    assert_eq!(query::level_of(&shown(&a), noura, web), ob_shared::access::Level::Edit);
    let rows: Vec<Value> = w.owner.get(&format!("/projects/{web}/members")).await.unwrap();
    assert!(rows.iter().any(|r| r["user_id"] == noura.to_string() && r["role"] == "editor"));

    // A reset link works once.
    let reset: MadeLink = serde_json::from_value(a.call(Call::ResetLink { user: noura }).await.unwrap()).unwrap();
    let anon = w.anon();
    anon.use_reset(&reset.token, "a brand new secret").await.unwrap();
    assert!(anon.use_reset(&reset.token, "another new secret").await.is_err(), "used");

    // Deactivated: signed out and shown so at once; reactivated.
    a.begin(Op::Deactivate { user: noura });
    assert!(shown(&a).people[&noura].deactivated);
    a.until("deactivation settled", settled).await;
    assert_eq!(guest.get::<Value>("/me").await.unwrap_err().status(), Some(401));
    a.begin(Op::Reactivate { user: noura });
    a.until("reactivation settled", settled).await;
    assert!(!shown(&a).people[&noura].deactivated);

    // The audit log says what happened, newest first.
    let rows: Vec<AuditRow> = serde_json::from_value(a.call(Call::Audit { before: None }).await.unwrap()).unwrap();
    let texts: Vec<String> = rows.iter().take(6).map(|r| r.text(&shown(&a))).collect();
    assert_eq!(
        texts,
        [
            "Reactivated نورة",
            "Deactivated نورة; 0 open tasks unassigned",
            "Created a password reset link for نورة",
            "Set نورة to editor on Website",
            "Joined as guest with invite from Olivia Owner",
            "Created a guest invite (WEB)",
        ]
    );
    let older: Vec<AuditRow> =
        serde_json::from_value(a.call(Call::Audit { before: Some(rows[0].id) }).await.unwrap()).unwrap();
    assert_eq!(older[0].id, rows[1].id, "paging back from a row");

    // The owner's own account: name, sessions, password.
    a.begin(Op::Rename { name: "Olivia O.".into() });
    a.until("the rename settled", settled).await;
    assert_eq!(query::me(&shown(&a)).unwrap().name, "Olivia O.");
    let other = w.anon().login("owner@example.com", PASSWORD, "Windows PC · OpenBoard Online").await.unwrap();
    let sessions: Vec<SessionRow> = serde_json::from_value(a.call(Call::Sessions).await.unwrap()).unwrap();
    assert_eq!(sessions.iter().filter(|s| s.current).count(), 1);
    assert!(sessions.iter().any(|s| s.label == "Windows PC · OpenBoard Online"));
    let wrong = a.call(Call::ChangePassword { current: "not it at all".into(), new: "a new password 1".into() }).await;
    assert_eq!(wrong.unwrap_err().to_string(), "The current password is wrong.");
    a.call(Call::ChangePassword { current: PASSWORD.into(), new: "a new password 1".into() }).await.unwrap();
    let other = w.anon().with_token(other.token);
    assert_eq!(other.get::<Value>("/me").await.unwrap_err().status(), Some(401), "other sessions end");
    assert!(a.store.writable(), "this one stays");
}

/// A guest's app follows what is done to them: a new project with its people, a new role, and
/// a project taken away.
#[tokio::test]
async fn a_guests_app_follows_their_access() {
    let w = World::new().await;
    let web = id(&w.private_project(&w.owner, "Website").await);
    let home = id(&w.private_project(&w.owner, "Home").await);
    let (_, lina) = w.join("Lina Member", "member", &[(web, "manager")]).await;
    let (noura, noura_id) = w.join("Noura Guest", "guest", &[(home, "viewer")]).await;
    let mut g = App::start(noura, w.ws);
    g.live().await;
    assert!(!g.store.shown().unwrap().people.contains_key(&lina));
    w.owner
        .put::<_, Value>(&format!("/projects/{web}/members/{noura_id}"), &json!({ "role": "editor" }))
        .await
        .unwrap();
    g.until("Website and Lina show", |s| {
        s.shown().is_some_and(|x| x.projects.contains_key(&web) && x.people.contains_key(&lina))
    })
    .await;
    assert!(query::assignable(g.store.shown().unwrap(), web).iter().any(|p| p.id == lina));
    w.owner.delete(&format!("/projects/{web}/members/{noura_id}")).await.unwrap();
    g.until("Website and Lina went", |s| {
        s.shown().is_some_and(|x| !x.projects.contains_key(&web) && !x.people.contains_key(&lina))
    })
    .await;
    w.owner
        .patch::<_, Value>(&format!("/workspaces/{}/members/{noura_id}", w.ws), &json!({ "role": "member" }))
        .await
        .unwrap();
    g.until("a member sees Lina again", |s| s.shown().is_some_and(|x| x.people.contains_key(&lina))).await;
    assert_eq!(query::my_role(g.store.shown().unwrap()), Some(WorkspaceRole::Member));
}

/// Two people chat from their apps: a channel, a message with a mention, typing, reading, an
/// edit and a deletion, a direct message, and who is online.
#[tokio::test]
async fn two_apps_chat() {
    let w = World::new().await;
    let owner_id = w.owner_id;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let mut a = App::start(w.owner.clone(), w.ws);
    let mut b = App::start(member, w.ws);
    a.live().await;
    b.live().await;
    a.until("Mia shows online", |s| s.is_online(member_id)).await;
    b.until("the owner shows online", |s| s.is_online(owner_id)).await;

    let general = Uuid::new_v4();
    let new = NewChannel {
        id: general,
        kind: ChannelKind::Public,
        name: "General".into(),
        topic: "News".into(),
        members: vec![],
    };
    a.begin(Op::CreateChannel(new));
    let nothing = a.store.load_messages(general);
    assert_eq!(nothing, None);
    assert_eq!(a.store.messages(general), Some(vec![]), "a channel being made has nothing to fetch");
    a.until("made", settled).await;
    b.until("Mia has #general", |s| s.shown().is_some_and(|x| x.channels.contains_key(&general))).await;
    let cmd = b.store.load_messages(general);
    assert!(cmd.is_some());
    b.send(cmd);
    b.until("Mia's page came", |s| s.messages(general).is_some()).await;

    // The owner types, then posts a mention of Mia: her open channel shows it, with the badge.
    let typing = a.store.typing(general, Utc::now());
    assert!(typing.is_some());
    a.send(typing);
    b.until("the owner shows typing", |s| s.typing_in(general, Utc::now()) == [owner_id]).await;
    let hello = Uuid::new_v4();
    a.begin(Op::PostMessage {
        id: hello,
        channel_id: general,
        body: format!("{} hello", person_mention(member_id, "Mia")),
    });
    b.until("the message came", |s| s.messages(general).is_some_and(|ms| ms.len() == 1)).await;
    assert!(b.store.typing_in(general, Utc::now()).is_empty(), "their message ends their typing");
    assert_eq!(chat::unread(b.store.shown().unwrap(), general), (1, 1));
    a.until("the owner's message settled", settled).await;
    assert_eq!(chat::unread(a.store.shown().unwrap(), general), (0, 0), "posting reads the channel");

    // Mia reads it, then the owner edits and deletes their message.
    b.begin(Op::MarkRead { channel_id: general, seq: 1 });
    b.until("read", |s| settled(s) && chat::unread(s.replica().unwrap(), general) == (0, 0)).await;
    let cmd = a.store.load_messages(general);
    a.send(cmd);
    a.until("the owner's page came", |s| s.messages(general).is_some_and(|ms| ms.len() == 1)).await;
    a.begin(Op::EditMessage { id: hello, channel_id: general, body: "hello, all".into() });
    b.until("the edit came", |s| s.messages(general).is_some_and(|ms| ms[0].record.edited_at.is_some())).await;
    assert_eq!(b.bodies(general), ["hello, all"]);
    a.until("the edit settled", settled).await;
    a.begin(Op::DeleteMessage { id: hello, channel_id: general });
    b.until("the deletion came", |s| s.messages(general).is_some_and(|ms| ms[0].record.deleted_at.is_some())).await;
    assert_eq!(b.bodies(general), [""]);

    // Mia opens a direct message with the owner; it reaches the owner with its two people, and
    // her message counts as unread there without the conversation open.
    let dm = Uuid::new_v4();
    b.begin(Op::OpenDm { id: dm, user: owner_id });
    b.until("opened", settled).await;
    a.until("the owner has it", |s| s.shown().and_then(|x| chat::dm_with(x, member_id)).is_some_and(|c| c.id == dm))
        .await;
    assert_eq!(chat::title(a.store.shown().unwrap(), &a.store.shown().unwrap().channels[&dm]), "Mia Member");
    b.begin(Op::PostMessage { id: Uuid::new_v4(), channel_id: dm, body: "got a minute?".into() });
    a.until("unread in the DM", |s| s.shown().is_some_and(|x| chat::unread(x, dm) == (1, 0))).await;

    // Mia's app closes: she goes away.
    b.disconnect();
    a.until("Mia shows away", |s| !s.is_online(member_id)).await;
}

#[tokio::test]
async fn two_apps_edit_a_page() {
    let w = World::new().await;
    let owner_id = w.owner_id;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let mut a = App::start(w.owner.clone(), w.ws);
    let mut b = App::start(member.clone(), w.ws);
    a.live().await;
    b.live().await;

    let doc = Uuid::new_v4();
    let new = NewDoc { id: doc, project_id: None, parent_id: None, title: "Handbook".into(), content: String::new() };
    a.begin(Op::CreateDoc(new));
    a.until("made", settled).await;
    b.until("Mia has the page", |s| s.shown().is_some_and(|x| x.docs.contains_key(&doc))).await;

    // The owner types: Mia sees the text within two seconds, and who is typing it.
    assert!(a.store.start_editing(doc, Utc::now()));
    let started = std::time::Instant::now();
    let cmds = a.store.type_doc(doc, "# Handbook\n\nكيف نعمل".into(), Utc::now());
    a.send_all(cmds);
    b.until("Mia sees the owner's text", |s| {
        s.live_text(doc, Utc::now()).is_some_and(|l| l.content == "# Handbook\n\nكيف نعمل" && l.user == owner_id)
    })
    .await;
    assert!(started.elapsed() < Duration::from_secs(2), "took {:?}", started.elapsed());
    assert!(!b.store.start_editing(doc, Utc::now()), "one editor at a time");
    // It is saved after a pause, and reaches Mia as the page's text.
    a.until_ticking("saved", |s| s.doc_editing(doc).is_some_and(|e| e.state(true) == SaveState::Saved(2))).await;
    b.until("Mia has the saved text", |s| s.shown().is_some_and(|x| x.docs[&doc].content == "# Handbook\n\nكيف نعمل"))
        .await;
    // The owner leaves the page: Mia may edit.
    let cmds = a.store.stop_editing(doc, Utc::now());
    a.send_all(cmds);
    b.until("free", |s| s.shown().is_some_and(|x| !x.leases.contains_key(&doc))).await;
    assert!(b.store.live_text(doc, Utc::now()).is_none());

    // A forced conflict: Mia types while away; the owner saves meanwhile. Both texts are kept.
    assert!(b.store.start_editing(doc, Utc::now()));
    b.disconnect();
    b.store.receive(Update::Status(Conn::Offline { reason: "test".into(), retry_in_secs: 1 }), Utc::now());
    let typed = b.store.type_doc(doc, "# Handbook\n\nكيف نعمل\n\nMia's line".into(), Utc::now());
    assert!(typed.is_empty(), "nothing goes out offline");
    w.owner
        .put::<_, Value>(
            &format!("/docs/{doc}/content"),
            &json!({ "base_version": 2, "content": "# Handbook\n\nThe owner's rewrite" }),
        )
        .await
        .unwrap();
    b.reconnect(member, w.ws);
    b.until_ticking("the conflict", |s| s.notices().iter().any(|n| matches!(n, Notice::DocConflict { .. }))).await;
    let notices = b.store.take_notices();
    let conflict = notices.iter().find_map(|n| match n {
        Notice::DocConflict { doc: d, mine, theirs, theirs_version, by } if *d == doc => {
            Some((mine.clone(), theirs.clone(), *theirs_version, *by))
        }
        _ => None,
    });
    let (mine, theirs, version, by) = conflict.unwrap_or_else(|| panic!("a conflict, got {notices:?}"));
    assert_eq!(mine, "# Handbook\n\nكيف نعمل\n\nMia's line");
    assert_eq!((theirs.as_str(), version, by), ("# Handbook\n\nThe owner's rewrite", 3, Some(owner_id)));
    let saved = b.store.shown().unwrap().docs[&doc].content.clone();
    assert_eq!(saved, theirs, "nothing changed on the server");
    // Mia keeps both, hers below theirs.
    let cmds = b.store.settle_conflict(doc, Settle::Both, &mine, &theirs, version, Utc::now());
    b.send_all(cmds);
    let both = "# Handbook\n\nThe owner's rewrite\n\n# Handbook\n\nكيف نعمل\n\nMia's line";
    a.until("the owner has both texts", |s| s.shown().is_some_and(|x| x.docs[&doc].content == both)).await;
    b.until_ticking("Mia's saved", |s| s.doc_editing(doc).is_some_and(|e| e.state(true) == SaveState::Saved(4))).await;
    let revisions: Vec<Value> = w.owner.get(&format!("/docs/{doc}/revisions")).await.unwrap();
    assert_eq!(revisions[0]["actor_id"], json!(member_id));
    assert_eq!(revisions[0]["content"], both);
}
