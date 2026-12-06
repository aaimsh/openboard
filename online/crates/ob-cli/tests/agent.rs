//! The Mac app's agent tool tests (core/src/agent.rs), against a server with an API token, and
//! what Online adds: assignees, who made each change, and the token's person's access.
mod common;

use common::{World, id};
use ob_cli::agent::{Agent, TOOLS};
use ob_cli::mcp::handle_mcp;
use serde_json::{Value, json};

async fn run(agent: &Agent, tool: &str, args: Value) -> Result<Value, String> {
    agent.call(tool, &args).await.map_err(|e| e.to_string())
}

fn ids(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().filter_map(|t| t["id"].as_str()).collect()
}

fn titles(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().filter_map(|t| t["title"].as_str()).collect()
}

#[tokio::test]
async fn agents_create_edit_and_move_tasks_by_names() {
    let w = World::new().await;
    let agent = w.agent(&w.owner, "write").await;
    let created = run(
        &agent,
        "create_task",
        json!({
            "project": "web", "title": "Fix the header", "priority": "high", "type": "bug",
            "labels": ["bug"], "module": "launch", "due": "2026-12-01", "notes": "Repro on Safari."
        }),
    )
    .await
    .unwrap();
    assert_eq!(created["id"], "WEB-1");
    assert_eq!((created["status"].as_str(), created["lane"].as_str()), (Some("todo"), Some("To Do")));
    assert_eq!((created["priority"].as_str(), created["type"].as_str()), (Some("high"), Some("bug")));
    assert_eq!(created["labels"], json!(["Bug"]));
    assert_eq!(created["module"], "Launch");
    assert_eq!(created["due"], "2026-12-01");
    assert_eq!((created["project"].as_str(), created["notes"].as_str()), (Some("Website"), Some("Repro on Safari.")));
    assert_eq!(created["assignee"], Value::Null);

    let updated = run(
        &agent,
        "update_task",
        json!({
            "id": "web-1", "title": "Fix the sticky header", "append_notes": "Also on Chrome.",
            "add_labels": ["Design"], "remove_labels": ["Bug"], "status": "In Progress", "due": ""
        }),
    )
    .await
    .unwrap();
    assert_eq!(updated["title"], "Fix the sticky header");
    assert_eq!(updated["notes"], "Repro on Safari.\n\nAlso on Chrome.");
    assert_eq!(updated["labels"], json!(["Design"]));
    assert_eq!((updated["status"].as_str(), updated["lane"].as_str()), (Some("doing"), Some("In Progress")));
    assert_eq!(updated["due"], Value::Null);

    // The item was made with its first values; then each change, newest first, by whom.
    let task = run(&agent, "get_task", json!({ "id": "WEB-1" })).await.unwrap();
    let history = task["history"].as_array().unwrap();
    let fields: Vec<&str> = history.iter().filter_map(|c| c["field"].as_str()).collect();
    for field in ["created", "title", "notes", "labels", "status", "due date"] {
        assert!(fields.contains(&field), "history has no {field}: {fields:?}");
    }
    assert_eq!(fields.last(), Some(&"created"));
    assert!(history.iter().all(|c| c["by"] == "Olivia Owner" && c["at"].is_string()), "{history:?}");
    let status = history.iter().find(|c| c["field"] == "status").unwrap();
    assert_eq!((status["from"].as_str(), status["to"].as_str()), (Some("To Do"), Some("In Progress")));

    let _: Value = w
        .owner
        .post(&format!("/projects/{}/lanes", w.web), &json!({ "name": "Review", "status": "doing" }))
        .await
        .unwrap();
    run(&agent, "create_task", json!({ "project": "WEB", "title": "In review", "status": "Review", "labels": "Bug" }))
        .await
        .unwrap();
    let doing = run(&agent, "list_tasks", json!({ "project": "WEB", "status": "doing" })).await.unwrap();
    assert_eq!(doing.as_array().unwrap().len(), 2, "doing covers In Progress and Review: {doing}");
    assert_eq!(
        ids(&run(&agent, "list_tasks", json!({ "project": "WEB", "status": "review" })).await.unwrap()),
        ["WEB-2"]
    );
    assert_eq!(
        run(&agent, "list_tasks", json!({ "project": "WEB", "labels": ["Bug"] })).await.unwrap()[0]["id"],
        "WEB-2"
    );
    assert!(run(&agent, "list_tasks", json!({ "project": "WEB", "label": "Nope" })).await.is_err());
    assert_eq!(run(&agent, "delete_task", json!({ "id": "WEB-2" })).await.unwrap(), json!({ "deleted": "WEB-2" }));

    run(&agent, "update_task", json!({ "id": "WEB-1", "status": "done" })).await.unwrap();
    assert_eq!(run(&agent, "list_tasks", json!({ "project": "WEB" })).await.unwrap(), json!([]));
    assert_eq!(
        run(&agent, "list_tasks", json!({ "project": "WEB", "include_done": true }))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        run(&agent, "list_tasks", json!({ "project": "WEB", "status": "done" }))
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(run(&agent, "search_tasks", json!({ "query": "sticky" })).await.unwrap()[0]["id"], "WEB-1");
    let projects = run(&agent, "list_projects", json!({})).await.unwrap();
    assert_eq!((projects[0]["key"].as_str(), projects[0]["done_tasks"].as_i64()), (Some("WEB"), Some(1)));
    assert_eq!(projects[0]["open_tasks"], 0);
    assert_eq!(projects[0]["access"], "manage");
    assert_eq!(projects[0]["labels"], json!(["Bug", "Design"]));
    assert_eq!(projects[0]["modules"], json!(["Launch"]));
    assert_eq!(projects[0]["assignable"], json!(["Olivia Owner"]));
    let lanes: Vec<(&str, &str)> = projects[0]["lanes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["name"].as_str().unwrap(), l["status"].as_str().unwrap()))
        .collect();
    // In board order: a new lane goes before Done.
    assert_eq!(
        lanes,
        [("Backlog", "backlog"), ("To Do", "todo"), ("In Progress", "doing"), ("Review", "doing"), ("Done", "done")]
    );
}

#[tokio::test]
async fn bad_names_explain_what_exists_and_change_nothing() {
    let w = World::new().await;
    let agent = w.agent(&w.owner, "write").await;
    let all = json!({ "project": "WEB", "include_done": true });
    let error =
        run(&agent, "create_task", json!({ "project": "WEB", "title": "X", "labels": ["Nope"] })).await.unwrap_err();
    assert_eq!(error, "No label 'Nope' in WEB. Labels: Bug, Design.");
    assert_eq!(run(&agent, "list_tasks", all.clone()).await.unwrap(), json!([]));

    assert_eq!(
        run(&agent, "create_task", json!({ "project": "NOPE", "title": "X" })).await.unwrap_err(),
        "No project 'NOPE'. Projects: WEB (Website)."
    );
    assert!(run(&agent, "get_task", json!({ "id": "WEB" })).await.unwrap_err().contains("look like WEB-12"));
    assert_eq!(run(&agent, "update_task", json!({ "id": "web-9" })).await.unwrap_err(), "No task WEB-9.");
    assert_eq!(
        run(&agent, "create_task", json!({ "project": "WEB", "title": "X", "status": "later" })).await.unwrap_err(),
        "No lane 'later' in WEB. Lanes: Backlog, To Do, In Progress, Done."
    );
    assert_eq!(
        run(&agent, "create_task", json!({ "project": "WEB", "title": "X", "priority": "huge" })).await.unwrap_err(),
        "Priority 'huge' is not one of none, low, medium, high, urgent."
    );
    assert_eq!(
        run(&agent, "create_task", json!({ "project": "WEB", "title": "X", "type": "chore" })).await.unwrap_err(),
        "Type 'chore' is not one of task, bug, feature, improvement."
    );
    assert_eq!(
        run(&agent, "create_task", json!({ "project": "WEB", "title": "X", "due": "2026-13-01" })).await.unwrap_err(),
        "'2026-13-01' is not a date in YYYY-MM-DD form."
    );
    assert_eq!(
        run(&agent, "create_task", json!({ "project": "WEB", "title": "X", "module": "Nope" })).await.unwrap_err(),
        "No module 'Nope' in WEB. Modules: Launch."
    );
    assert_eq!(
        run(&agent, "create_task", json!({ "project": "WEB", "title": "  " })).await.unwrap_err(),
        "'title' is required."
    );
    assert_eq!(run(&agent, "list_tasks", json!({})).await.unwrap_err(), "'project' is required.");
    assert_eq!(run(&agent, "drop_tables", json!({})).await.unwrap_err(), "Unknown tool 'drop_tables'.");
    assert_eq!(run(&agent, "list_tasks", all.clone()).await.unwrap(), json!([]));

    run(&agent, "create_task", json!({ "project": "WEB", "title": "Keep" })).await.unwrap();
    // Archive hides it, get_task still finds it, restore brings it back.
    assert_eq!(run(&agent, "archive_task", json!({ "id": "WEB-1" })).await.unwrap()["archived"], true);
    assert_eq!(run(&agent, "list_tasks", json!({ "project": "WEB" })).await.unwrap(), json!([]));
    assert_eq!(run(&agent, "search_tasks", json!({ "query": "keep" })).await.unwrap(), json!([]));
    assert_eq!(
        ids(&run(&agent, "list_tasks", json!({ "project": "WEB", "archived": true })).await.unwrap()),
        ["WEB-1"]
    );
    assert_eq!(run(&agent, "get_task", json!({ "id": "WEB-1" })).await.unwrap()["archived"], true);
    assert!(run(&agent, "restore_task", json!({ "id": "WEB-1" })).await.unwrap().get("archived").is_none());
    assert_eq!(ids(&run(&agent, "list_tasks", json!({ "project": "WEB" })).await.unwrap()), ["WEB-1"]);
    let fields: Vec<String> = run(&agent, "get_task", json!({ "id": "WEB-1" })).await.unwrap()["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["field"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(fields, ["restored", "archived", "created"]);
    assert_eq!(run(&agent, "delete_task", json!({ "id": "WEB-1" })).await.unwrap()["deleted"], "WEB-1");
    assert!(!TOOLS.iter().any(|tool| tool.name == "delete_task"));
}

#[tokio::test]
async fn new_work_items_go_to_the_bottom_of_the_first_to_do_lane_unless_top_or_another_lane() {
    let w = World::new().await;
    let agent = w.agent(&w.owner, "write").await;
    for title in ["One", "Two"] {
        run(&agent, "create_task", json!({ "project": "WEB", "title": title })).await.unwrap();
    }
    run(&agent, "create_task", json!({ "project": "WEB", "title": "Urgent", "top": true })).await.unwrap();
    let later = run(&agent, "create_task", json!({ "project": "Website", "title": "Later", "status": "backlog" }))
        .await
        .unwrap();
    assert_eq!((later["status"].as_str(), later["lane"].as_str()), (Some("backlog"), Some("Backlog")));
    assert_eq!(
        titles(&run(&agent, "list_tasks", json!({ "project": "WEB", "status": "todo" })).await.unwrap()),
        ["Urgent", "One", "Two"]
    );
    // Board order: lane by lane.
    assert_eq!(
        titles(&run(&agent, "list_tasks", json!({ "project": "WEB" })).await.unwrap()),
        ["Later", "Urgent", "One", "Two"]
    );
    // Moving puts it at the top of its new lane, like the app.
    run(&agent, "update_task", json!({ "id": "WEB-4", "status": "todo" })).await.unwrap();
    assert_eq!(
        titles(&run(&agent, "list_tasks", json!({ "project": "WEB", "status": "To Do" })).await.unwrap()),
        ["Later", "Urgent", "One", "Two"]
    );
}

#[tokio::test]
async fn agents_assign_people_by_name_email_or_me_and_only_people_who_can_change_the_project() {
    let w = World::new().await;
    let (_lina, _) = w.join("Lina Haddad", "member", &[]).await;
    let (_sam, _) = w.join("Sam Guest", "guest", &[(w.web, "viewer")]).await;
    let agent = w.agent(&w.owner, "write").await;

    let mine =
        run(&agent, "create_task", json!({ "project": "WEB", "title": "Mine", "assignee": "me" })).await.unwrap();
    assert_eq!(mine["assignee"], "Olivia Owner");
    let theirs = run(
        &agent,
        "create_task",
        json!({ "project": "WEB", "title": "Theirs", "assignee": "LINA.haddad@example.com" }),
    )
    .await
    .unwrap();
    assert_eq!(theirs["assignee"], "Lina Haddad");
    run(&agent, "create_task", json!({ "project": "WEB", "title": "Open" })).await.unwrap();
    let projects = run(&agent, "list_projects", json!({})).await.unwrap();
    assert_eq!(projects[0]["assignable"], json!(["Lina Haddad", "Olivia Owner"]), "Sam can only view WEB");

    // Filters: someone, me, nobody.
    let list = async |assignee: &str| {
        ids(&run(&agent, "list_tasks", json!({ "project": "WEB", "assignee": assignee })).await.unwrap())
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(list("Lina Haddad").await, ["WEB-2"]);
    assert_eq!(list("me").await, ["WEB-1"]);
    assert_eq!(list("none").await, ["WEB-3"]);
    assert_eq!(list("").await, ["WEB-1", "WEB-2", "WEB-3"], "an empty filter is no filter");

    // Reassigned by name, then unassigned; the history says who had it.
    let moved = run(&agent, "update_task", json!({ "id": "WEB-1", "assignee": "lina haddad" })).await.unwrap();
    assert_eq!(moved["assignee"], "Lina Haddad");
    assert_eq!(
        run(&agent, "update_task", json!({ "id": "WEB-1", "assignee": "" })).await.unwrap()["assignee"],
        Value::Null
    );
    let history = run(&agent, "get_task", json!({ "id": "WEB-1" })).await.unwrap()["history"].clone();
    let changes: Vec<(&str, &str)> = history
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["field"] == "assignee")
        .map(|c| (c["from"].as_str().unwrap(), c["to"].as_str().unwrap()))
        .collect();
    assert_eq!(changes, [("Lina Haddad", ""), ("Olivia Owner", "Lina Haddad")]);

    // Someone who can only view WEB, or no one by that name: refused with who can be, nothing changes.
    assert_eq!(
        run(&agent, "update_task", json!({ "id": "WEB-3", "assignee": "Sam Guest" })).await.unwrap_err(),
        "Sam Guest can't be assigned in WEB: only people who can change it can. People who can be assigned: Lina Haddad, Olivia Owner."
    );
    assert_eq!(
        run(&agent, "create_task", json!({ "project": "WEB", "title": "X", "assignee": "Nobody" })).await.unwrap_err(),
        "No one called 'Nobody' in Team. People who can be assigned in WEB: Lina Haddad, Olivia Owner."
    );
    assert_eq!(list("none").await, ["WEB-1", "WEB-3"]);
    assert_eq!(
        ids(&run(&agent, "list_tasks", json!({ "project": "WEB", "include_done": true })).await.unwrap()).len(),
        3
    );

    // Archived work keeps the filters.
    run(&agent, "archive_task", json!({ "id": "WEB-2" })).await.unwrap();
    let archived = async |assignee: &str| {
        let listed = run(&agent, "list_tasks", json!({ "project": "WEB", "archived": true, "assignee": assignee }));
        ids(&listed.await.unwrap()).iter().map(|s| s.to_string()).collect::<Vec<_>>()
    };
    assert_eq!(archived("Lina Haddad").await, ["WEB-2"]);
    assert!(archived("none").await.is_empty());
}

#[tokio::test]
async fn an_agent_is_its_tokens_person_with_their_access_and_its_changes_are_theirs() {
    let w = World::new().await;
    let secret: Value = w
        .owner
        .post(
            &format!("/workspaces/{}/projects", w.ws),
            &json!({ "name": "Secret", "key": "SEC", "visibility": "private" }),
        )
        .await
        .unwrap();
    let (sam, _) = w.join("Sam Guest", "guest", &[(w.web, "viewer")]).await;
    let (lina, _) = w.join("Lina Haddad", "member", &[]).await;
    let owner = w.agent(&w.owner, "write").await;
    run(&owner, "create_task", json!({ "project": "SEC", "title": "Hidden" })).await.unwrap();
    run(&owner, "create_task", json!({ "project": "WEB", "title": "Visible" })).await.unwrap();

    // Sam sees WEB only and can read it, not change it; the hidden project doesn't exist for them.
    let sam = w.agent(&sam, "write").await;
    let projects = run(&sam, "list_projects", json!({})).await.unwrap();
    assert_eq!(projects.as_array().unwrap().len(), 1);
    assert_eq!((projects[0]["key"].as_str(), projects[0]["access"].as_str()), (Some("WEB"), Some("view")));
    assert_eq!(run(&sam, "get_task", json!({ "id": "WEB-1" })).await.unwrap()["title"], "Visible");
    assert_eq!(
        run(&sam, "update_task", json!({ "id": "WEB-1", "title": "Mine now" })).await.unwrap_err(),
        "You can view this project but not change it."
    );
    assert_eq!(
        run(&sam, "create_task", json!({ "project": "WEB", "title": "X" })).await.unwrap_err(),
        "You can view this project but not change it."
    );
    assert_eq!(
        run(&sam, "get_task", json!({ "id": "SEC-1" })).await.unwrap_err(),
        "No project 'SEC'. Projects: WEB (Website)."
    );
    assert_eq!(run(&sam, "search_tasks", json!({ "query": "hidden" })).await.unwrap(), json!([]));

    // A read-only token reads and changes nothing.
    let (reader_secret, reader_id) = w.token(&w.owner, "read").await;
    let reader = Agent::new(&w.server.base, &reader_secret);
    assert_eq!(ids(&run(&reader, "list_tasks", json!({ "project": "WEB" })).await.unwrap()), ["WEB-1"]);
    assert_eq!(run(&reader, "archive_task", json!({ "id": "WEB-1" })).await.unwrap_err(), "This token can only read.");
    assert_eq!(
        run(&reader, "create_task", json!({ "project": "WEB", "title": "X" })).await.unwrap_err(),
        "This token can only read."
    );

    // Lina's agent changes WEB-1: Lina's change, in the history and in everyone's app.
    let lina_agent = w.agent(&lina, "write").await;
    run(&lina_agent, "update_task", json!({ "id": "WEB-1", "priority": "urgent" })).await.unwrap();
    let change = &run(&owner, "get_task", json!({ "id": "WEB-1" })).await.unwrap()["history"][0];
    assert_eq!((change["field"].as_str(), change["by"].as_str()), (Some("priority"), Some("Lina Haddad")));
    let page: Value = w.owner.get(&format!("/workspaces/{}/events?after=0", w.ws)).await.unwrap();
    let lina_id = common::id(&lina.get::<Value>("/me").await.unwrap()["user"]);
    assert!(
        page["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "task.updated" && e["actor"] == json!(lina_id) && e["data"]["priority"] == "urgent"),
        "{page}"
    );

    // Revoked, it says what to do.
    w.revoke(&w.owner, reader_id).await;
    let ended = run(&reader, "list_projects", json!({})).await.unwrap_err();
    assert!(
        ended.contains("revoked or has expired")
            && ended.contains("Account > API Tokens")
            && ended.contains("ob login"),
        "{ended}"
    );
    let _ = id(&secret);
}

#[tokio::test]
async fn whoami_names_the_person_the_workspace_and_the_token() {
    let w = World::new().await;
    let agent = w.agent(&w.owner, "read").await;
    let who = agent.whoami().await.unwrap();
    assert_eq!(who["name"], "Olivia Owner");
    assert_eq!(who["email"], "owner@example.com");
    assert_eq!(who["workspace"], "Team");
    assert_eq!(who["role"], "owner");
    assert_eq!(who["server"], w.server.base);
    assert_eq!(who["token"]["name"], "Agent");
    assert_eq!(who["token"]["access"], "read only");
    assert!(who["token"]["expires_at"].is_string());

    let nowhere = Agent::new("http://127.0.0.1:9", "obo_x");
    let error = nowhere.whoami().await.unwrap_err().to_string();
    assert!(error.starts_with("Couldn't reach a server at http://127.0.0.1:9"), "{error}");
    let wrong = Agent::new(&w.server.base, "obo_wrong");
    assert!(wrong.whoami().await.unwrap_err().to_string().contains("revoked or has expired"));

    // Another web server, or a proxy whose server isn't running: said so, nothing taken from it.
    let site = answering(
        "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ncontent-length: 13\r\nconnection: close\r\n\r\n<html></html>",
    );
    assert_eq!(
        Agent::new(&site, "obo_x").whoami().await.unwrap_err().to_string(),
        format!("{site} doesn't look like an OpenBoard Online server.")
    );
    let proxy = answering("HTTP/1.1 502 Bad Gateway\r\ncontent-length: 11\r\nconnection: close\r\n\r\nBad Gateway");
    assert_eq!(
        Agent::new(&proxy, "obo_x").call("list_projects", &json!({})).await.unwrap_err().to_string(),
        format!(
            "{proxy} answered 502 without saying why. Check the address, and that OpenBoard Online is running there."
        )
    );
}

/// A web server that answers every request with `answer`.
fn answering(answer: &'static str) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut request = [0u8; 4096];
            let _ = std::io::Read::read(&mut stream, &mut request);
            let _ = std::io::Write::write_all(&mut stream, answer.as_bytes());
        }
    });
    base
}

#[tokio::test]
async fn mcp_calls_reach_the_server_as_the_tokens_person() {
    let w = World::new().await;
    let agent = w.agent(&w.owner, "write").await;
    let call = async |tool: &str, args: &Value| agent.call(tool, args).await.map_err(|e| e.to_string());
    let ask = async |name: &str, arguments: Value| {
        let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
        handle_mcp(&message, &call).await.unwrap()["result"].clone()
    };
    let created = ask("create_task", json!({ "project": "WEB", "title": "From MCP" })).await;
    assert_eq!(created["isError"], false);
    let task: Value = serde_json::from_str(created["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!((task["id"].as_str(), task["title"].as_str()), (Some("WEB-1"), Some("From MCP")));

    let refused = ask("delete_task", json!({ "id": "WEB-1" })).await;
    assert_eq!(refused["isError"], true);
    let bad = ask("update_task", json!({ "id": "WEB-1", "priority": "huge" })).await;
    assert_eq!(bad["isError"], true);
    assert_eq!(bad["content"][0]["text"], "Priority 'huge' is not one of none, low, medium, high, urgent.");
    let listed = ask("list_tasks", json!({ "project": "WEB" })).await;
    assert!(listed["content"][0]["text"].as_str().unwrap().contains("From MCP"));
}
