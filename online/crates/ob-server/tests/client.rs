//! M2: the desktop client's state, driven against a real server without a window. Each `App` is
//! what one running app keeps: its store and its live session.
mod common;

use std::time::Duration;

use chrono::Utc;
use common::{World, id};
use ob_client::ops::{NewTask, Op, TaskPatch};
use ob_client::query;
use ob_client::session::{self, Link};
use ob_client::store::{Conn, Notice, Store};
use ob_sdk::Client;
use ob_shared::model::{Priority, TaskKind};
use serde_json::{Value, json};
use uuid::Uuid;

const WAIT: Duration = Duration::from_secs(10);

struct App {
    store: Store,
    link: Link,
}

impl App {
    fn start(client: Client, ws: Uuid) -> Self {
        Self { store: Store::new(), link: session::start(&tokio::runtime::Handle::current(), client, ws) }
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
                let update = self.link.updates.recv().await.expect("the session is running");
                for cmd in self.store.receive(update, Utc::now()) {
                    self.link.cmds.send(cmd).unwrap();
                }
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

    fn title(&self, task: Uuid) -> Option<String> {
        self.store.shown().and_then(|s| s.tasks.get(&task)).map(|t| t.title.clone())
    }

    fn lane_titles(&self, project: Uuid, lane: usize) -> Vec<String> {
        let s = self.store.shown().unwrap();
        query::board(s, project, &Default::default())[lane].cards.iter().map(|t| t.title.clone()).collect()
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
