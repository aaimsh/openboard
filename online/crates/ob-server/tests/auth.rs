//! M1.3: setup, sign-in, sessions, password change and reset links.
mod common;

use common::{PASSWORD, World, id};
use ob_sdk::Client;
use ob_server::testing::TestServer;
use serde_json::{Value, json};

#[tokio::test]
async fn setup_requires_the_setup_token_and_runs_once() {
    let server = TestServer::start().await;
    let anon = Client::new(&server.base);
    let meta: Value = anon.get("/meta").await.unwrap();
    assert_eq!(meta["set_up"], false);
    let body = |token: &str| json!({ "setup_token": token, "workspace_name": "Team", "name": "O", "email": "o@example.com", "password": PASSWORD });
    let wrong = anon.post::<_, Value>("/setup", &body("guess")).await.unwrap_err();
    assert_eq!(wrong.status(), Some(403));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM app_user").fetch_one(server.pool()).await.unwrap();
    assert_eq!(n, 0, "a wrong token creates nothing");

    let signed: Value = anon.post("/setup", &body(&server.setup_token.clone())).await.unwrap();
    assert_eq!(signed["workspaces"][0]["role"], "owner");
    let again = anon.post::<_, Value>("/setup", &body(&server.setup_token.clone())).await.unwrap_err();
    assert_eq!((again.status(), again.code()), (Some(409), Some("already_set_up")));
    let meta: Value = anon.get("/meta").await.unwrap();
    assert_eq!(meta["set_up"], true);
    // The session works.
    let me: Value = anon.with_token(signed["token"].as_str().unwrap()).get("/me").await.unwrap();
    assert_eq!(me["user"]["email"], "o@example.com");
}

#[tokio::test]
async fn setup_is_refused_when_the_server_has_no_setup_token() {
    let config = ob_server::state::Config { setup_token: Some(String::new()), ..Default::default() };
    let server = TestServer::start_with(config).await;
    let err = Client::new(&server.base)
        .post::<_, Value>(
            "/setup",
            &json!({ "setup_token": "", "workspace_name": "T", "name": "O", "email": "o@example.com", "password": PASSWORD }),
        )
        .await
        .unwrap_err();
    assert_eq!(err.status(), Some(403));
}

#[tokio::test]
async fn login_only_stores_a_token_hash() {
    let w = World::new().await;
    let signed: Value =
        w.anon().post("/auth/login", &json!({ "email": " OWNER@example.com ", "password": PASSWORD })).await.unwrap();
    let token = signed["token"].as_str().unwrap().to_string();
    let stored: Vec<Vec<u8>> =
        sqlx::query_scalar("SELECT token_hash FROM auth_token").fetch_all(w.server.pool()).await.unwrap();
    assert!(stored.iter().all(|h| h.len() == 32));
    assert!(stored.contains(&ob_server::security::token_hash(&token)));
    // No column anywhere holds the token itself.
    let dump: String = sqlx::query_scalar("SELECT string_agg(t::text, '|') FROM auth_token t")
        .fetch_one(w.server.pool())
        .await
        .unwrap();
    assert!(!dump.contains(&token));
    let hash: String =
        sqlx::query_scalar("SELECT password_hash FROM app_user").fetch_one(w.server.pool()).await.unwrap();
    assert!(hash.starts_with("$argon2id$") && !hash.contains(PASSWORD));
    // Logout ends that session.
    let me = w.anon().with_token(&token);
    me.post::<_, Value>("/auth/logout", &json!({})).await.ok();
    assert_eq!(me.get::<Value>("/me").await.unwrap_err().status(), Some(401));
}

