//! M7: API tokens. A person makes them in the app for their agents; a token acts as its person,
//! in one workspace, with their access at each request. Read-only tokens read; no token manages
//! credentials or does what needs the owner or an admin.
mod common;

use std::collections::BTreeSet;
use std::time::Duration;

use common::{PASSWORD, World, id};
use ob_sdk::{Client, SdkError};
use ob_shared::wire::{Live, ServerFrame};
use reqwest::Method;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

async fn make(w: &World, client: &Client, body: Value) -> Result<Value, SdkError> {
    client.post(&format!("/workspaces/{}/api-tokens", w.ws), &body).await
}

async fn list(w: &World, client: &Client) -> Result<Vec<Value>, SdkError> {
    client.get(&format!("/workspaces/{}/api-tokens", w.ws)).await
}

async fn revoke(w: &World, client: &Client, token: Uuid) -> Result<(), SdkError> {
    client.delete(&format!("/workspaces/{}/api-tokens/{token}", w.ws)).await
}

/// A token's client: the server, with the token's secret.
async fn token_client(w: &World, client: &Client, name: &str, scope: &str) -> (Client, Uuid) {
    let made = make(w, client, json!({ "name": name, "scope": scope, "expires_in_days": 90 })).await.unwrap();
    (w.anon().with_token(made["secret"].as_str().unwrap()), id(&made["token"]))
}

fn days_from_now(v: &Value) -> i64 {
    let at: chrono::DateTime<chrono::Utc> = v.as_str().unwrap().parse().unwrap();
    (at - chrono::Utc::now()).num_hours().div_euclid(24) + 1
}

#[tokio::test]
async fn a_person_makes_lists_and_revokes_tokens_from_the_app_and_only_the_hash_is_kept() {
    let w = World::new().await;
    let made = make(&w, &w.owner, json!({ "name": "Claude on my laptop", "scope": "write", "expires_in_days": 90 }))
        .await
        .unwrap();
    let secret = made["secret"].as_str().unwrap().to_string();
    assert!(secret.starts_with("obo_") && secret.len() == 4 + 43, "{secret}");
    let token = &made["token"];
    assert_eq!(token["name"], "Claude on my laptop");
    assert_eq!(token["scope"], "write");
    assert_eq!(token["last_used_at"], Value::Null);
    assert_eq!(days_from_now(&token["expires_at"]), 90);
    assert!(token.get("secret").is_none());

    // Only its SHA-256 is kept, as an API token of this workspace.
    let (kind, hash, ws, label): (String, Vec<u8>, Option<Uuid>, String) =
        sqlx::query_as("SELECT kind, token_hash, workspace_id, label FROM auth_token WHERE id = $1")
            .bind(id(token))
            .fetch_one(w.server.pool())
            .await
            .unwrap();
    assert_eq!((kind.as_str(), ws, label.as_str()), ("api", Some(w.ws), "Claude on my laptop"));
    assert_eq!(hash, Sha256::digest(secret.as_bytes()).to_vec());
    let stored: Vec<String> =
        sqlx::query_scalar("SELECT label FROM auth_token").fetch_all(w.server.pool()).await.unwrap();
    assert!(stored.iter().all(|l| !l.contains(&secret)));

    // It works, and the list says when it was last used. Newest first; never the secret.
    let agent = w.anon().with_token(&secret);
    let me: Value = agent.get("/me").await.unwrap();
    assert_eq!(id(&me["user"]), w.owner_id);
    // `ob whoami` names the token; the app's own session isn't one.
    assert_eq!(me["token"]["name"], "Claude on my laptop");
    assert_eq!(me["token"]["scope"], "write");
    assert_eq!(days_from_now(&me["token"]["expires_at"]), 90);
    assert_eq!(id(&me["token"]), id(token));
    let app: Value = w.owner.get("/me").await.unwrap();
    assert!(app.get("token").is_none(), "{app}");
    make(&w, &w.owner, json!({ "name": "Read only", "scope": "read", "expires_in_days": null })).await.unwrap();
    let tokens = list(&w, &w.owner).await.unwrap();
    let names: Vec<&str> = tokens.iter().filter_map(|t| t["name"].as_str()).collect();
    assert_eq!(names, ["Read only", "Claude on my laptop"]);
    assert_eq!(tokens[0]["expires_at"], Value::Null, "never expires");
    assert_eq!(tokens[0]["scope"], "read");
    assert!(tokens[1]["last_used_at"].is_string());
    assert!(!serde_json::to_string(&tokens).unwrap().contains(&secret));

    // A token can't make, list or revoke tokens.
    for refused in [
        make(&w, &agent, json!({ "name": "Another", "scope": "write" })).await.map(|_| ()),
        list(&w, &agent).await.map(|_| ()),
        revoke(&w, &agent, id(token)).await,
    ] {
        assert_eq!(refused.unwrap_err().status(), Some(403));
    }

    // Revoked: it stops working, leaves the list, and can't be revoked twice.
    revoke(&w, &w.owner, id(token)).await.unwrap();
    assert_eq!(agent.get::<Value>("/me").await.unwrap_err().status(), Some(401));
    assert_eq!(list(&w, &w.owner).await.unwrap().len(), 1);
    assert_eq!(revoke(&w, &w.owner, id(token)).await.unwrap_err().status(), Some(404));

    // The audit log has both, with the name and access, never the secret.
    let audit: Vec<Value> = w.owner.get(&format!("/workspaces/{}/audit", w.ws)).await.unwrap();
    let rows: Vec<(&str, &str, &str)> = audit
        .iter()
        .filter(|a| a["action"].as_str().unwrap().starts_with("api_token."))
        .map(|a| {
            (a["action"].as_str().unwrap(), a["data"]["name"].as_str().unwrap(), a["data"]["scope"].as_str().unwrap())
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("api_token.revoked", "Claude on my laptop", "write"),
            ("api_token.created", "Read only", "read"),
            ("api_token.created", "Claude on my laptop", "write"),
        ]
    );
    assert!(!serde_json::to_string(&audit).unwrap().contains(&secret));
}

