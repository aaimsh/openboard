//! M1.8: importing OpenBoard (Mac app) export files. Ported from `core/src/transfer.rs`; the server
//! has no export, so where the core exported and imported back, these tests read the workspace back
//! and compare it with the file.
mod common;

use common::{World, id};
use ob_sdk::{Client, SdkError};
use ob_shared::records::Snapshot;
use reqwest::Method;
use serde_json::{Value, json};

const SAMPLE: &str = include_str!("../../../../samples/sample-data.json");

async fn import(w: &World, client: &Client, file: &str, mode: &str) -> Result<Value, SdkError> {
    let path = format!("/workspaces/{}/import?mode={mode}", w.ws);
    client.send_raw(Method::POST, &path, Some(file.as_bytes().to_vec())).await.map(|(_, v)| v)
}

async fn snapshot(w: &World) -> Snapshot {
    w.owner.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap()
}

/// Projects in board order, with their lanes, labels, modules and tasks, as names and values a
/// person sees (ids and positions aside).
fn view(s: &Snapshot) -> Value {
    let mut projects: Vec<_> = s.projects.values().collect();
    projects.sort_by(|a, b| a.position.cmp(&b.position));
    let ordered = |mut v: Vec<(String, Value)>| {
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v.into_iter().map(|(_, v)| v).collect::<Vec<_>>()
    };
    let out: Vec<Value> = projects
        .iter()
        .map(|p| {
            let lanes = ordered(
                s.lanes
                    .values()
                    .filter(|l| l.project_id == p.id)
                    .map(|l| (l.position.clone(), json!([l.name, l.status])))
                    .collect(),
            );
            let labels = ordered(
                s.labels
                    .values()
                    .filter(|l| l.project_id == p.id)
                    .map(|l| (l.position.clone(), json!([l.name, l.color])))
                    .collect(),
            );
            let modules = ordered(
                s.modules
                    .values()
                    .filter(|m| m.project_id == p.id)
                    .map(|m| (m.position.clone(), json!([m.name, m.description])))
                    .collect(),
            );
            let lane_name = |id| s.lanes[&id].name.clone();
            let label_name = |id| s.labels[&id].name.clone();
            let tasks = ordered(
                s.tasks
                    .values()
                    .filter(|t| t.project_id == p.id)
                    .map(|t| {
                        (
                            format!("{}/{}", s.lanes[&t.lane_id].position, t.position),
                            json!({
                                "number": t.number, "title": t.title, "notes": t.notes, "lane": lane_name(t.lane_id),
                                "status": s.lanes[&t.lane_id].status, "priority": t.priority, "kind": t.kind, "due": t.due_date,
                                "labels": t.label_ids.iter().map(|l| label_name(*l)).collect::<Vec<_>>(),
                                "module": t.module_id.map(|m| s.modules[&m].name.clone()),
                                "done": t.completed_at.is_some(), "archived": t.archived_at.is_some(),
                            }),
                        )
                    })
                    .collect(),
            );
            json!({
                "name": p.name, "key": p.key, "icon": p.icon, "color": p.color, "theme": p.theme,
                "archived": p.archived_at.is_some(), "lanes": lanes, "labels": labels, "modules": modules, "tasks": tasks,
            })
        })
        .collect();
    json!(out)
}

