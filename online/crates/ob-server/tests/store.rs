//! M1.5: the Mac app's store tests, ported under their old names to the API, plus the new rules
//! of a shared server. Cycles are not part of OpenBoard Online; the parts of the old tests that
//! went through export and import check a fresh read instead (import has its own tests).
mod common;

use common::{World, id};
use ob_sdk::{Client, SdkError};
use serde_json::{Value, json};
use uuid::Uuid;

struct Store {
    w: World,
}

impl Store {
    async fn new() -> Self {
        Self { w: World::new().await }
    }

    fn c(&self) -> &Client {
        &self.w.owner
    }

    async fn create_project(&self, name: &str) -> Result<Value, SdkError> {
        self.c().post(&format!("/workspaces/{}/projects", self.w.ws), &json!({ "name": name })).await
    }

    async fn create_project_from(&self, body: Value) -> Result<Value, SdkError> {
        self.c().post(&format!("/workspaces/{}/projects", self.w.ws), &body).await
    }

    async fn projects(&self, archived: bool) -> Vec<Value> {
        self.c().get(&format!("/workspaces/{}/projects?archived={archived}", self.w.ws)).await.unwrap()
    }

    async fn update_project(&self, project: &Value, patch: Value) -> Result<Value, SdkError> {
        self.c().patch(&format!("/projects/{}", id(project)), &patch).await
    }

    async fn lanes(&self, project: &Value) -> Vec<Value> {
        self.w.lanes(self.c(), id(project)).await
    }

    async fn lane(&self, project: &Value, status: &str) -> Value {
        self.lanes(project).await.into_iter().find(|l| l["status"] == status).unwrap()
    }

    async fn lane_names(&self, project: &Value) -> Vec<String> {
        self.lanes(project).await.iter().map(|l| l["name"].as_str().unwrap().to_string()).collect()
    }

    async fn create_task(&self, lane: &Value, title: &str, on_top: bool) -> Result<Value, SdkError> {
        self.c()
            .post(
                &format!("/projects/{}/tasks", lane["project_id"].as_str().unwrap()),
                &json!({ "lane_id": lane["id"], "title": title, "on_top": on_top }),
            )
            .await
    }

    async fn tasks(&self, project: &Value) -> Vec<Value> {
        self.c().get(&format!("/projects/{}/tasks", id(project))).await.unwrap()
    }

    async fn task(&self, task: &Value) -> Value {
        self.c().get(&format!("/tasks/{}", id(task))).await.unwrap()
    }

    async fn update_task(&self, task: &Value, patch: Value) -> Result<Value, SdkError> {
        self.c().patch(&format!("/tasks/{}", id(task)), &patch).await
    }

    async fn titles_in(&self, lane: &Value) -> Vec<String> {
        let project: Value = json!({ "id": lane["project_id"] });
        self.tasks(&project)
            .await
            .iter()
            .filter(|t| t["lane_id"] == lane["id"])
            .map(|t| t["title"].as_str().unwrap().to_string())
            .collect()
    }

    async fn move_task(
        &self,
        task: &Value,
        lane: &Value,
        after: Option<&Value>,
        before: Option<&Value>,
    ) -> Result<Value, SdkError> {
        self.c()
            .post(
                &format!("/tasks/{}/move", id(task)),
                &json!({ "lane_id": lane["id"], "after": after.map(id), "before": before.map(id) }),
            )
            .await
    }