#[tokio::test]
async fn wrong_password_is_rate_limited() {
    let w = World::new().await;
    let anon = w.anon();
    let login = |password: &'static str| {
        let anon = anon.clone();
        async move {
            anon.post::<_, Value>("/auth/login", &json!({ "email": "owner@example.com", "password": password })).await
        }
    };
    for _ in 0..5 {
        assert_eq!(login("wrong").await.unwrap_err().code(), Some("wrong_password"));
    }
    // The sixth try is refused even with the right password.
    assert_eq!(login(PASSWORD).await.unwrap_err().status(), Some(429));
    // Unknown emails get the same answer as wrong passwords.
    let unknown =
        anon.post::<_, Value>("/auth/login", &json!({ "email": "nobody@example.com", "password": "x" })).await;
    assert_eq!(unknown.unwrap_err().code(), Some("wrong_password"));
    // After the window, sign-in works again.
    sqlx::query("UPDATE login_failure SET at = at - interval '16 minutes'").execute(w.server.pool()).await.unwrap();
    assert!(login(PASSWORD).await.is_ok());
}

#[tokio::test]
async fn password_change_revokes_other_sessions() {
    let w = World::new().await;
    let second: Value =
        w.anon().post("/auth/login", &json!({ "email": "owner@example.com", "password": PASSWORD })).await.unwrap();
    let other = w.anon().with_token(second["token"].as_str().unwrap());
    let sessions: Vec<Value> = w.owner.get("/me/sessions").await.unwrap();
    assert_eq!(sessions.len(), 2);

    let wrong = w
        .owner
        .post::<_, Value>("/me/password", &json!({ "current_password": "nope", "new_password": "a new password" }))
        .await
        .unwrap_err();
    assert_eq!(wrong.status(), Some(422));
    // At least 10 characters, as the app says.
    let short = w
        .owner
        .post::<_, Value>("/me/password", &json!({ "current_password": PASSWORD, "new_password": "nine char" }))
        .await
        .unwrap_err();
    assert_eq!(short.status(), Some(422));
    assert_eq!(short.to_string(), "A password has at least 10 characters.");
    w.owner
        .send_raw(
            reqwest::Method::POST,
            "/me/password",
            Some(
                serde_json::to_vec(&json!({ "current_password": PASSWORD, "new_password": "a new password" })).unwrap(),
            ),
        )
        .await
        .unwrap();
    assert!(w.owner.get::<Value>("/me").await.is_ok(), "this session stays");
    assert_eq!(other.get::<Value>("/me").await.unwrap_err().status(), Some(401), "the other one ends");
    let old =
        w.anon().post::<_, Value>("/auth/login", &json!({ "email": "owner@example.com", "password": PASSWORD })).await;
    assert!(old.is_err());
    let new = w
        .anon()
        .post::<_, Value>("/auth/login", &json!({ "email": "owner@example.com", "password": "a new password" }))
        .await;
    assert!(new.is_ok());
}

#[tokio::test]
async fn admin_reset_link_works_once() {
    let w = World::new().await;
    let (member, member_id) = w.join("Mia Member", "member", &[]).await;
    let link: Value =
        w.owner.post(&format!("/workspaces/{}/members/{member_id}/password-reset", w.ws), &json!({})).await.unwrap();
    let token = link["token"].as_str().unwrap();
    // A member can't make reset links.
    let refused = member
        .post::<_, Value>(&format!("/workspaces/{}/members/{}/password-reset", w.ws, w.owner_id), &json!({}))
        .await
        .unwrap_err();
    assert_eq!(refused.status(), Some(403));

    let signed: Value =
        w.anon().post(&format!("/password-resets/{token}"), &json!({ "password": "brand new pass" })).await.unwrap();
    assert_eq!(id(&signed["user"]), member_id);
    assert_eq!(member.get::<Value>("/me").await.unwrap_err().status(), Some(401), "old sessions end");
    let again =
        w.anon().post::<_, Value>(&format!("/password-resets/{token}"), &json!({ "password": "another pass" })).await;
    assert_eq!(again.unwrap_err().status(), Some(410));
    let login = w
        .anon()
        .post::<_, Value>("/auth/login", &json!({ "email": "mia.member@example.com", "password": "brand new pass" }))
        .await;
    assert!(login.is_ok());
    // Expired links don't work either.
    let link: Value =
        w.owner.post(&format!("/workspaces/{}/members/{member_id}/password-reset", w.ws), &json!({})).await.unwrap();
    sqlx::query("UPDATE password_reset SET expires_at = now() - interval '1 second' WHERE used_at IS NULL")
        .execute(w.server.pool())
        .await
        .unwrap();
    let expired = w
        .anon()
        .post::<_, Value>(
            &format!("/password-resets/{}", link["token"].as_str().unwrap()),
            &json!({ "password": "another pass" }),
        )
        .await;
    assert_eq!(expired.unwrap_err().status(), Some(410));
}