#[tokio::test]
async fn a_token_needs_a_one_line_name_an_access_and_an_expiry_of_a_year_or_less() {
    let w = World::new().await;
    for (body, field) in [
        (json!({ "name": "  ", "scope": "write" }), "name"),
        (json!({ "name": "x".repeat(61), "scope": "write" }), "name"),
        (json!({ "name": "two\nlines", "scope": "write" }), "name"),
        (json!({ "name": "Agent", "scope": "admin" }), "scope"),
        (json!({ "name": "Agent", "scope": "write", "expires_in_days": 0 }), "expires_in_days"),
        (json!({ "name": "Agent", "scope": "write", "expires_in_days": 366 }), "expires_in_days"),
    ] {
        let refused = make(&w, &w.owner, body.clone()).await.unwrap_err();
        assert_eq!((refused.status(), refused.field()), (Some(422), Some(field)), "{body}");
    }
    assert!(list(&w, &w.owner).await.unwrap().is_empty(), "nothing made");
    let made =
        make(&w, &w.owner, json!({ "name": "x".repeat(60), "scope": "read", "expires_in_days": 365 })).await.unwrap();
    assert_eq!(days_from_now(&made["token"]["expires_at"]), 365);
    // No expiry given: 90 days.
    let made = make(&w, &w.owner, json!({ "name": "Default", "scope": "write" })).await.unwrap();
    assert_eq!(days_from_now(&made["token"]["expires_at"]), 90);

    // Past its time it answers 401, and the list still shows it, expired.
    sqlx::query("UPDATE auth_token SET expires_at = now() - interval '1 minute' WHERE id = $1")
        .bind(id(&made["token"]))
        .execute(w.server.pool())
        .await
        .unwrap();
    let agent = w.anon().with_token(made["secret"].as_str().unwrap());
    assert_eq!(agent.get::<Value>("/me").await.unwrap_err().status(), Some(401));
    let listed = list(&w, &w.owner).await.unwrap();
    let expired = listed.iter().find(|t| t["name"] == "Default").unwrap();
    let at: chrono::DateTime<chrono::Utc> = expired["expires_at"].as_str().unwrap().parse().unwrap();
    assert!(at < chrono::Utc::now());
}