    async fn history(&self, task: &Value) -> Vec<(String, String, String)> {
        let rows: Vec<Value> = self.c().get(&format!("/tasks/{}/history", id(task))).await.unwrap();
        rows.iter()
            .map(|c| {
                (
                    c["field"].as_str().unwrap().to_string(),
                    c["old_value"].as_str().unwrap().to_string(),
                    c["new_value"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }

    async fn search(&self, q: &str) -> Value {
        let q: String = q.bytes().map(|b| format!("%{b:02X}")).collect();
        self.c().get(&format!("/workspaces/{}/search?q={q}&limit=10", self.w.ws)).await.unwrap()
    }

    async fn search_titles(&self, q: &str) -> Vec<String> {
        let r = self.search(q).await;
        r["tasks"].as_array().unwrap().iter().map(|t| t["title"].as_str().unwrap().to_string()).collect()
    }

    async fn pins(&self, project: &Value) -> Vec<Value> {
        self.c().get(&format!("/projects/{}/pins", id(project))).await.unwrap()
    }

    async fn pin(&self, kind: &str, item: Uuid) -> Result<Value, SdkError> {
        self.c().post(&format!("/workspaces/{}/pins", self.w.ws), &json!({ "kind": kind, "item_id": item })).await
    }
}

fn names(projects: &[Value]) -> Vec<String> {
    projects.iter().map(|p| p["name"].as_str().unwrap().to_string()).collect()
}

fn invalid(r: Result<Value, SdkError>) -> bool {
    r.unwrap_err().status() == Some(422)
}

fn row(f: &str, o: &str, n: &str) -> (String, String, String) {
    (f.to_string(), o.to_string(), n.to_string())
}

#[tokio::test]
async fn creates_and_lists_projects_in_order() {
    let s = Store::new().await;
    s.create_project("  Website ").await.unwrap();
    s.create_project("Book").await.unwrap();
    assert_eq!(names(&s.projects(false).await), ["Website", "Book"]);
}

#[tokio::test]
async fn new_project_gets_default_lanes() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let shape: Vec<(String, String)> = s
        .lanes(&p)
        .await
        .iter()
        .map(|l| (l["name"].as_str().unwrap().to_string(), l["status"].as_str().unwrap().to_string()))
        .collect();
    let expected = [("Backlog", "backlog"), ("To Do", "todo"), ("In Progress", "doing"), ("Done", "done")];
    assert_eq!(shape, expected.map(|(a, b)| (a.to_string(), b.to_string())));
}

#[tokio::test]
async fn rejects_blank_names_and_titles() {
    let s = Store::new().await;
    assert!(invalid(s.create_project("  ").await));
    let p = s.create_project("Website").await.unwrap();
    let todo = s.lane(&p, "todo").await;
    assert!(invalid(s.create_task(&todo, "", true).await));
    assert!(invalid(s.c().patch(&format!("/lanes/{}", id(&todo)), &json!({ "name": " " })).await));
    assert!(invalid(s.update_project(&p, json!({ "name": " " })).await));
}

#[tokio::test]
async fn new_tasks_go_on_top_with_the_lane_status() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let backlog = s.lane(&p, "backlog").await;
    let first = s.create_task(&backlog, "First", true).await.unwrap();
    s.create_task(&backlog, "Second", true).await.unwrap();
    assert_eq!(first["lane_id"], backlog["id"]);
    assert_eq!(first["priority"], "none");
    assert_eq!(first["completed_at"], Value::Null);
    assert_eq!(s.titles_in(&backlog).await, ["Second", "First"]);
}

#[tokio::test]
async fn create_task_in_unknown_lane_fails() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let missing = json!({ "id": Uuid::new_v4(), "project_id": p["id"] });
    let err = s.create_task(&missing, "Task", true).await.unwrap_err();
    assert_eq!((err.status(), err.code()), (Some(422), Some("invalid")));
}

#[tokio::test]
async fn moving_a_task_sets_status_order_and_completion() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let todo = s.lane(&p, "todo").await;
    let done = s.lane(&p, "done").await;
    let a = s.create_task(&todo, "A", true).await.unwrap();
    let shipped = s.create_task(&done, "Shipped", true).await.unwrap();

    let moved = s.move_task(&a, &done, Some(&shipped), None).await.unwrap();
    assert_eq!(moved["lane_id"], done["id"]);
    assert!(moved["completed_at"].is_string());
    assert_eq!(s.titles_in(&done).await, ["Shipped", "A"]);

    let back = s.move_task(&a, &todo, None, None).await.unwrap();
    assert_eq!(back["lane_id"], todo["id"]);
    assert_eq!(back["completed_at"], Value::Null);
    assert_eq!(s.titles_in(&todo).await, ["A"]);
}

#[tokio::test]
async fn reorders_within_a_lane() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let todo = s.lane(&p, "todo").await;
    let mut made = Vec::new();
    for title in ["C", "B", "A"] {
        made.push(s.create_task(&todo, title, true).await.unwrap());
    }
    let (c, a) = (&made[0], &made[2]);
    s.move_task(a, &todo, Some(c), None).await.unwrap();
    assert_eq!(s.titles_in(&todo).await, ["B", "C", "A"]);
    // Moving after the last one again changes nothing.
    s.move_task(a, &todo, Some(c), None).await.unwrap();
    assert_eq!(s.titles_in(&todo).await, ["B", "C", "A"]);
}

#[tokio::test]
async fn tasks_cannot_move_to_another_projects_lane() {
    let s = Store::new().await;
    let website = s.create_project("Website").await.unwrap();
    let book = s.create_project("Book").await.unwrap();
    let task = s.create_task(&s.lane(&website, "todo").await, "A", true).await.unwrap();
    assert!(invalid(s.move_task(&task, &s.lane(&book, "todo").await, None, None).await));
}

#[tokio::test]
async fn set_task_status_moves_to_the_first_matching_lane() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let task = s.create_task(&s.lane(&p, "backlog").await, "A", true).await.unwrap();
    let done: Value = s.c().post(&format!("/tasks/{}/status", id(&task)), &json!({ "status": "done" })).await.unwrap();
    assert_eq!(done["lane_id"], s.lane(&p, "done").await["id"]);
    assert!(done["completed_at"].is_string());

    let in_progress = s.lane(&p, "doing").await;
    let todo = s.lane(&p, "todo").await;
    s.c().delete(&format!("/lanes/{}?move_to={}", id(&in_progress), id(&todo))).await.unwrap();
    assert!(invalid(s.c().post(&format!("/tasks/{}/status", id(&task)), &json!({ "status": "doing" })).await));
}

#[tokio::test]
async fn new_lanes_go_before_done_and_never_become_a_second_backlog() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let path = format!("/projects/{}/lanes", id(&p));
    s.c().post::<_, Value>(&path, &json!({ "name": "Review", "status": "doing" })).await.unwrap();
    s.c().post::<_, Value>(&path, &json!({ "name": "Released", "status": "done" })).await.unwrap();
    assert_eq!(s.lane_names(&p).await, ["Backlog", "To Do", "In Progress", "Review", "Done", "Released"]);
    assert!(invalid(s.c().post(&path, &json!({ "name": "Ideas", "status": "backlog" })).await));
    let backlog = s.lane(&p, "backlog").await;
    assert!(invalid(s.c().patch(&format!("/lanes/{}", id(&backlog)), &json!({ "status": "todo" })).await));
}

