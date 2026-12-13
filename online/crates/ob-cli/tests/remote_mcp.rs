//! The server's `/mcp` endpoint (Streamable HTTP), as an MCP client such as Claude Code uses it:
//! one JSON-RPC message per POST, an API token as the bearer.
mod common;

use common::{World, id};
use reqwest::StatusCode;
use serde_json::{Value, json};

struct Remote {
    http: reqwest::Client,
    url: String,
}

impl Remote {
    fn new(w: &World) -> Self {
        Self { http: reqwest::Client::new(), url: format!("{}/mcp", w.server.base) }
    }

    async fn post(
        &self,
        token: Option<&str>,
        message: &Value,
        headers: &[(&str, &str)],
    ) -> (StatusCode, reqwest::header::HeaderMap, Value) {
        let mut request = self
            .http
            .post(&self.url)
            .header("accept", "application/json, text/event-stream")
            .header("content-type", "application/json")
            .body(message.to_string());
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.send().await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let text = response.text().await.unwrap();
        (status, headers, if text.is_empty() { Value::Null } else { serde_json::from_str(&text).unwrap() })
    }

    async fn call(&self, token: &str, name: &str, arguments: Value) -> (bool, Value) {
        let message = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
        let (status, _, answer) = self.post(Some(token), &message, &[("mcp-protocol-version", "2025-11-25")]).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(answer["id"], 7);
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap();
        let error = result["isError"].as_bool().unwrap();
        (error, if error { json!(text) } else { serde_json::from_str(text).unwrap() })
    }
}

#[tokio::test]
async fn an_mcp_client_connects_with_an_api_token_and_works_as_its_person() {
    let w = World::new().await;
    let remote = Remote::new(&w);
    let (token, token_id) = w.token(&w.owner, "write").await;

    let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
    let (status, headers, answer) = remote.post(Some(&token), &init, &[]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-type"], "application/json");
    assert_eq!(headers["cache-control"], "no-store");
    assert!(headers.get("mcp-session-id").is_none(), "no sessions");
    assert_eq!(answer["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(answer["result"]["serverInfo"]["name"], "openboard-online");
    assert!(answer["result"]["instructions"].as_str().unwrap().contains("## Pages"));

    let (status, _, body) =
        remote.post(Some(&token), &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }), &[]).await;
    assert_eq!((status, body), (StatusCode::ACCEPTED, Value::Null));

    let (_, _, list) =
        remote.post(Some(&token), &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }), &[]).await;
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), ob_cli::agent::TOOLS.len());
    assert!(tools.iter().any(|t| t["name"] == "post_message"));

    let (error, task) =
        remote.call(&token, "create_task", json!({ "project": "WEB", "title": "From afar", "assignee": "me" })).await;
    assert!(!error, "{task}");
    assert_eq!((task["id"].as_str(), task["assignee"].as_str()), (Some("WEB-1"), Some("Olivia Owner")));
    // It is in the app for everyone, made by the token's person.
    let snapshot: Value = w.owner.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    let made = snapshot["tasks"].as_object().unwrap().values().find(|t| t["title"] == "From afar").unwrap();
    let history: Vec<Value> = w.owner.get(&format!("/tasks/{}/history", id(made))).await.unwrap();
    assert!(history.iter().all(|c| c["actor_id"] == json!(w.owner_id)));
    let (error, page) = remote.call(&token, "create_page", json!({ "title": "Notes", "content": "See WEB-1" })).await;
    assert!(!error, "{page}");
    assert_eq!(page["place"], "Workspace");

    // A tool's refusal is a result the agent reads, not a protocol error.
    let (error, why) = remote.call(&token, "update_task", json!({ "id": "WEB-9" })).await;
    assert!(error);
    assert_eq!(why, "No task WEB-9.");
    let (_, _, unknown) =
        remote.post(Some(&token), &json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }), &[]).await;
    assert_eq!(unknown["error"]["code"], -32601);

    // A revoked token is told so.
    w.revoke(&w.owner, token_id).await;
    let (status, headers, answer) = remote.post(Some(&token), &init, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers["www-authenticate"].to_str().unwrap().starts_with("Bearer"));
    assert!(answer["error"]["message"].as_str().unwrap().contains("no longer works"));
}