/// The core test's seeded store, as its export file: Website with a Review lane, a labelled,
/// prioritised task in a cycle and a module; Book archived with one done task.
fn seeded_file() -> String {
    json!({
        "format": "openboard", "version": 8, "exported_at": 1,
        "projects": [
            {"id": "web", "name": "Website", "sort_order": 1, "created_at": 1, "key": "WEB", "icon": "globe",
             "color": "pink", "theme_colors": ["#6E5BF0"], "theme_mode": "dark", "theme_intensity": 60, "theme_grain": 10},
            {"id": "book", "name": "Book", "sort_order": 2, "created_at": 2, "key": "BOOK", "archived": true}
        ],
        "lanes": [
            {"id": "wb", "project_id": "web", "name": "Backlog", "status": "backlog", "sort_order": 0},
            {"id": "wt", "project_id": "web", "name": "To Do", "status": "todo", "sort_order": 1},
            {"id": "wd", "project_id": "web", "name": "In Progress", "status": "doing", "sort_order": 2},
            {"id": "wr", "project_id": "web", "name": "Review", "status": "doing", "sort_order": 3},
            {"id": "wx", "project_id": "web", "name": "Done", "status": "done", "sort_order": 4},
            {"id": "bb", "project_id": "book", "name": "Backlog", "status": "backlog", "sort_order": 0},
            {"id": "bx", "project_id": "book", "name": "Done", "status": "done", "sort_order": 1}
        ],
        "labels": [{"id": "design", "project_id": "web", "name": "Design", "color": "pink", "sort_order": 0}],
        "cycles": [{"id": "s1", "project_id": "web", "name": "Sprint 1", "start_date": "2026-11-16", "end_date": "2026-11-29"}],
        "modules": [{"id": "launch", "project_id": "web", "name": "Launch", "description": "First release", "sort_order": 0}],
        "tasks": [
            {"id": "home", "project_id": "web", "lane_id": "wr", "number": 1, "title": "Draft homepage",
             "notes": "Hero and pricing", "status": "doing", "priority": "high", "due_date": "2026-11-20",
             "sort_order": 1, "created_at": 1, "label_ids": ["design"], "kind": "task", "cycle_id": "s1",
             "module_id": "launch"},
            {"id": "outline", "project_id": "book", "lane_id": "bx", "number": 1, "title": "Outline", "status": "done",
             "sort_order": 1, "created_at": 1, "completed_at": 5}
        ],
        "pins": [{"id": "pin1", "project_id": "web", "kind": "task", "item_id": "home", "sort_order": 0}],
        "history": [{"task_id": "home", "at": 3, "field": "title", "old_value": "Draft", "new_value": "Draft homepage"}]
    })
    .to_string()
}

/// The seeded file with one change.
fn edited(change: impl Fn(&mut Value)) -> String {
    let mut file: Value = serde_json::from_str(&seeded_file()).unwrap();
    change(&mut file);
    file.to_string()
}

#[tokio::test]
async fn replace_import_loads_everything_in_the_file() {
    let w = World::new().await;
    w.project(&w.owner, "Will be replaced").await;
    let summary = import(&w, &w.owner, &seeded_file(), "replace").await.unwrap();
    assert_eq!((summary["projects"].as_u64(), summary["tasks"].as_u64()), (Some(2), Some(2)));
    let s = snapshot(&w).await;
    assert_eq!(
        view(&s),
        json!([
            {"name": "Website", "key": "WEB", "icon": "globe", "color": "pink",
             "theme": {"colors": ["#6E5BF0"], "mode": "dark", "intensity": 60, "grain": 10}, "archived": false,
             "lanes": [["Backlog", "backlog"], ["To Do", "todo"], ["In Progress", "doing"], ["Review", "doing"], ["Done", "done"]],
             "labels": [["Design", "pink"]], "modules": [["Launch", "First release"]],
             "tasks": [{"number": 1, "title": "Draft homepage", "notes": "Hero and pricing", "lane": "Review",
                        "status": "doing", "priority": "high", "kind": "task", "due": "2026-11-20", "labels": ["Design"],
                        "module": "Launch", "done": false, "archived": false}]},
            {"name": "Book", "key": "BOOK", "icon": "", "color": "blue",
             "theme": {"colors": [], "mode": "auto", "intensity": 50, "grain": 0}, "archived": true,
             "lanes": [["Backlog", "backlog"], ["Done", "done"]], "labels": [], "modules": [],
             "tasks": [{"number": 1, "title": "Outline", "notes": "", "lane": "Done", "status": "done", "priority": "none",
                        "kind": "task", "due": null, "labels": [], "module": null, "done": true, "archived": false}]}
        ])
    );
    // History and the pin came along; the pin is the importer's.
    let task = s.tasks.values().find(|t| t.title == "Draft homepage").unwrap();
    let history: Vec<Value> = w.owner.get(&format!("/tasks/{}/history", task.id)).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0]["new_value"], "Draft homepage");
    assert_eq!(s.pins.values().map(|p| p.item_id).collect::<Vec<_>>(), [task.id]);
    // Completed dates are kept.
    let outline = s.tasks.values().find(|t| t.title == "Outline").unwrap();
    assert_eq!(outline.completed_at.unwrap().timestamp_millis(), 5);
}

