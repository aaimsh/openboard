//! The tools for pages, chat and people, against a server with API tokens: what they read and
//! write, the mentions they make, and the token's person's access.
mod common;

use common::{World, id};
use ob_cli::agent::Agent;
use serde_json::{Value, json};

async fn run(agent: &Agent, tool: &str, args: Value) -> Result<Value, String> {
    agent.call(tool, &args).await.map_err(|e| e.to_string())
}

#[tokio::test]
async fn agents_write_and_read_pages_by_title_with_mentions() {
    let w = World::new().await;
    let (_, lina_id) = w.join("Lina Haddad", "member", &[(w.web, "editor")]).await;
    let agent = w.agent(&w.owner, "write").await;

    let made = run(
        &agent,
        "create_page",
        json!({ "title": "Launch plan", "project": "WEB", "content": "# Plan\n\nAsk @lina haddad about WEB." }),
    )
    .await
    .unwrap();
    assert_eq!((made["title"].as_str(), made["place"].as_str()), (Some("Launch plan"), Some("WEB")));
    assert_eq!(made["can_edit"], true);
    // A whole name after @ becomes the mention the app stores, so Lina is told.
    let stored = made["content"].as_str().unwrap();
    assert_eq!(stored, format!("# Plan\n\nAsk @[Lina Haddad](user:{lina_id}) about WEB."));
    let page = id(&made);

    let under =
        run(&agent, "create_page", json!({ "title": "Risks", "parent": "Launch plan", "content": "None yet." }))
            .await
            .unwrap();
    assert_eq!(under["place"], "WEB", "a page under another takes its place");
    assert_eq!(under["parent_id"], json!(page));
    run(&agent, "create_page", json!({ "title": "Handbook" })).await.unwrap();

    let listed = run(&agent, "list_pages", json!({})).await.unwrap();
    let rows: Vec<(String, String, u64)> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (p["title"].as_str().unwrap().into(), p["place"].as_str().unwrap().into(), p["depth"].as_u64().unwrap())
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Handbook".into(), "Workspace".into(), 0),
            ("Launch plan".into(), "WEB".into(), 0),
            ("Risks".into(), "WEB".into(), 1)
        ]
    );
    assert_eq!(
        run(&agent, "list_pages", json!({ "project": "workspace" })).await.unwrap().as_array().unwrap().len(),
        1
    );

    let changed = run(&agent, "update_page", json!({ "id": "launch plan", "append": "- Ship it", "title": "Launch" }))
        .await
        .unwrap();
    assert_eq!(changed["title"], "Launch");
    assert!(changed["content"].as_str().unwrap().ends_with("about WEB.\n\n- Ship it"));
    let read = run(&agent, "get_page", json!({ "id": page.to_string() })).await.unwrap();
    assert_eq!(read["path"], json!(["Website"]));
    assert_eq!(read["version"], changed["version"]);

    let found = run(&agent, "search_pages", json!({ "query": "ship" })).await.unwrap();
    assert_eq!(found.as_array().unwrap().iter().map(|p| p["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Launch"]);

    let missing = run(&agent, "get_page", json!({ "id": "Nope" })).await.unwrap_err();
    assert!(missing.contains("No page called 'Nope'"), "{missing}");
    let nothing = run(&agent, "update_page", json!({ "id": "Launch" })).await.unwrap_err();
    assert_eq!(nothing, "Give a title, content or append to change the page.");
}