/// The reset screen says whose password the link sets, before it is used; a used or expired link
/// says it no longer works, as using it would.
#[tokio::test]
async fn a_reset_link_names_whose_password_it_sets() {
    let w = World::new().await;
    let (_, member_id) = w.join("Mia Member", "member", &[]).await;
    let link: Value =
        w.owner.post(&format!("/workspaces/{}/members/{member_id}/password-reset", w.ws), &json!({})).await.unwrap();
    let token = link["token"].as_str().unwrap();
    let shown: Value = w.anon().get(&format!("/password-resets/{token}")).await.unwrap();
    assert_eq!(shown, json!({ "name": "Mia Member" }));
    let wrong = w.anon().get::<Value>("/password-resets/not-a-real-token").await.unwrap_err();
    assert_eq!(wrong.status(), Some(410));

    w.anon()
        .post::<_, Value>(&format!("/password-resets/{token}"), &json!({ "password": "brand new pass" }))
        .await
        .unwrap();
    let used = w.anon().get::<Value>(&format!("/password-resets/{token}")).await.unwrap_err();
    assert_eq!(used.status(), Some(410));
    assert_eq!(used.code(), Some("link_used"));
}

/// The Account screen lists sessions by the device they were made on, however they were made:
/// setup, sign-in, an invite or a reset link.
#[tokio::test]
async fn sessions_are_named_by_their_device() {
    let server = TestServer::start().await;
    let mac = Client::new(&server.base).with_device("Mac · OpenBoard Online 0.1.0");
    let signed = mac.setup(&server.setup_token, "Team", "Olivia Owner", "owner@example.com", PASSWORD).await.unwrap();
    let owner = mac.with_token(&signed.token);
    let ws = signed.workspaces[0].id;
    let pc = Client::new(&server.base).with_device("Windows PC · OpenBoard Online 0.1.0");
    pc.login("owner@example.com", PASSWORD, "").await.unwrap();
    let invite: Value = owner.post(&format!("/workspaces/{ws}/invites"), &json!({ "role": "member" })).await.unwrap();
    let joined =
        pc.accept_invite(invite["token"].as_str().unwrap(), "Mia Member", "mia@example.com", PASSWORD).await.unwrap();
    let reset: Value =
        owner.post(&format!("/workspaces/{ws}/members/{}/password-reset", joined.user.id), &json!({})).await.unwrap();
    let mia = mac.use_reset(reset["token"].as_str().unwrap(), "a new password 1").await.unwrap();

    let labels = |sessions: Vec<Value>| -> Vec<(String, bool)> {
        sessions.iter().map(|s| (s["label"].as_str().unwrap().to_string(), s["current"] == true)).collect()
    };
    let mine: Vec<Value> = owner.get("/me/sessions").await.unwrap();
    assert_eq!(
        labels(mine),
        [
            ("Windows PC · OpenBoard Online 0.1.0".to_string(), false),
            ("Mac · OpenBoard Online 0.1.0".to_string(), true)
        ]
    );
    let theirs: Vec<Value> = mac.with_token(&mia.token).get("/me/sessions").await.unwrap();
    assert_eq!(labels(theirs), [("Mac · OpenBoard Online 0.1.0".to_string(), true)], "the reset ended the join's");
}