#[tokio::test]
async fn merge_overwrites_same_ids_and_keeps_the_rest() {
    let w = World::new().await;
    let local = w.project(&w.owner, "Local only").await;
    import(&w, &w.owner, &seeded_file(), "merge").await.unwrap();
    // Work done on the server in an imported project stays through the next import.
    let s = snapshot(&w).await;
    let web = s.projects.values().find(|p| p.name == "Website").unwrap().id;
    let todo = w.lane(&w.owner, web, "todo").await;
    let added = w.task(&w.owner, todo, web, "Added online").await;

    import(&w, &w.owner, &seeded_file().replace("\"Website\"", "\"Website v2\""), "merge").await.unwrap();
    let s = snapshot(&w).await;
    let mut names: Vec<_> = s.projects.values().map(|p| p.name.clone()).collect();
    names.sort();
    assert_eq!(names, ["Book", "Local only", "Website v2"]);
    assert!(s.projects.contains_key(&id(&local)));
    assert!(s.projects.contains_key(&web), "same id as before");
    let added = &s.tasks[&id(&added)];
    assert_eq!((added.title.as_str(), added.number), ("Added online", 2));
    assert_eq!(s.tasks.values().filter(|t| t.project_id == web).count(), 2, "no duplicates");
    // Numbers continue after the imported ones.
    let next = w.task(&w.owner, todo, web, "Next").await;
    assert_eq!(next["number"], 3);
}

#[tokio::test]
async fn bundled_sample_data_imports() {
    let w = World::new().await;
    let summary = import(&w, &w.owner, SAMPLE, "replace").await.unwrap();
    assert_eq!((summary["projects"].as_u64(), summary["tasks"].as_u64()), (Some(5), Some(56)));
    let s = snapshot(&w).await;
    let mut active: Vec<_> = s.projects.values().filter(|p| p.archived_at.is_none()).collect();
    active.sort_by(|a, b| a.position.cmp(&b.position));
    assert_eq!(active.iter().map(|p| p.key.as_str()).collect::<Vec<_>>(), ["OB", "WEB", "HOME", "JP"]);
    let app = active[0].id;
    let mut lanes: Vec<_> = s.lanes.values().filter(|l| l.project_id == app).collect();
    lanes.sort_by(|a, b| a.position.cmp(&b.position));
    assert_eq!(
        lanes.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
        ["Backlog", "To Do", "In Progress", "Review", "Done"]
    );
    assert_eq!(s.labels.values().filter(|l| l.project_id == app).count(), 5);
    assert_eq!(s.modules.values().filter(|m| m.project_id == app).count(), 3);
    let tasks: Vec<_> = s.tasks.values().filter(|t| t.project_id == app).collect();
    assert!(tasks.iter().any(|t| t.kind == ob_shared::model::TaskKind::Bug));
    let next = w.task(&w.owner, id(&json!({ "id": lanes[1].id })), app, "New").await;
    assert_eq!(next["number"], 23);
}