#[tokio::test]
async fn pages_follow_the_tokens_access() {
    let w = World::new().await;
    let secret: Value = w
        .owner
        .post(
            &format!("/workspaces/{}/projects", w.ws),
            &json!({ "name": "Secret", "key": "SEC", "visibility": "private" }),
        )
        .await
        .unwrap();
    let _ = secret;
    let owner = w.agent(&w.owner, "write").await;
    run(&owner, "create_page", json!({ "title": "Hidden", "project": "SEC" })).await.unwrap();
    run(&owner, "create_page", json!({ "title": "Shared", "project": "WEB" })).await.unwrap();
    let (sam, _) = w.join("Sam Guest", "guest", &[(w.web, "viewer")]).await;
    let sam = w.agent(&sam, "write").await;

    let titles: Vec<String> = run(&sam, "list_pages", json!({}))
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["title"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(titles, ["Shared"]);
    assert!(run(&sam, "get_page", json!({ "id": "Hidden" })).await.unwrap_err().contains("No page called"));
    assert_eq!(run(&sam, "get_page", json!({ "id": "Shared" })).await.unwrap()["can_edit"], false);
    // A viewer can't change it, and the server says so.
    let refused = run(&sam, "update_page", json!({ "id": "Shared", "append": "hi" })).await.unwrap_err();
    assert!(!refused.is_empty());
    assert!(run(&sam, "create_page", json!({ "title": "Mine" })).await.unwrap_err().contains("Guests"));

    // A read-only token reads and nothing more.
    let reader = w.agent(&w.owner, "read").await;
    assert_eq!(run(&reader, "get_page", json!({ "id": "Shared" })).await.unwrap()["title"], "Shared");
    let read_only = run(&reader, "update_page", json!({ "id": "Shared", "append": "hi" })).await.unwrap_err();
    assert_eq!(read_only, "This token can only read.");
}

#[tokio::test]
async fn agents_post_and_read_messages_in_channels_and_direct_messages() {
    let w = World::new().await;
    let (lina, lina_id) = w.join("Lina Haddad", "member", &[]).await;
    let made: Value = w
        .owner
        .post(
            &format!("/workspaces/{}/channels", w.ws),
            &json!({ "kind": "public", "name": "general", "topic": "Everything" }),
        )
        .await
        .unwrap();
    let general = id(&made);
    let agent = w.agent(&w.owner, "write").await;

    let channels = run(&agent, "list_channels", json!({})).await.unwrap();
    let general_row = channels.as_array().unwrap().iter().find(|c| c["name"] == "general").unwrap().clone();
    assert_eq!((general_row["kind"].as_str(), general_row["topic"].as_str()), (Some("public"), Some("Everything")));
    assert_eq!(general_row["can_post"], true);
    assert!(channels.as_array().unwrap().iter().any(|c| c["kind"] == "project" && c["project"] == "WEB"));

    let posted = run(&agent, "post_message", json!({ "channel": "#general", "text": "Hi @Lina Haddad, see @WEB-1" }))
        .await
        .unwrap();
    assert_eq!(posted["text"], "Hi @Lina Haddad, see @WEB-1");
    assert_eq!(posted["channel_id"], json!(general));
    // Lina got a real mention.
    let stored: Vec<Value> = lina.get(&format!("/channels/{general}/messages")).await.unwrap();
    assert_eq!(stored[0]["body"], format!("Hi @[Lina Haddad](user:{lina_id}), see @WEB-1"));
    assert_eq!(stored[0]["mentions"], json!([lina_id]));

    // A person's name opens the direct message the first time, and finds it after.
    run(&agent, "post_message", json!({ "channel": "lina.haddad@example.com", "text": "One" })).await.unwrap();
    run(&agent, "post_message", json!({ "channel": "Lina Haddad", "text": "Two" })).await.unwrap();
    let dm = run(&agent, "read_messages", json!({ "channel": "Lina Haddad" })).await.unwrap();
    assert_eq!(dm["channel"]["kind"], "direct");
    let texts: Vec<&str> = dm["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["One", "Two"]);
    assert_eq!(dm["messages"][0]["author"], "Olivia Owner");

    for n in 0..4 {
        run(&agent, "post_message", json!({ "channel": "general", "text": format!("Note {n}") })).await.unwrap();
    }
    let page = run(&agent, "read_messages", json!({ "channel": "general", "limit": 2 })).await.unwrap();
    let texts: Vec<&str> = page["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["Note 2", "Note 3"]);
    let before = page["messages"][0]["seq"].as_i64().unwrap();
    assert!(page["older"].as_str().unwrap().contains(&before.to_string()));
    let older =
        run(&agent, "read_messages", json!({ "channel": "general", "limit": 2, "before": before })).await.unwrap();
    let texts: Vec<&str> = older["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["Note 0", "Note 1"]);

    let found = run(&agent, "search_messages", json!({ "query": "note 3" })).await.unwrap();
    assert_eq!(found[0]["text"], "Note 3");
    assert_eq!(found[0]["channel"], "general");

    let people = run(&agent, "list_people", json!({})).await.unwrap();
    assert_eq!(
        people,
        json!([
            { "name": "Lina Haddad", "email": "lina.haddad@example.com", "role": "member", "me": false },
            { "name": "Olivia Owner", "email": "owner@example.com", "role": "owner", "me": true }
        ])
    );
    let unknown = run(&agent, "post_message", json!({ "channel": "random", "text": "?" })).await.unwrap_err();
    assert!(unknown.starts_with("No channel or person 'random'. Channels: general"), "{unknown}");
}

#[tokio::test]
async fn guests_see_only_their_projects_channel_and_their_own_conversations() {
    let w = World::new().await;
    let _: Value = w
        .owner
        .post(&format!("/workspaces/{}/channels", w.ws), &json!({ "kind": "public", "name": "general" }))
        .await
        .unwrap();
    let owner = w.agent(&w.owner, "write").await;
    run(&owner, "post_message", json!({ "channel": "general", "text": "Members only" })).await.unwrap();
    let (sam, _) = w.join("Sam Guest", "guest", &[(w.web, "viewer")]).await;
    let sam = w.agent(&sam, "write").await;
    let channels = run(&sam, "list_channels", json!({})).await.unwrap();
    let kinds: Vec<&str> = channels.as_array().unwrap().iter().map(|c| c["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["project"]);
    assert!(
        run(&sam, "read_messages", json!({ "channel": "general" }))
            .await
            .unwrap_err()
            .starts_with("No channel or person")
    );
    assert!(run(&sam, "search_messages", json!({ "query": "members" })).await.unwrap().as_array().unwrap().is_empty());
}