#[tokio::test]
async fn moving_a_lane_keeps_the_backlog_first() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let done = s.lane(&p, "done").await;
    let todo = s.lane(&p, "todo").await;
    s.c().post::<_, Value>(&format!("/lanes/{}/move", id(&done)), &json!({ "before": id(&todo) })).await.unwrap();
    assert_eq!(s.lane_names(&p).await, ["Backlog", "Done", "To Do", "In Progress"]);
    // Asked for the very top, a board lane still lands after the backlog.
    let doing = s.lane(&p, "doing").await;
    s.c().post::<_, Value>(&format!("/lanes/{}/move", id(&doing)), &json!({})).await.unwrap();
    assert_eq!(s.lane_names(&p).await, ["Backlog", "In Progress", "Done", "To Do"]);
    let backlog = s.lane(&p, "backlog").await;
    assert!(invalid(s.c().post(&format!("/lanes/{}/move", id(&backlog)), &json!({ "after": id(&todo) })).await));
}

#[tokio::test]
async fn lane_status_change_updates_its_tasks() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let review: Value = s
        .c()
        .post(&format!("/projects/{}/lanes", id(&p)), &json!({ "name": "Review", "status": "doing" }))
        .await
        .unwrap();
    let task = s.create_task(&review, "A", true).await.unwrap();
    assert_eq!(task["completed_at"], Value::Null);
    s.c().patch::<_, Value>(&format!("/lanes/{}", id(&review)), &json!({ "status": "done" })).await.unwrap();
    let updated = s.task(&task).await;
    assert!(updated["completed_at"].is_string());
    let review = s.lanes(&p).await.into_iter().find(|l| l["name"] == "Review").unwrap();
    assert_eq!(review["status"], "done");
}

#[tokio::test]
async fn deleting_a_lane_moves_its_tasks() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let todo = s.lane(&p, "todo").await;
    let doing = s.lane(&p, "doing").await;
    s.create_task(&todo, "Planned", true).await.unwrap();
    s.create_task(&doing, "Started", true).await.unwrap();

    s.c().delete(&format!("/lanes/{}?move_to={}", id(&doing), id(&todo))).await.unwrap();

    assert_eq!(s.titles_in(&todo).await, ["Planned", "Started"]);
    assert!(s.tasks(&p).await.iter().all(|t| t["lane_id"] == todo["id"]));
    assert_eq!(s.lane_names(&p).await, ["Backlog", "To Do", "Done"]);
    let backlog = s.lane(&p, "backlog").await;
    let err = s.c().delete(&format!("/lanes/{}?move_to={}", id(&backlog), id(&todo))).await.unwrap_err();
    assert_eq!(err.status(), Some(422));
    let err = s.c().delete(&format!("/lanes/{}?move_to={}", id(&todo), id(&todo))).await.unwrap_err();
    assert_eq!(err.status(), Some(422));
}

#[tokio::test]
async fn deleting_a_project_deletes_its_lanes_and_tasks() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let task = s.create_task(&s.lane(&p, "todo").await, "Draft", true).await.unwrap();
    s.c().delete(&format!("/projects/{}", id(&p))).await.unwrap();
    assert!(s.projects(true).await.is_empty());
    let lanes: i64 = sqlx::query_scalar("SELECT count(*) FROM lane").fetch_one(s.w.server.pool()).await.unwrap();
    assert_eq!(lanes, 0);
    assert_eq!(s.c().delete(&format!("/tasks/{}", id(&task))).await.unwrap_err().status(), Some(404));
}

#[tokio::test]
async fn update_task_saves_edits_but_not_lane_or_status() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let task = s.create_task(&s.lane(&p, "todo").await, "Draft", true).await.unwrap();
    let saved = s
        .update_task(
            &task,
            json!({
                "title": " Final copy ", "notes": "Two pages", "notes_version": 0, "priority": "high",
                "due_date": "2026-11-20", "lane_id": Uuid::new_v4(), "status": "done",
            }),
        )
        .await
        .unwrap();
    assert_eq!(saved["title"], "Final copy");
    assert_eq!(saved["priority"], "high");
    assert_eq!(saved["due_date"], "2026-11-20");
    assert_eq!((saved["lane_id"].clone(), saved["completed_at"].clone()), (task["lane_id"].clone(), Value::Null));
    assert!(invalid(s.update_task(&task, json!({ "due_date": "2026-02-30" })).await));
}

#[tokio::test]
async fn archived_projects_are_listed_only_when_asked() {
    let s = Store::new().await;
    s.create_project("Active").await.unwrap();
    let archived = s.create_project("Archived").await.unwrap();
    s.c().post::<_, Value>(&format!("/projects/{}/archive", id(&archived)), &json!({})).await.unwrap();
    assert_eq!(s.projects(false).await.len(), 1);
    assert_eq!(s.projects(true).await.len(), 2);
}

#[tokio::test]
async fn projects_get_unique_keys_and_task_numbers_are_never_reused() {
    let s = Store::new().await;
    let first = s.create_project("Website").await.unwrap();
    let second = s.create_project("Web").await.unwrap();
    assert_eq!((first["key"].as_str(), second["key"].as_str()), (Some("WEB"), Some("WEB2")));
    assert_ne!(first["color"], second["color"]);

    let todo = s.lane(&first, "todo").await;
    let one = s.create_task(&todo, "One", false).await.unwrap();
    let two = s.create_task(&todo, "Two", false).await.unwrap();
    assert_eq!((one["number"].as_i64(), two["number"].as_i64()), (Some(1), Some(2)));
    assert_eq!(s.titles_in(&todo).await, ["One", "Two"]);
    s.c().delete(&format!("/tasks/{}", id(&two))).await.unwrap();
    assert_eq!(s.create_task(&todo, "Three", true).await.unwrap()["number"], 3);
}