#[tokio::test]
async fn files_exported_under_the_previous_name_import() {
    let w = World::new().await;
    let old = SAMPLE.replacen("\"openboard\"", "\"openagile\"", 1);
    assert_eq!(import(&w, &w.owner, &old, "replace").await.unwrap()["projects"], 5);
    let other = SAMPLE.replacen("\"openboard\"", "\"somethingelse\"", 1);
    let err = import(&w, &w.owner, &other, "replace").await.unwrap_err();
    assert_eq!((err.status(), err.code()), (Some(422), Some("import_invalid")));
}

#[tokio::test]
async fn version_one_files_import_into_lanes_by_status() {
    let w = World::new().await;
    let file = r#"{
        "format": "openboard", "version": 1, "exported_at": 1,
        "projects": [{"id": "p1", "name": "Old", "sort_order": 1, "created_at": 1}],
        "tasks": [
            {"id": "t1", "project_id": "p1", "title": "Build", "status": "doing", "priority": "high",
             "sort_order": 1, "created_at": 1},
            {"id": "t2", "project_id": "p1", "title": "Ship", "status": "done", "priority": "normal",
             "sort_order": 2, "created_at": 1, "completed_at": 7}
        ]
    }"#;
    import(&w, &w.owner, file, "replace").await.unwrap();
    let s = snapshot(&w).await;
    let project = s.projects.values().next().unwrap();
    assert_eq!(project.key, "OLD");
    assert_eq!(project.icon, "folder", "older files never meant no icon");
    assert!(project.theme.colors.is_empty());
    assert_eq!((project.theme.mode, project.theme.intensity, project.theme.grain), (Default::default(), 50, 0));
    assert_eq!(s.lanes.values().filter(|l| l.project_id == project.id).count(), 4);
    let task = |title: &str| s.tasks.values().find(|t| t.title == title).unwrap();
    let (build, ship) = (task("Build"), task("Ship"));
    assert_eq!(s.lanes[&build.lane_id].name, "In Progress");
    assert_eq!(s.lanes[&ship.lane_id].name, "Done");
    assert_eq!((s.lanes[&ship.lane_id].status.as_str(), ship.completed_at.unwrap().timestamp_millis()), ("done", 7));
    assert_eq!((build.number, ship.number), (1, 2));
    assert_eq!(ship.priority, ob_shared::model::Priority::NoPriority);
}

#[tokio::test]
async fn rejected_files_change_nothing() {
    let w = World::new().await;
    import(&w, &w.owner, &seeded_file(), "replace").await.unwrap();
    let before = snapshot(&w).await;
    let file = seeded_file();
    let bad = [
        "not json".to_string(),
        file.replace("\"openboard\"", "\"other\""),
        edited(|f| f["version"] = json!(99)),
        file.replace("2026-11-20", "2026-11-31"),
        file.replace("\"Review\"", "\"  \""),
        edited(|f| f["lanes"][2]["status"] = json!("backlog")),
    ];
    for (i, bad) in bad.iter().enumerate() {
        let err = import(&w, &w.owner, bad, "replace").await.unwrap_err();
        assert_eq!((err.status(), err.code()), (Some(422), Some("import_invalid")), "case {i}: {err:?}");
        assert_eq!(snapshot(&w).await, before, "case {i}");
    }
}

#[tokio::test]
async fn task_with_unknown_project_rolls_back_the_whole_import() {
    let w = World::new().await;
    import(&w, &w.owner, &seeded_file(), "replace").await.unwrap();
    let before = snapshot(&w).await;
    let orphaned = edited(|f| f["tasks"][1]["project_id"] = json!("missing"));
    let err = import(&w, &w.owner, &orphaned, "replace").await.unwrap_err();
    assert_eq!(err.status(), Some(422));
    assert!(err.to_string().contains("Outline"), "{err}");
    assert_eq!(snapshot(&w).await, before);
}