#[tokio::test]
async fn a_token_acts_as_its_person_with_their_access_in_its_workspace_only() {
    let w = World::new().await;
    let open = id(&w.project(&w.owner, "Website").await);
    let private = id(&w.private_project(&w.owner, "Secret").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (agent, _) = token_client(&w, &member, "Mia's agent", "write").await;

    // It sees what Mia sees: the open project, not the private one.
    let snap: Value = agent.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    let keys: BTreeSet<&str> =
        snap["projects"].as_object().unwrap().values().filter_map(|p| p["key"].as_str()).collect();
    assert_eq!(keys, BTreeSet::from(["WEB"]));
    assert_eq!(agent.get::<Value>(&format!("/projects/{private}")).await.unwrap_err().status(), Some(404));

    // What it changes is Mia's, in the history.
    let lane = w.lane(&w.owner, open, "todo").await;
    let task = w.task(&agent, lane, open, "From the agent").await;
    assert_eq!(task["created_by"].as_str().unwrap().parse::<Uuid>().unwrap(), member_id);
    let history: Vec<Value> = w.owner.get(&format!("/tasks/{}/history", id(&task))).await.unwrap();
    assert_eq!(history[0]["actor_id"].as_str().unwrap().parse::<Uuid>().unwrap(), member_id);

    // Mia's access changes, and so does the token's at its next request.
    w.owner
        .put::<_, Value>(&format!("/projects/{private}/members/{member_id}"), &json!({ "role": "viewer" }))
        .await
        .unwrap();
    assert!(agent.get::<Value>(&format!("/projects/{private}")).await.is_ok());

    // Another workspace of Mia's is not the token's.
    let other = Uuid::new_v4();
    sqlx::query("INSERT INTO workspace (id, name, slug) VALUES ($1, 'Other', 'other')")
        .bind(other)
        .execute(w.server.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO workspace_member (workspace_id, user_id, role) VALUES ($1, $2, 'member')")
        .bind(other)
        .bind(member_id)
        .execute(w.server.pool())
        .await
        .unwrap();
    assert!(member.get::<Value>(&format!("/workspaces/{other}")).await.is_ok());
    assert_eq!(agent.get::<Value>(&format!("/workspaces/{other}")).await.unwrap_err().status(), Some(404));
    let me: Value = agent.get("/me").await.unwrap();
    let wss: Vec<Uuid> = me["workspaces"].as_array().unwrap().iter().map(id).collect();
    assert_eq!(wss, [w.ws], "a token's /me names its own workspace only");

    // Deactivating Mia revokes it.
    w.owner
        .post::<_, Value>(&format!("/workspaces/{}/members/{member_id}/deactivate", w.ws), &json!({}))
        .await
        .unwrap();
    assert_eq!(agent.get::<Value>("/me").await.unwrap_err().status(), Some(401));
}

#[tokio::test]
async fn changing_or_resetting_a_password_signs_out_sessions_and_keeps_tokens() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let (agent, _) = token_client(&w, &member, "Agent", "write").await;
    let other = w.sign_in("mia.member@example.com").await;
    member
        .post::<_, Value>("/me/password", &json!({ "current_password": PASSWORD, "new_password": "a new password" }))
        .await
        .unwrap();
    assert_eq!(other.get::<Value>("/me").await.unwrap_err().status(), Some(401), "the other session ends");
    assert!(agent.get::<Value>("/me").await.is_ok(), "the token stays");

    // An admin's reset link, used: sessions end, the token stays.
    let link: Value =
        w.owner.post(&format!("/workspaces/{}/members/{member_id}/password-reset", w.ws), &json!({})).await.unwrap();
    let reset = link["token"].as_str().unwrap();
    w.anon()
        .post::<_, Value>(&format!("/password-resets/{reset}"), &json!({ "password": "a third password" }))
        .await
        .unwrap();
    assert_eq!(member.get::<Value>("/me").await.unwrap_err().status(), Some(401));
    assert!(agent.get::<Value>("/me").await.is_ok());
}

/// Every route in the server's routers, as `(METHOD, path)`, read from their source: a new route
/// that changes something can't be left out of the read-only check below.
fn routes() -> BTreeSet<(String, String)> {
    let sources = [include_str!("../src/http/mod.rs"), include_str!("../src/service/mod.rs")];
    let mut found = BTreeSet::new();
    for source in sources {
        for chunk in source.split(".route(").skip(1) {
            let path = chunk.split('"').nth(1).unwrap().to_string();
            // The route's own text: up to the next route.
            let own = chunk.split(".route(").next().unwrap();
            for method in ["get", "post", "put", "patch", "delete"] {
                if own.contains(&format!("{method}(")) && !path.is_empty() {
                    found.insert((method.to_uppercase(), path.clone()));
                }
            }
        }
    }
    found
}

#[tokio::test]
async fn a_read_only_token_changes_nothing_on_any_route_or_over_the_websocket() {
    let w = World::new().await;
    let project = id(&w.project(&w.owner, "Website").await);
    let lane = w.lane(&w.owner, project, "todo").await;
    let task = id(&w.task(&w.owner, lane, project, "One").await);
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let doc: Value =
        w.owner.post(&format!("/workspaces/{}/docs", w.ws), &json!({ "title": "Handbook" })).await.unwrap();
    let doc = id(&doc);
    let (reader, reader_token) = token_client(&w, &w.owner, "Reader", "read").await;

    // Reading works.
    let before: Value = reader.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    assert!(reader.get::<Value>(&format!("/tasks/{task}/history")).await.is_ok());

    // Routes anyone may call without signing in don't take a token; logging out revokes the
    // token itself, which a read-only token may do. `/mcp` isn't under `/api/v1`: its tools call
    // these routes, so the same refusals apply (ob-cli's tests/remote_mcp.rs).
    let open: BTreeSet<&str> = BTreeSet::from([
        "/mcp",
        "/setup",
        "/auth/login",
        "/invites/{token}/accept",
        "/password-resets/{token}",
        "/auth/logout",
    ]);
    let some = Uuid::new_v4().to_string();
    let changes: Vec<(String, String)> =
        routes().into_iter().filter(|(m, p)| m != "GET" && !open.contains(p.as_str())).collect();
    assert!(changes.len() >= 60, "found only {} routes that change something", changes.len());
    for (method, template) in &changes {
        let path = template
            .replace("{ws}", &w.ws.to_string())
            .replace("{user}", &member_id.to_string())
            .replace("{id}", &some)
            .replace("{revision}", "1")
            .replace("{token}", &some);
        let method = Method::from_bytes(method.as_bytes()).unwrap();
        let refused = reader.send_raw(method.clone(), &path, Some(b"{}".to_vec())).await.unwrap_err();
        assert_eq!(
            (refused.status(), refused.to_string().as_str()),
            (Some(403), "This token can only read."),
            "{method} {path}"
        );
    }
    let after: Value = reader.get(&format!("/workspaces/{}/snapshot", w.ws)).await.unwrap();
    assert_eq!(before["head_seq"], after["head_seq"], "nothing changed");

    // Over the WebSocket it can't take a page, send its text, or say it is typing.
    let mut watcher = member.connect(w.ws).await.unwrap();
    let mut conn = reader.connect(w.ws).await.unwrap();
    for c in [&mut watcher, &mut conn] {
        let head = match tokio::time::timeout(Duration::from_secs(10), c.next()).await.unwrap().unwrap() {
            ServerFrame::Hello { head_seq, .. } => head_seq,
            other => panic!("expected hello, got {other:?}"),
        };
        c.resume(head).await.unwrap();
    }
    let general: Value = w
        .owner
        .post(&format!("/workspaces/{}/channels", w.ws), &json!({ "kind": "public", "name": "general" }))
        .await
        .unwrap();
    let general = id(&general);
    conn.send(&Live::DocEdit { doc_id: doc, editing: true }.to_client_frame()).await.unwrap();
    let frame = Live::DocFrame { doc_id: doc, user_id: Uuid::nil(), content: "typed".into(), until: None };
    conn.send(&frame.to_client_frame()).await.unwrap();
    conn.send(&Live::Typing { channel_id: general, user_id: Uuid::nil() }.to_client_frame()).await.unwrap();
    let mut heard = Vec::new();
    while let Ok(Ok(frame)) = tokio::time::timeout(Duration::from_millis(800), watcher.next()).await {
        if let ServerFrame::Live { kind, data } = frame {
            heard.push(Live::parse(&kind, &data));
        }
    }
    assert!(
        heard.iter().all(|l| matches!(l, Live::Online { .. } | Live::Presence { .. })),
        "the watcher heard {heard:?}"
    );
    let holder: Option<Uuid> = sqlx::query_scalar("SELECT editing_user_id FROM doc WHERE id = $1")
        .bind(doc)
        .fetch_one(w.server.pool())
        .await
        .unwrap();
    assert_eq!(holder, None);

    // A read-only token may end itself.
    reader.send_raw(Method::POST, "/auth/logout", None).await.unwrap();
    let revoked: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::query_scalar("SELECT revoked_at FROM auth_token WHERE id = $1")
            .bind(reader_token)
            .fetch_one(w.server.pool())
            .await
            .unwrap();
    assert!(revoked.is_some());
}

#[tokio::test]
async fn no_token_manages_credentials_or_does_what_needs_the_owner_or_an_admin() {
    let w = World::new().await;
    let (_, member_id) = w.join("Mia Member", "member", &[]).await;
    let (agent, _) = token_client(&w, &w.owner, "Owner's agent", "write").await;
    let ws = w.ws;
    let session: Vec<Value> = w.owner.get("/me/sessions").await.unwrap();
    let session = id(&session[0]);
    let invite: Value = w.owner.post(&format!("/workspaces/{ws}/invites"), &json!({ "role": "member" })).await.unwrap();
    let invite = id(&invite);
    let refused: Vec<(Method, String, Value)> = vec![
        (Method::GET, format!("/workspaces/{ws}/invites"), Value::Null),
        (Method::POST, format!("/workspaces/{ws}/invites"), json!({ "role": "member" })),
        (Method::DELETE, format!("/workspaces/{ws}/invites/{invite}"), Value::Null),
        (Method::PATCH, format!("/workspaces/{ws}/members/{member_id}"), json!({ "role": "admin" })),
        (Method::POST, format!("/workspaces/{ws}/members/{member_id}/deactivate"), json!({})),
        (Method::POST, format!("/workspaces/{ws}/members/{member_id}/reactivate"), json!({})),
        (Method::POST, format!("/workspaces/{ws}/members/{member_id}/password-reset"), json!({})),
        (Method::POST, format!("/workspaces/{ws}/transfer-ownership"), json!({ "user_id": member_id })),
        (Method::GET, format!("/workspaces/{ws}/audit"), Value::Null),
        (Method::POST, format!("/workspaces/{ws}/import?mode=merge"), json!({})),
        (Method::PATCH, format!("/workspaces/{ws}"), json!({ "name": "Renamed" })),
        (
            Method::POST,
            "/me/password".into(),
            json!({ "current_password": PASSWORD, "new_password": "a new password" }),
        ),
        (Method::GET, "/me/sessions".into(), Value::Null),
        (Method::DELETE, format!("/me/sessions/{session}"), Value::Null),
        (Method::GET, format!("/workspaces/{ws}/api-tokens"), Value::Null),
    ];
    for (method, path, body) in refused {
        let body = (!body.is_null()).then(|| serde_json::to_vec(&body).unwrap());
        let error = agent.send_raw(method.clone(), &path, body).await.unwrap_err();
        assert_eq!(error.status(), Some(403), "{method} {path}: {error}");
    }
    // Nothing happened: the member is still a member, the owner's session still works, the
    // invite is still open.
    let members: Vec<Value> = w.owner.get(&format!("/workspaces/{ws}/members")).await.unwrap();
    let mia = members.iter().find(|m| id(m) == member_id).unwrap();
    assert_eq!((mia["role"].as_str(), mia["deactivated"].as_bool()), (Some("member"), Some(false)));
    assert!(w.owner.get::<Value>("/me").await.is_ok());
    let invites: Vec<Value> = w.owner.get(&format!("/workspaces/{ws}/invites")).await.unwrap();
    assert!(invites.iter().any(|i| id(i) == invite && i["revoked_at"].is_null()));
    let open = invites.len();
    // The snapshot and the event log leave out the invites for a token.
    let events: Value = agent.get(&format!("/workspaces/{ws}/events?after=0")).await.unwrap();
    let kinds: Vec<&str> = events["events"].as_array().unwrap().iter().filter_map(|e| e["kind"].as_str()).collect();
    assert!(!kinds.is_empty() && kinds.iter().all(|k| !k.starts_with("invite.")), "{kinds:?}");
    let events: Value = w.owner.get(&format!("/workspaces/{ws}/events?after=0")).await.unwrap();
    assert!(events["events"].as_array().unwrap().iter().any(|e| e["kind"] == "invite.created"));
    let snap: Value = agent.get(&format!("/workspaces/{ws}/snapshot")).await.unwrap();
    assert!(snap["invites"].as_object().is_none_or(|i| i.is_empty()));
    let snap: Value = w.owner.get(&format!("/workspaces/{ws}/snapshot")).await.unwrap();
    assert_eq!(snap["invites"].as_object().unwrap().len(), open);
}