#[tokio::test]
async fn update_project_validates_and_normalizes_the_key() {
    let s = Store::new().await;
    let website = s.create_project("Website").await.unwrap();
    let book = s.create_project("Book").await.unwrap();
    let updated =
        s.update_project(&website, json!({ "key": " site ", "icon": "globe", "color": "teal" })).await.unwrap();
    assert_eq!(
        (updated["key"].as_str(), updated["icon"].as_str(), updated["color"].as_str()),
        (Some("SITE"), Some("globe"), Some("teal"))
    );
    assert!(s.update_project(&book, json!({ "key": "boo" })).await.is_ok());
    assert!(invalid(s.update_project(&book, json!({ "key": "SITE" })).await));
    assert!(invalid(s.update_project(&website, json!({ "key": "1X" })).await));
}

#[tokio::test]
async fn project_theme_is_saved_and_clamped() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    assert_eq!(p["theme"], json!({ "colors": [], "mode": "auto", "intensity": 50, "grain": 0 }));
    let updated = s
        .update_project(
            &p,
            json!({ "theme": { "colors": [" #a1b2c3 ", "#000000"], "mode": "dark", "intensity": 140, "grain": -3 } }),
        )
        .await
        .unwrap();
    assert_eq!(
        updated["theme"],
        json!({ "colors": ["#A1B2C3", "#000000"], "mode": "dark", "intensity": 100, "grain": 0 })
    );
    assert_eq!(s.projects(false).await[0]["theme"], updated["theme"]);
}

#[tokio::test]
async fn theme_colors_must_be_hex_and_at_most_three() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let with = |colors: &[&str]| json!({ "theme": { "colors": colors, "mode": "auto", "intensity": 50, "grain": 0 } });
    for bad in [&["red"][..], &["#12345"], &["#12345G"], &["#111111", "#222222", "#333333", "#444444"]] {
        assert!(invalid(s.update_project(&p, with(bad)).await), "{bad:?}");
    }
    assert!(s.update_project(&p, with(&["#111111", "#222222", "#333333"])).await.is_ok());
}

#[tokio::test]
async fn projects_move_among_active_projects() {
    let s = Store::new().await;
    let a = s.create_project("A").await.unwrap();
    let b = s.create_project("B").await.unwrap();
    let c = s.create_project("C").await.unwrap();
    let old = s.create_project("Old").await.unwrap();
    s.c().post::<_, Value>(&format!("/projects/{}/archive", id(&old)), &json!({})).await.unwrap();
    let mv = |p: &Value, anchors: Value| {
        let path = format!("/projects/{}/move", id(p));
        let c = s.c().clone();
        async move { c.post::<_, Value>(&path, &anchors).await }
    };
    mv(&c, json!({ "before": id(&a) })).await.unwrap();
    assert_eq!(names(&s.projects(false).await), ["C", "A", "B"]);
    mv(&c, json!({ "after": id(&b) })).await.unwrap();
    assert_eq!(names(&s.projects(false).await), ["A", "B", "C"]);
    mv(&a, json!({ "after": id(&b) })).await.unwrap();
    assert_eq!(names(&s.projects(false).await), ["B", "A", "C"]);
    assert_eq!(names(&s.projects(true).await), ["B", "A", "C", "Old"]);
    assert!(invalid(mv(&old, json!({})).await));
}