#[tokio::test]
async fn one_project_from_a_file_imports_alone() {
    let w = World::new().await;
    let mut file: Value = serde_json::from_str(SAMPLE).unwrap();
    let chosen = file["projects"][1]["id"].as_str().unwrap().to_string();
    let name = file["projects"][1]["name"].clone();
    let keep = |list: &str, file: &mut Value| {
        let items: Vec<Value> = file[list]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x["project_id"] == chosen.as_str() || (list == "projects" && x["id"] == chosen.as_str()))
            .cloned()
            .collect();
        file[list] = json!(items);
    };
    for list in ["projects", "lanes", "labels", "cycles", "modules", "tasks", "pins"] {
        keep(list, &mut file);
    }
    let tasks = file["tasks"].as_array().unwrap().len();
    let summary = import(&w, &w.owner, &file.to_string(), "merge").await.unwrap();
    assert_eq!(summary["projects"], 1);
    let s = snapshot(&w).await;
    assert_eq!(s.projects.len(), 1);
    assert_eq!(s.projects.values().next().unwrap().name, name);
    assert_eq!(s.tasks.len(), tasks);
}

#[tokio::test]
async fn import_skips_cycles_and_reports_it() {
    let w = World::new().await;
    let file = edited(|f| {
        f["pins"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id": "pc", "project_id": "web", "kind": "cycle", "item_id": "s1", "sort_order": 1}))
    });
    let summary = import(&w, &w.owner, &file, "replace").await.unwrap();
    assert_eq!(summary["skipped_cycles"], 1);
    assert_eq!(summary["skipped_pins"], 1);
    assert_eq!(summary["pins"], 1);
    let s = snapshot(&w).await;
    let task = s.tasks.values().find(|t| t.title == "Draft homepage").unwrap();
    assert!(task.module_id.is_some(), "the task keeps everything but its cycle");
}

#[tokio::test]
async fn only_the_owner_and_admins_import_and_clients_are_told_to_reload() {
    let w = World::new().await;
    let p = id(&w.project(&w.owner, "Website").await);
    let (member, _) = w.join("Mia", "member", &[]).await;
    let (guest, _) = w.join("Gus", "guest", &[(p, "editor")]).await;
    for client in [&member, &guest] {
        assert_eq!(import(&w, client, &seeded_file(), "merge").await.unwrap_err().status(), Some(403));
    }
    let head: i64 = sqlx::query_scalar("SELECT event_seq FROM workspace").fetch_one(w.server.pool()).await.unwrap();
    import(&w, &w.owner, &seeded_file(), "merge").await.unwrap();
    let page: Value = member.get(&format!("/workspaces/{}/events?after={head}", w.ws)).await.unwrap();
    let kinds: Vec<&str> = page["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["import.done"]);
    // Export files may be larger than other requests (up to 20 MB).
    let big = seeded_file().replace("Hero and pricing", &"و".repeat(1_500_000));
    assert!(big.len() > 2 * 1024 * 1024);
    import(&w, &w.owner, &big, "merge").await.unwrap();
    let audit: Vec<Value> = w.owner.get(&format!("/workspaces/{}/audit", w.ws)).await.unwrap();
    assert_eq!(audit[0]["action"], "workspace.import");
}

#[tokio::test]
async fn import_keeps_icons_that_are_an_emoji_or_a_symbol_name_and_replaces_others() {
    let w = World::new().await;
    let file = edited(|f| {
        f["projects"][0]["icon"] = json!("Not An Icon!");
        f["projects"][1]["icon"] = json!("📚");
    });
    import(&w, &w.owner, &file, "replace").await.unwrap();
    let s = snapshot(&w).await;
    let icon = |name: &str| s.projects.values().find(|p| p.name == name).unwrap().icon.clone();
    assert_eq!(icon("Website"), "folder", "an icon the app can't draw becomes the default");
    assert_eq!(icon("Book"), "📚");
    let file = edited(|f| f["projects"][0]["icon"] = json!("hammer.fill"));
    import(&w, &w.owner, &file, "replace").await.unwrap();
    let s = snapshot(&w).await;
    assert_eq!(s.projects.values().find(|p| p.name == "Website").unwrap().icon, "hammer.fill");
}