#[tokio::test]
async fn read_only_tokens_and_guests_keep_their_limits_over_mcp() {
    let w = World::new().await;
    let remote = Remote::new(&w);
    let _: Value = w
        .owner
        .post(
            &format!("/workspaces/{}/projects", w.ws),
            &json!({ "name": "Secret", "key": "SEC", "visibility": "private" }),
        )
        .await
        .unwrap();
    let (owner, _) = w.token(&w.owner, "write").await;
    assert!(!remote.call(&owner, "create_task", json!({ "project": "SEC", "title": "Hidden" })).await.0);
    assert!(!remote.call(&owner, "create_task", json!({ "project": "WEB", "title": "Shared" })).await.0);

    // A read-only token is offered the reading tools only, and refused the rest.
    let (reader, _) = w.token(&w.owner, "read").await;
    let (_, _, list) =
        remote.post(Some(&reader), &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }), &[]).await;
    let names: Vec<&str> =
        list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"list_tasks") && names.contains(&"read_messages"));
    assert!(!names.contains(&"create_task") && !names.contains(&"post_message"), "{names:?}");
    assert_eq!(
        remote.call(&reader, "create_task", json!({ "project": "WEB", "title": "No" })).await,
        (true, json!("This token can only read."))
    );
    assert_eq!(remote.call(&reader, "get_task", json!({ "id": "SEC-1" })).await.1["title"], "Hidden");

    // A guest sees their project only; the other one doesn't exist for them.
    let (sam, _) = w.join("Sam Guest", "guest", &[(w.web, "viewer")]).await;
    let (guest, _) = w.token(&sam, "write").await;
    let (_, projects) = remote.call(&guest, "list_projects", json!({})).await;
    assert_eq!(projects.as_array().unwrap().iter().map(|p| p["key"].as_str().unwrap()).collect::<Vec<_>>(), ["WEB"]);
    let (error, why) = remote.call(&guest, "get_task", json!({ "id": "SEC-1" })).await;
    assert!(error);
    assert!(why.as_str().unwrap().starts_with("No project 'SEC'"), "{why}");
    let (error, _) = remote.call(&guest, "update_task", json!({ "id": "WEB-1", "title": "Mine now" })).await;
    assert!(error, "a viewer can't change it");
}

#[tokio::test]
async fn the_endpoint_refuses_what_isnt_an_agent_with_a_token() {
    let w = World::new().await;
    let remote = Remote::new(&w);
    let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
    let (token, _) = w.token(&w.owner, "write").await;

    let (status, headers, answer) = remote.post(None, &ping, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers.contains_key("www-authenticate"));
    assert!(answer["error"]["message"].as_str().unwrap().contains("API Tokens"));
    assert_eq!(remote.post(Some("obo_nottherealthing"), &ping, &[]).await.0, StatusCode::UNAUTHORIZED);
    // A sign-in is not an API token.
    let sign_in = w.owner.token().unwrap().to_string();
    assert_eq!(remote.post(Some(&sign_in), &ping, &[]).await.0, StatusCode::UNAUTHORIZED);

    // Another site's page can't use it, even with a token.
    let (status, _, _) = remote.post(Some(&token), &ping, &[("origin", "https://evil.example")]).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, answer) = remote.post(Some(&token), &ping, &[]).await;
    assert_eq!((status, &answer["result"]), (StatusCode::OK, &json!({})));

    // A protocol version it doesn't speak is refused with the ones it does.
    let (status, _, answer) = remote.post(Some(&token), &ping, &[("mcp-protocol-version", "1900-01-01")]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(answer["error"]["code"], -32022);
    assert_eq!(answer["error"]["data"]["supported"][0], "2025-11-25");

    let (status, _, answer) = remote.post(Some(&token), &json!([ping]), &[]).await;
    assert_eq!((status, answer["error"]["code"].as_i64()), (StatusCode::BAD_REQUEST, Some(-32600)));
    let bad = remote.http.post(&remote.url).bearer_auth(&token).body("{nope").send().await.unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // No streams and no sessions to end.
    for method in [reqwest::Method::GET, reqwest::Method::DELETE] {
        let response = remote.http.request(method, &remote.url).bearer_auth(&token).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(response.headers()["allow"], "POST");
    }
}