#[tokio::test]
async fn labels_belong_to_one_project() {
    let s = Store::new().await;
    let website = s.create_project("Website").await.unwrap();
    let book = s.create_project("Book").await.unwrap();
    let label = |p: &Value, name: &str, color: &str| {
        let path = format!("/projects/{}/labels", id(p));
        let body = json!({ "name": name, "color": color });
        let c = s.c().clone();
        async move { c.post::<_, Value>(&path, &body).await.unwrap() }
    };
    let bug = label(&website, "Bug", "red").await;
    let idea = label(&website, "Idea", "yellow").await;
    let other = label(&book, "Chapter", "blue").await;
    let task = s.create_task(&s.lane(&website, "todo").await, "Fix", true).await.unwrap();

    let labeled = s.update_task(&task, json!({ "label_ids": [id(&idea), id(&bug)] })).await.unwrap();
    assert_eq!(labeled["label_ids"], json!([id(&bug), id(&idea)]), "in label order");
    assert!(invalid(s.update_task(&task, json!({ "label_ids": [id(&other)] })).await));

    let renamed: Value = s.c().patch(&format!("/labels/{}", id(&bug)), &json!({ "name": "Defect" })).await.unwrap();
    assert_eq!(renamed["name"], "Defect");
    s.c().delete(&format!("/labels/{}", id(&bug))).await.unwrap();
    assert_eq!(s.task(&task).await["label_ids"], json!([id(&idea)]));
    let bundle: Value = s.c().get(&format!("/projects/{}/snapshot", id(&website))).await.unwrap();
    assert_eq!(bundle["labels"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn update_task_keeps_labels() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let label: Value =
        s.c().post(&format!("/projects/{}/labels", id(&p)), &json!({ "name": "Bug", "color": "red" })).await.unwrap();
    let task = s.create_task(&s.lane(&p, "todo").await, "Fix", true).await.unwrap();
    s.update_task(&task, json!({ "label_ids": [id(&label)] })).await.unwrap();
    let saved = s.update_task(&task, json!({ "priority": "urgent" })).await.unwrap();
    assert_eq!((saved["priority"].clone(), saved["label_ids"].clone()), (json!("urgent"), json!([id(&label)])));
}

#[tokio::test]
async fn tasks_join_cycles_and_modules_of_their_own_project() {
    let s = Store::new().await;
    let website = s.create_project("Website").await.unwrap();
    let book = s.create_project("Book").await.unwrap();
    let launch: Value = s
        .c()
        .post(
            &format!("/projects/{}/modules", id(&website)),
            &json!({ "name": " Launch ", "description": "First release" }),
        )
        .await
        .unwrap();
    let other: Value =
        s.c().post(&format!("/projects/{}/modules", id(&book)), &json!({ "name": "Draft" })).await.unwrap();
    let task = s.create_task(&s.lane(&website, "todo").await, "Copy", true).await.unwrap();
    assert_eq!(launch["name"], "Launch");

    let planned = s.update_task(&task, json!({ "kind": "feature", "module_id": id(&launch) })).await.unwrap();
    assert_eq!((planned["kind"].clone(), planned["module_id"].clone()), (json!("feature"), json!(id(&launch))));
    assert!(invalid(s.update_task(&task, json!({ "module_id": id(&other) })).await));

    s.c().delete(&format!("/modules/{}", id(&launch))).await.unwrap();
    let kept = s.task(&task).await;
    assert_eq!((kept["module_id"].clone(), kept["kind"].clone()), (Value::Null, json!("feature")));
}

#[tokio::test]
async fn search_finds_titles_and_ids_in_active_projects() {
    let s = Store::new().await;
    let website = s.create_project("Website").await.unwrap();
    let archived = s.create_project("Old").await.unwrap();
    let todo = s.lane(&website, "todo").await;
    s.create_task(&todo, "Write 100% better copy", true).await.unwrap();
    s.create_task(&todo, "Fix the header", true).await.unwrap();
    s.create_task(&s.lane(&archived, "todo").await, "Fix old header", true).await.unwrap();
    s.c().post::<_, Value>(&format!("/projects/{}/archive", id(&archived)), &json!({})).await.unwrap();

    assert_eq!(s.search_titles("header").await, ["Fix the header"]);
    assert_eq!(s.search_titles("web-2").await, ["Fix the header"]);
    assert_eq!(s.search_titles("100%").await, ["Write 100% better copy"]);
    assert!(s.search_titles("  ").await.is_empty());
}

#[tokio::test]
async fn quick_text_edits_make_one_history_entry() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let task = s.create_task(&s.lane(&p, "todo").await, "Contact page", false).await.unwrap();
    for title in ["Contact page c", "Contact page co", "Contact page copy"] {
        s.update_task(&task, json!({ "title": title })).await.unwrap();
    }
    s.update_task(&task, json!({ "priority": "high" })).await.unwrap();
    s.update_task(&task, json!({ "notes": "Short", "notes_version": 0 })).await.unwrap();
    s.update_task(&task, json!({ "notes": "", "notes_version": 1 })).await.unwrap();

    let history = s.history(&task).await;
    // Newest first: the notes typed and erased leave nothing; the title is one change.
    assert_eq!(history[0], row("priority", "No priority", "High"));
    assert_eq!(history[1], row("title", "Contact page", "Contact page copy"));
    assert_eq!(history[2].0, "created");
    assert_eq!(history.len(), 3);
}

#[tokio::test]
async fn search_matches_every_word_anywhere_and_ranks_ids_and_titles_first() {
    let s = Store::new().await;
    let website = s.create_project("Website").await.unwrap();
    let book = s.create_project("Book").await.unwrap();
    let todo = s.lane(&website, "todo").await;
    let about = s.create_task(&todo, "Write the About page", false).await.unwrap();
    let post = s.create_task(&todo, "Post about the move", false).await.unwrap();
    let notes = s.create_task(&todo, "Polish", false).await.unwrap();
    s.update_task(&notes, json!({ "notes": "Mention the about page", "notes_version": 0 })).await.unwrap();
    let label: Value = s
        .c()
        .post(&format!("/projects/{}/labels", id(&website)), &json!({ "name": "Design", "color": "pink" }))
        .await
        .unwrap();
    s.update_task(&post, json!({ "label_ids": [id(&label)] })).await.unwrap();
    let chapter = s.create_task(&s.lane(&book, "todo").await, "Пишу главу о Токио", false).await.unwrap();
    s.c()
        .post::<_, Value>(
            &format!("/projects/{}/modules", id(&book)),
            &json!({ "name": "Draft", "description": "First pass" }),
        )
        .await
        .unwrap();

    // Word order doesn't matter; titles beat notes.
    assert_eq!(s.search_titles("page about").await, ["Write the About page", "Polish"]);
    // A word may match a label or the project name, but one has to hit the task itself.
    assert_eq!(s.search_titles("design move").await, ["Post about the move"]);
    // Equal matches: newer first.
    assert_eq!(s.search_titles("website about").await, ["Post about the move", "Write the About page", "Polish"]);
    assert!(s.search_titles("website").await.is_empty());
    // Case-insensitive beyond ASCII, across projects.
    assert_eq!(s.search_titles("токио").await, [chapter["title"].as_str().unwrap()]);
    // Exact ids win.
    let q = format!("{}-{}", website["key"].as_str().unwrap().to_lowercase(), about["number"]);
    assert_eq!(s.search_titles(&q).await[0], "Write the About page");

    let results = s.search("book").await;
    assert_eq!(names(results["projects"].as_array().unwrap()), ["Book"]);
    assert_eq!(s.search("draft").await["modules"].as_array().unwrap().len(), 1);
    assert_eq!(s.search("book draft").await["modules"].as_array().unwrap().len(), 1);
    assert!(s.search("website draft").await["modules"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn new_project_form_creates_everything_at_once() {
    let s = Store::new().await;
    let first = s.create_project("Website").await.unwrap();
    let suggest = |name: &str| {
        let path = format!("/workspaces/{}/projects/suggest-key?name={}", s.w.ws, name.replace(' ', "%20"));
        let c = s.c().clone();
        async move { c.get::<Value>(&path).await.unwrap()["key"].as_str().unwrap().to_string() }
    };
    assert_eq!(suggest("Web stuff").await, "WS");
    assert_eq!(suggest("Website").await, "WEB2");

    let draft = json!({
        "name": "  Garden  ", "key": "grd", "icon": "leaf", "color": "green",
        "theme": { "colors": ["#aabbcc", "#112233"], "mode": "dark", "intensity": 140, "grain": -3 },
    });
    let project = s.create_project_from(draft.clone()).await.unwrap();
    assert_eq!(
        (project["name"].as_str(), project["key"].as_str(), project["icon"].as_str(), project["color"].as_str()),
        (Some("Garden"), Some("GRD"), Some("leaf"), Some("green"))
    );
    assert_eq!(
        project["theme"],
        json!({ "colors": ["#AABBCC", "#112233"], "mode": "dark", "intensity": 100, "grain": 0 })
    );
    assert_eq!(s.lanes(&project).await.len(), s.lanes(&first).await.len());

    // A taken key, a bad key, a bad theme, or no name is refused and creates nothing.
    let count = s.projects(true).await.len();
    let with = |patch: Value| {
        let mut d = draft.clone();
        for (k, v) in patch.as_object().unwrap() {
            d[k] = v.clone();
        }
        d
    };
    assert!(s.create_project_from(with(json!({ "name": "Other" }))).await.is_err());
    assert!(s.create_project_from(with(json!({ "key": "9X" }))).await.is_err());
    assert!(
        s.create_project_from(with(
            json!({ "key": "", "theme": { "colors": ["red"], "mode": "auto", "intensity": 50, "grain": 0 } })
        ))
        .await
        .is_err()
    );
    assert!(s.create_project_from(with(json!({ "name": " ", "key": "" }))).await.is_err());
    assert_eq!(s.projects(true).await.len(), count);

    // An emoji is a fine icon and survives a round trip.
    let rocket = s.create_project_from(with(json!({ "name": "Rockets", "icon": "🚀", "key": "" }))).await.unwrap();
    assert_eq!(s.projects(false).await.iter().find(|p| p["id"] == rocket["id"]).unwrap()["icon"], "🚀");

    // An empty key and color fall back to the defaults; an empty icon means no icon.
    let plain = s.create_project_from(json!({ "name": "Garden", "icon": "" })).await.unwrap();
    assert_eq!((plain["key"].as_str(), plain["icon"].as_str()), (Some("GAR"), Some("")));
    assert!(!plain["color"].as_str().unwrap().is_empty());
    // With no icon given at all, a project gets the default one.
    assert_eq!(s.create_project("Shed").await.unwrap()["icon"], "folder");
}

#[tokio::test]
async fn an_icon_that_is_not_an_emoji_or_a_symbol_name_is_refused() {
    let s = Store::new().await;
    let field = |r: Result<Value, SdkError>| {
        let e = r.unwrap_err();
        (e.status(), e.field().map(str::to_string))
    };
    let refused = (Some(422), Some("icon".to_string()));
    assert_eq!(field(s.create_project_from(json!({ "name": "Garden", "icon": "Leaf!" })).await), refused);
    assert!(s.projects(true).await.is_empty(), "nothing was made");
    let project = s.create_project_from(json!({ "name": "Garden", "icon": " leaf.fill " })).await.unwrap();
    assert_eq!(project["icon"], "leaf.fill");
    for bad in ["<b>", "🚀🚀", "Hammer", "ham mer"] {
        assert_eq!(field(s.update_project(&project, json!({ "icon": bad })).await), refused, "{bad}");
    }
    assert_eq!(s.update_project(&project, json!({ "icon": "🌱" })).await.unwrap()["icon"], "🌱");
    let read: Value = s.c().get(&format!("/projects/{}", id(&project))).await.unwrap();
    assert_eq!(read["icon"], "🌱");
}

#[tokio::test]
async fn removing_a_project_icon_leaves_none_and_survives_export() {
    let s = Store::new().await;
    let project = s.create_project_from(json!({ "name": "Garden" })).await.unwrap();
    assert_eq!(s.update_project(&project, json!({ "icon": "" })).await.unwrap()["icon"], "");
    // A fresh read (the server has no export; import is tested on its own).
    let read: Value = s.c().get(&format!("/projects/{}", id(&project))).await.unwrap();
    assert_eq!(read["icon"], "");
}

#[tokio::test]
async fn pins_keep_their_order_and_go_with_their_items() {
    let s = Store::new().await;
    let project = s.create_project("Website").await.unwrap();
    let other = s.create_project("Book").await.unwrap();
    let task = s.create_task(&s.lane(&project, "todo").await, "Fix the header", false).await.unwrap();
    let module: Value =
        s.c().post(&format!("/projects/{}/modules", id(&project)), &json!({ "name": "Launch" })).await.unwrap();

    let task_pin = s.pin("task", id(&task)).await.unwrap();
    assert_eq!(s.pin("task", id(&task)).await.unwrap()["id"], task_pin["id"]);
    let module_pin = s.pin("module", id(&module)).await.unwrap();
    assert_eq!(s.pin("task", Uuid::new_v4()).await.unwrap_err().status(), Some(404));
    assert!(s.pins(&other).await.is_empty());

    let kinds = |pins: Vec<Value>| pins.iter().map(|p| p["kind"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(kinds(s.pins(&project).await), ["task", "module"]);
    s.c()
        .post::<_, Value>(&format!("/pins/{}/move", id(&module_pin)), &json!({ "before": id(&task_pin) }))
        .await
        .unwrap();
    assert_eq!(kinds(s.pins(&project).await), ["module", "task"]);

    s.c().delete(&format!("/tasks/{}", id(&task))).await.unwrap();
    assert_eq!(kinds(s.pins(&project).await), ["module"]);
    s.c().delete(&format!("/modules/{}", id(&module))).await.unwrap();
    assert!(s.pins(&project).await.is_empty());
    // Pins are your own: someone else sees none of them.
    let (member, _) = s.w.join("Mia", "member", &[]).await;
    let theirs: Vec<Value> = member.get(&format!("/projects/{}/pins", id(&project))).await.unwrap();
    assert!(theirs.is_empty());
}

#[tokio::test]
async fn task_history_lists_each_change_newest_first() {
    let s = Store::new().await;
    let project = s.create_project("Website").await.unwrap();
    let todo = s.lane(&project, "todo").await;
    let doing = s.lane(&project, "doing").await;
    let label: Value = s
        .c()
        .post(&format!("/projects/{}/labels", id(&project)), &json!({ "name": "Bug", "color": "red" }))
        .await
        .unwrap();
    let task = s.create_task(&todo, "Fix header", false).await.unwrap();

    s.update_task(&task, json!({ "title": "Fix the header", "priority": "high" })).await.unwrap();
    s.move_task(&task, &doing, None, None).await.unwrap();
    s.move_task(&task, &doing, None, None).await.unwrap();
    s.update_task(&task, json!({ "label_ids": [id(&label)] })).await.unwrap();
    let unchanged = s.task(&task).await;
    s.update_task(
        &task,
        json!({ "title": unchanged["title"], "priority": unchanged["priority"], "label_ids": unchanged["label_ids"] }),
    )
    .await
    .unwrap();

    let history = s.history(&task).await;
    let mut expected = vec![
        row("created", "", "To Do"),
        row("title", "Fix header", "Fix the header"),
        row("priority", "No priority", "High"),
        row("status", "To Do", "In Progress"),
        row("labels", "", "Bug"),
    ];
    expected.reverse();
    assert_eq!(history, expected);

    s.c().delete(&format!("/tasks/{}", id(&task))).await.unwrap();
    let gone = s.c().get::<Value>(&format!("/tasks/{}/history", id(&task))).await.unwrap_err();
    assert_eq!(gone.status(), Some(404));
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM task_change").fetch_one(s.w.server.pool()).await.unwrap();
    assert_eq!(rows, 0, "history goes with the task");
}

#[tokio::test]
async fn archived_tasks_leave_the_board_and_come_back() {
    let s = Store::new().await;
    let project = s.create_project("Website").await.unwrap();
    let todo = s.lane(&project, "todo").await;
    let task = s.create_task(&todo, "Old idea", false).await.unwrap();
    s.create_task(&todo, "Keep", false).await.unwrap();
    s.pin("task", id(&task)).await.unwrap();

    let archive = || {
        let path = format!("/tasks/{}/archive", id(&task));
        let c = s.c().clone();
        async move { c.post::<_, Value>(&path, &json!({})).await.unwrap() }
    };
    let archived = archive().await;
    assert!(archived["archived_at"].is_string());
    assert_eq!(archive().await["archived_at"], archived["archived_at"]);
    let titles = |tasks: Vec<Value>| tasks.iter().map(|t| t["title"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(titles(s.tasks(&project).await), ["Keep"]);
    let listed: Vec<Value> = s.c().get(&format!("/projects/{}/tasks?archived=true", id(&project))).await.unwrap();
    assert_eq!(titles(listed), ["Old idea"]);
    assert!(s.search_titles("old idea").await.is_empty());
    assert!(s.pins(&project).await.is_empty());

    let restored: Value = s.c().post(&format!("/tasks/{}/restore", id(&task)), &json!({})).await.unwrap();
    assert_eq!((restored["archived_at"].clone(), restored["lane_id"].clone()), (Value::Null, todo["id"].clone()));
    assert_eq!(titles(s.tasks(&project).await), ["Old idea", "Keep"]);
    let fields: Vec<String> = s.history(&task).await.into_iter().map(|c| c.0).collect();
    assert_eq!(&fields[..2], ["restored", "archived"]);
}

// --- New rules of a shared server ---

#[tokio::test]
async fn concurrent_creates_get_distinct_numbers() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let todo = s.lane(&p, "todo").await;
    let mut handles = Vec::new();
    for i in 0..40 {
        let c = s.c().clone();
        let path = format!("/projects/{}/tasks", id(&p));
        let body = json!({ "lane_id": todo["id"], "title": format!("Task {i}") });
        handles.push(tokio::spawn(async move { c.post::<_, Value>(&path, &body).await.unwrap() }));
    }
    let mut numbers = Vec::new();
    for h in handles {
        numbers.push(h.await.unwrap()["number"].as_i64().unwrap());
    }
    numbers.sort();
    assert_eq!(numbers, (1..=40).collect::<Vec<_>>());
    let positions: Vec<String> =
        s.tasks(&p).await.iter().map(|t| t["position"].as_str().unwrap().to_string()).collect();
    let mut unique = positions.clone();
    unique.dedup();
    assert_eq!(unique.len(), 40);
}

#[tokio::test]
async fn concurrent_moves_keep_a_total_order() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let todo = s.lane(&p, "todo").await;
    let doing = s.lane(&p, "doing").await;
    let anchor = s.create_task(&todo, "Anchor", true).await.unwrap();
    let mut movers = Vec::new();
    for i in 0..20 {
        movers.push(s.create_task(&doing, &format!("M{i}"), true).await.unwrap());
    }
    // Everyone drops their card right after the same anchor at once.
    let mut handles = Vec::new();
    for m in &movers {
        let c = s.c().clone();
        let path = format!("/tasks/{}/move", id(m));
        let body = json!({ "lane_id": todo["id"], "after": id(&anchor) });
        handles.push(tokio::spawn(async move { c.post::<_, Value>(&path, &body).await.unwrap() }));
    }
    for h in handles {
        h.await.unwrap();
    }
    let in_todo: Vec<Value> = s.tasks(&p).await.into_iter().filter(|t| t["lane_id"] == todo["id"]).collect();
    assert_eq!(in_todo.len(), 21);
    assert_eq!(in_todo[0]["title"], "Anchor");
    let positions: Vec<&str> = in_todo.iter().map(|t| t["position"].as_str().unwrap()).collect();
    assert!(positions.windows(2).all(|w| w[0] < w[1]), "strictly increasing: {positions:?}");
}

#[tokio::test]
async fn create_with_same_client_id_is_idempotent() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let todo = s.lane(&p, "todo").await;
    let client_id = Uuid::new_v4();
    let path = format!("/projects/{}/tasks", id(&p));
    let body = json!({ "id": client_id, "lane_id": todo["id"], "title": "Once" });
    let first: Value = s.c().post(&path, &body).await.unwrap();
    let again: Value = s.c().post(&path, &body).await.unwrap();
    assert_eq!(first, again);
    assert_eq!(s.tasks(&p).await.len(), 1);
    let events: i64 = sqlx::query_scalar("SELECT count(*) FROM event WHERE kind = 'task.created'")
        .fetch_one(s.w.server.pool())
        .await
        .unwrap();
    assert_eq!(events, 1);
    // Someone else can't take that id.
    let (member, _) = s.w.join("Mia", "member", &[]).await;
    assert_eq!(member.post::<_, Value>(&path, &body).await.unwrap_err().status(), Some(409));
    // Projects work the same way.
    let pid = Uuid::new_v4();
    let a = s.create_project_from(json!({ "id": pid, "name": "Twice" })).await.unwrap();
    let b = s.create_project_from(json!({ "id": pid, "name": "Twice" })).await.unwrap();
    assert_eq!(a, b);
}

#[tokio::test]
async fn history_folds_per_actor() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let task = s.create_task(&s.lane(&p, "todo").await, "Plan", false).await.unwrap();
    let (member, _) = s.w.join("Mia", "member", &[]).await;
    s.update_task(&task, json!({ "title": "Plan the" })).await.unwrap();
    member.patch::<_, Value>(&format!("/tasks/{}", id(&task)), &json!({ "title": "Plan the trip" })).await.unwrap();
    s.update_task(&task, json!({ "title": "Plan the trip!" })).await.unwrap();
    let history = s.history(&task).await;
    assert_eq!(
        history,
        vec![
            row("title", "Plan the trip", "Plan the trip!"),
            row("title", "Plan the", "Plan the trip"),
            row("title", "Plan", "Plan the"),
            row("created", "", "To Do"),
        ]
    );
}

#[tokio::test]
async fn notes_save_with_stale_version_conflicts() {
    let s = Store::new().await;
    let p = s.create_project("Website").await.unwrap();
    let task = s.create_task(&s.lane(&p, "todo").await, "Notes", false).await.unwrap();
    let (member, _) = s.w.join("Mia", "member", &[]).await;
    let mine = s.update_task(&task, json!({ "notes": "Owner's text", "notes_version": 0 })).await.unwrap();
    assert_eq!(mine["notes_version"], 1);
    let err = member
        .patch::<_, Value>(&format!("/tasks/{}", id(&task)), &json!({ "notes": "Mia's text", "notes_version": 0 }))
        .await
        .unwrap_err();
    assert_eq!((err.status(), err.code()), (Some(409), Some("notes_conflict")));
    assert_eq!(err.details(), Some(&json!({ "notes": "Owner's text", "notes_version": 1 })));
    assert_eq!(s.task(&task).await["notes"], "Owner's text");
    // Notes without a version are refused too, so nothing is overwritten blind.
    let err = member.patch::<_, Value>(&format!("/tasks/{}", id(&task)), &json!({ "notes": "x" })).await.unwrap_err();
    assert_eq!(err.status(), Some(409));
}
