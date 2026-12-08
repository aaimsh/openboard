//! W0: what the server does for browsers.
//!
//! - The web app signs in with a cookie its scripts can't read; its JSON then has no token. Apps
//!   and `ob` get the token as before.
//! - Changes and live connections that come from other sites are refused (the cookie would
//!   otherwise sign them in).
//! - The server sends the web app's files: hashed files are kept by browsers for good, the rest is
//!   checked each time, any page path gets the app, and nothing outside its folder is sent.
mod common;

use std::path::PathBuf;
use std::time::Duration;

use common::{PASSWORD, World, id};
use ob_server::state::Config;
use ob_server::testing::TestServer;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

type Headers = Vec<(&'static str, String)>;

const NINETY_DAYS: i64 = 90 * 24 * 60 * 60;

fn http() -> reqwest::Client {
    reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap()
}

/// `host:port`, as a browser sends it in Host.
fn host(server: &TestServer) -> String {
    server.base.trim_start_matches("http://").to_string()
}

/// What a page of the web app sends with a change.
fn same_origin(server: &TestServer) -> Headers {
    vec![("origin", server.base.clone()), ("sec-fetch-site", "same-origin".into())]
}

fn with(mut headers: Headers, more: &[(&'static str, String)]) -> Headers {
    headers.extend_from_slice(more);
    headers
}

async fn send(
    server: &TestServer,
    method: &str,
    path: &str,
    headers: &[(&str, String)],
    body: Option<Value>,
) -> reqwest::Response {
    let mut request = http().request(method.parse().unwrap(), format!("{}{path}", server.base));
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    if let Some(body) = body {
        request = request.json(&body);
    }
    request.send().await.unwrap()
}

#[derive(Debug)]
struct SetCookie {
    name: String,
    value: String,
    /// Lower-cased attributes, such as `httponly` and `max-age=0`.
    attrs: Vec<String>,
}

impl SetCookie {
    fn has(&self, attr: &str) -> bool {
        self.attrs.iter().any(|a| a == attr)
    }
}

fn set_cookie(response: &reqwest::Response) -> Option<SetCookie> {
    let mut all = response.headers().get_all("set-cookie").iter();
    let raw = all.next()?.to_str().unwrap().to_string();
    assert!(all.next().is_none(), "one cookie");
    let mut parts = raw.split(';').map(str::trim);
    let (name, value) = parts.next()?.split_once('=')?;
    Some(SetCookie {
        name: name.into(),
        value: value.into(),
        attrs: parts.map(|a| a.to_ascii_lowercase().replace(' ', "")).collect(),
    })
}

/// A browser's sign-in answer: the JSON (which must have no token) and the cookie to send back.
async fn browser_signed_in(response: reqwest::Response) -> (Value, String) {
    let cookie = set_cookie(&response).expect("a sign-in cookie");
    let body: Value = response.json().await.unwrap();
    assert!(body.get("token").is_none(), "scripts never see the token: {body}");
    (body, format!("{}={}", cookie.name, cookie.value))
}

async fn browser_login(server: &TestServer, email: &str) -> (Value, String) {
    let response = send(
        server,
        "POST",
        "/api/v1/auth/login",
        &same_origin(server),
        Some(json!({ "email": email, "password": PASSWORD, "device": "Firefox on Linux", "cookie": true })),
    )
    .await;
    assert_eq!(response.status(), 200);
    browser_signed_in(response).await
}

async fn status(response: reqwest::Response) -> (u16, Value) {
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

// --- Signing in ---

#[tokio::test]
async fn a_browser_signs_in_with_a_cookie_its_scripts_cannot_read() {
    let w = World::new().await;
    let s = &w.server;
    let response = send(
        s,
        "POST",
        "/api/v1/auth/login",
        &same_origin(s),
        Some(
            json!({ "email": "owner@example.com", "password": PASSWORD, "device": "Firefox on Linux", "cookie": true }),
        ),
    )
    .await;
    assert_eq!(response.status(), 200);
    let cookie = set_cookie(&response).expect("a sign-in cookie");
    assert_eq!(cookie.name, "ob_session");
    for attr in ["httponly", "samesite=strict", "path=/", &format!("max-age={NINETY_DAYS}")] {
        assert!(cookie.has(attr), "{attr} in {cookie:?}");
    }
    assert!(!cookie.has("secure"), "plain http can't keep a Secure cookie: {cookie:?}");
    assert!(!cookie.attrs.iter().any(|a| a.starts_with("domain")), "this host only: {cookie:?}");
    let body: Value = response.json().await.unwrap();
    assert!(body.get("token").is_none(), "no token for scripts: {body}");
    assert_eq!(body["user"]["email"], "owner@example.com");
    assert_eq!(body["workspaces"][0]["role"], "owner");
    // Only its hash is kept, as for the apps' sessions.
    let kind: String = sqlx::query_scalar("SELECT kind FROM auth_token WHERE token_hash = $1")
        .bind(ob_server::security::token_hash(&cookie.value))
        .fetch_one(s.pool())
        .await
        .unwrap();
    assert_eq!(kind, "session");

    // The cookie signs in what follows, and Sessions lists this browser.
    let jar = vec![("cookie", format!("ob_session={}", cookie.value))];
    let (code, me) = status(send(s, "GET", "/api/v1/me", &jar, None).await).await;
    assert_eq!((code, &me["user"]["email"]), (200, &json!("owner@example.com")));
    let (_, sessions) = status(send(s, "GET", "/api/v1/me/sessions", &jar, None).await).await;
    let current = sessions.as_array().unwrap().iter().find(|x| x["current"] == true).expect("this session");
    assert_eq!(current["label"], "Firefox on Linux");
    // Without it, or with a made-up one, nobody is signed in.
    assert_eq!(send(s, "GET", "/api/v1/me", &[], None).await.status(), 401);
    assert_eq!(send(s, "GET", "/api/v1/me", &[("cookie", "ob_session=made-up".into())], None).await.status(), 401);
    // Other cookies around it don't matter.
    let mixed = format!("theme=dark; ob_session={}; lang=ar", cookie.value);
    assert_eq!(send(s, "GET", "/api/v1/me", &[("cookie", mixed)], None).await.status(), 200);
}

#[tokio::test]
async fn apps_and_ob_still_get_the_token_and_no_cookie() {
    let w = World::new().await;
    let s = &w.server;
    let response =
        send(s, "POST", "/api/v1/auth/login", &[], Some(json!({ "email": "owner@example.com", "password": PASSWORD })))
            .await;
    assert_eq!(response.status(), 200);
    assert!(response.headers().get("set-cookie").is_none());
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["token"].as_str().map(str::len), Some(43));
}

#[tokio::test]
async fn behind_https_the_cookie_is_secure_and_only_that_one_is_read() {
    let w = World::new().await;
    let s = &w.server;
    let https = ("x-forwarded-proto", "https".to_string());
    let headers =
        vec![("origin", format!("https://{}", host(s))), ("sec-fetch-site", "same-origin".into()), https.clone()];
    let response = send(
        s,
        "POST",
        "/api/v1/auth/login",
        &headers,
        Some(json!({ "email": "owner@example.com", "password": PASSWORD, "cookie": true })),
    )
    .await;
    assert_eq!(response.status(), 200);
    let cookie = set_cookie(&response).expect("a sign-in cookie");
    // `__Host-`: the browser keeps it only if it is Secure, for this host alone, on every path.
    assert_eq!(cookie.name, "__Host-ob_session");
    for attr in ["secure", "httponly", "samesite=strict", "path=/"] {
        assert!(cookie.has(attr), "{attr} in {cookie:?}");
    }
    assert!(!cookie.attrs.iter().any(|a| a.starts_with("domain")));
    let secure = format!("__Host-ob_session={}", cookie.value);
    assert_eq!(send(s, "GET", "/api/v1/me", &[https.clone(), ("cookie", secure)], None).await.status(), 200);
    // Over https a cookie without the prefix is not read: another site on the same domain could
    // have set it, to sign this browser in as someone else.
    let plain = format!("ob_session={}", cookie.value);
    assert_eq!(send(s, "GET", "/api/v1/me", &[https.clone(), ("cookie", plain)], None).await.status(), 401);
    // Browsers are told to keep to https here (they ignore this on plain http).
    let meta = send(s, "GET", "/api/v1/meta", &[https], None).await;
    assert_eq!(meta.headers()["strict-transport-security"], "max-age=31536000");
    let meta = send(s, "GET", "/api/v1/meta", &[], None).await;
    assert!(meta.headers().get("strict-transport-security").is_none());
}

#[tokio::test]
async fn setup_invites_and_reset_links_sign_a_browser_in_too() {
    let s = TestServer::start().await;
    let response = send(
        &s,
        "POST",
        "/api/v1/setup",
        &same_origin(&s),
        Some(json!({
            "setup_token": s.setup_token, "workspace_name": "Team", "name": "Olivia Owner",
            "email": "owner@example.com", "password": PASSWORD, "cookie": true,
        })),
    )
    .await;
    assert_eq!(response.status(), 201);
    let (signed, owner) = browser_signed_in(response).await;
    let ws = id(&signed["workspaces"][0]);
    let as_owner = with(same_origin(&s), &[("cookie", owner)]);

    let (code, invite) = status(
        send(
            &s,
            "POST",
            &format!("/api/v1/workspaces/{ws}/invites"),
            &as_owner,
            Some(json!({ "role": "member", "projects": [] })),
        )
        .await,
    )
    .await;
    assert_eq!(code, 201, "{invite}");
    let response = send(
        &s,
        "POST",
        &format!("/api/v1/invites/{}/accept", invite["token"].as_str().unwrap()),
        &same_origin(&s),
        Some(json!({ "name": "Lina Saleh", "email": "lina@example.com", "password": PASSWORD, "cookie": true })),
    )
    .await;
    assert_eq!(response.status(), 201);
    let (joined, lina) = browser_signed_in(response).await;
    assert_eq!(joined["workspaces"][0]["role"], "member");

    let lina_id = id(&joined["user"]);
    let (code, link) = status(
        send(&s, "POST", &format!("/api/v1/workspaces/{ws}/members/{lina_id}/password-reset"), &as_owner, None).await,
    )
    .await;
    assert_eq!(code, 201, "{link}");
    let response = send(
        &s,
        "POST",
        &format!("/api/v1/password-resets/{}", link["token"].as_str().unwrap()),
        &same_origin(&s),
        Some(json!({ "password": "a new password 1", "cookie": true })),
    )
    .await;
    assert_eq!(response.status(), 200);
    let (_, lina_again) = browser_signed_in(response).await;
    // The reset ended Lina's earlier session in this browser; the new cookie works.
    assert_eq!(send(&s, "GET", "/api/v1/me", &[("cookie", lina)], None).await.status(), 401);
    assert_eq!(send(&s, "GET", "/api/v1/me", &[("cookie", lina_again)], None).await.status(), 200);
}

#[tokio::test]
async fn signing_out_ends_the_session_and_clears_the_cookie() {
    let w = World::new().await;
    let s = &w.server;
    let (_, jar) = browser_login(s, "owner@example.com").await;
    let response =
        send(s, "POST", "/api/v1/auth/logout", &with(same_origin(s), &[("cookie", jar.clone())]), None).await;
    assert_eq!(response.status(), 204);
    let cleared = set_cookie(&response).expect("the cookie is cleared");
    assert_eq!((cleared.name.as_str(), cleared.value.as_str()), ("ob_session", ""));
    for attr in ["max-age=0", "httponly", "samesite=strict", "path=/"] {
        assert!(cleared.has(attr), "{attr} in {cleared:?}");
    }
    assert_eq!(send(s, "GET", "/api/v1/me", &[("cookie", jar)], None).await.status(), 401);

    // An app's sign-out has no cookie to clear.
    let (_, signed) = status(
        send(s, "POST", "/api/v1/auth/login", &[], Some(json!({ "email": "owner@example.com", "password": PASSWORD })))
            .await,
    )
    .await;
    let bearer = format!("Bearer {}", signed["token"].as_str().unwrap());
    let response = send(s, "POST", "/api/v1/auth/logout", &[("authorization", bearer)], None).await;
    assert_eq!(response.status(), 204);
    assert!(response.headers().get("set-cookie").is_none());
}

#[tokio::test]
async fn a_cookie_carries_only_a_sign_in_and_a_bearer_token_comes_first() {
    let w = World::new().await;
    let s = &w.server;
    // An API token is for agents: put in a cookie, it signs nobody in.
    let made: Value = w
        .owner
        .post(
            &format!("/workspaces/{}/api-tokens", w.ws),
            &json!({ "name": "agent", "scope": "write", "expires_in_days": 30 }),
        )
        .await
        .unwrap();
    let secret = made["secret"].as_str().unwrap();
    assert_eq!(send(s, "GET", "/api/v1/me", &[("cookie", format!("ob_session={secret}"))], None).await.status(), 401);
    assert_eq!(
        send(s, "GET", "/api/v1/me", &[("authorization", format!("Bearer {secret}"))], None).await.status(),
        200
    );

    // With both, the bearer token decides, and a wrong one is not saved by the cookie.
    w.join("Lina Saleh", "member", &[]).await;
    let (_, signed) = status(
        send(
            s,
            "POST",
            "/api/v1/auth/login",
            &[],
            Some(json!({ "email": "lina.saleh@example.com", "password": PASSWORD })),
        )
        .await,
    )
    .await;
    let lina = format!("Bearer {}", signed["token"].as_str().unwrap());
    let (_, owner) = browser_login(s, "owner@example.com").await;
    let (code, me) =
        status(send(s, "GET", "/api/v1/me", &[("authorization", lina), ("cookie", owner.clone())], None).await).await;
    assert_eq!((code, &me["user"]["name"]), (200, &json!("Lina Saleh")));
    let wrong = ("authorization", "Bearer wrong".to_string());
    assert_eq!(send(s, "GET", "/api/v1/me", &[wrong, ("cookie", owner)], None).await.status(), 401);
}

// --- Other sites ---

#[tokio::test]
async fn changes_from_other_sites_are_refused() {
    let w = World::new().await;
    let s = &w.server;
    let (_, jar) = browser_login(s, "owner@example.com").await;
    let rename = |headers: Headers| {
        let jar = jar.clone();
        async move {
            let headers = with(headers, &[("cookie", jar)]);
            status(send(s, "PATCH", "/api/v1/me", &headers, Some(json!({ "name": "Renamed" }))).await).await
        }
    };
    let refused: [(&str, Headers); 4] = [
        ("another site", vec![("sec-fetch-site", "cross-site".into()), ("origin", "https://evil.example".into())]),
        (
            "another host on the same site",
            vec![("sec-fetch-site", "same-site".into()), ("origin", "http://other.localhost".into())],
        ),
        ("an older browser on another site", vec![("origin", "https://evil.example".into())]),
        ("a sandboxed page", vec![("origin", "null".into())]),
    ];
    for (case, headers) in refused {
        let (code, body) = rename(headers).await;
        assert_eq!((code, &body["error"]["code"]), (403, &json!("cross_site")), "{case}: {body}");
        assert_eq!(body["error"]["message"], "This request came from another site.", "{case}");
    }
    let (_, me) = status(send(s, "GET", "/api/v1/me", &[("cookie", jar.clone())], None).await).await;
    assert_eq!(me["user"]["name"], "Olivia Owner", "nothing changed");

    let allowed: [(&str, Headers); 4] = [
        ("the web app", same_origin(s)),
        ("an older browser on this site", vec![("origin", s.base.clone())]),
        ("the person's own action, such as a bookmark", vec![("sec-fetch-site", "none".into())]),
        ("a program, which sends neither", vec![]),
    ];
    for (case, headers) in allowed {
        let (code, body) = rename(headers).await;
        assert_eq!(code, 200, "{case}: {body}");
    }

    // Signing in from another site is refused too: it would sign this browser in as someone else.
    let response = send(
        s,
        "POST",
        "/api/v1/auth/login",
        &[("sec-fetch-site", "cross-site".into()), ("origin", "https://evil.example".into())],
        Some(json!({ "email": "owner@example.com", "password": PASSWORD, "cookie": true })),
    )
    .await;
    assert_eq!(response.status(), 403);
    assert!(response.headers().get("set-cookie").is_none());
    // Reading is not refused: browsers don't send the cookie to other sites, and other sites
    // can't read the answer.
    let read = with(vec![("sec-fetch-site", "cross-site".into())], &[("cookie", jar)]);
    assert_eq!(send(s, "GET", "/api/v1/me", &read, None).await.status(), 200);
}

/// Sends `head` as it is over a new connection and returns the status and the answer: its
/// headers, and its body as long as Content-Length says (a switch to WebSocket has none).
async fn raw(server: &TestServer, head: &str) -> (u16, String) {
    let mut stream = tokio::net::TcpStream::connect(host(server)).await.unwrap();
    stream.write_all(head.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buf)).await.expect("an answer").unwrap();
        got.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&got);
        if n == 0 {
            break;
        }
        if let Some((headers, body)) = text.split_once("\r\n\r\n") {
            let length = headers
                .lines()
                .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("content-length")))
                .map_or(0, |(_, v)| v.trim().parse::<usize>().unwrap());
            if headers.starts_with("HTTP/1.1 101") || body.len() >= length {
                break;
            }
        }
    }
    let text = String::from_utf8_lossy(&got).to_string();
    let code = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or_else(|| panic!("{text}"));
    (code, text)
}

async fn live(server: &TestServer, ws: uuid::Uuid, headers: &[(&str, String)]) -> u16 {
    let mut head = format!(
        "GET /api/v1/workspaces/{ws}/ws HTTP/1.1\r\nHost: {}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
        host(server)
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    raw(server, &head).await.0
}

#[tokio::test]
async fn live_connections_from_other_sites_are_refused() {
    let w = World::new().await;
    let s = &w.server;
    let (_, jar) = browser_login(s, "owner@example.com").await;
    let cookie = ("cookie", jar);
    assert_eq!(live(s, w.ws, &[cookie.clone(), ("origin", s.base.clone())]).await, 101);
    assert_eq!(live(s, w.ws, &with(same_origin(s), std::slice::from_ref(&cookie))).await, 101);
    assert_eq!(live(s, w.ws, &[cookie.clone(), ("origin", "https://evil.example".into())]).await, 403);
    let cross = [cookie.clone(), ("origin", s.base.clone()), ("sec-fetch-site", "cross-site".into())];
    assert_eq!(live(s, w.ws, &cross).await, 403);
    assert_eq!(live(s, w.ws, &[("origin", s.base.clone())]).await, 401, "no cookie, nobody signed in");
}

// --- The web app's files ---

/// A built web app in a new folder, with secrets beside it and hidden in it that must never be sent.
fn web_app() -> PathBuf {
    let parent = std::env::temp_dir().join(format!("ob-web-{}", uuid::Uuid::new_v4().simple()));
    let web = parent.join("web");
    std::fs::create_dir_all(web.join("assets")).unwrap();
    std::fs::create_dir_all(web.join(".git")).unwrap();
    let files: [(&str, &[u8]); 10] = [
        ("index.html", b"<!doctype html><div id=app></div><script type=module src=/assets/app-3f9a1c.js></script>"),
        ("index.html.gz", b"GZ-INDEX"),
        ("assets/app-3f9a1c.js", b"console.log('plain')"),
        ("assets/app-3f9a1c.js.br", b"BR-JS"),
        ("assets/app-3f9a1c.js.gz", b"GZ-JS"),
        ("assets/app-77aa01.css", b"body{margin:0}"),
        ("favicon.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
        ("../secret.txt", b"TOP SECRET"),
        (".env", b"TOP SECRET"),
        (".git/config", b"TOP SECRET"),
    ];
    for (path, bytes) in files {
        std::fs::write(web.join(path), bytes).unwrap();
    }
    web
}

async fn web_server() -> TestServer {
    TestServer::start_with(Config { web_dir: Some(web_app()), ..Default::default() }).await
}

async fn get(
    server: &TestServer,
    path: &str,
    headers: &[(&str, String)],
) -> (reqwest::StatusCode, reqwest::header::HeaderMap, String) {
    let response = send(server, "GET", path, headers, None).await;
    let (code, headers) = (response.status(), response.headers().clone());
    (code, headers, response.text().await.unwrap())
}

fn header<'a>(headers: &'a reqwest::header::HeaderMap, name: &str) -> &'a str {
    headers.get(name).map(|v| v.to_str().unwrap()).unwrap_or("")
}

#[tokio::test]
async fn pages_get_the_app_which_is_checked_each_time() {
    let s = web_server().await;
    for path in ["/", "/index.html", "/w/team/projects/1f0c", "/invite/some-invite-token", "/reset/a-link"] {
        let (code, headers, body) = get(&s, path, &[]).await;
        assert_eq!(code, 200, "{path}");
        assert!(body.contains("<div id=app>"), "{path}: {body}");
        assert!(header(&headers, "content-type").starts_with("text/html"), "{path}");
        assert_eq!(header(&headers, "cache-control"), "no-cache", "{path}");
        // What keeps the page safe: only its own scripts, never inside another site's frame, and
        // no address (invite links hold a secret) sent on to other sites.
        let csp = header(&headers, "content-security-policy");
        for rule in [
            "default-src 'self'",
            "script-src 'self'",
            "connect-src 'self'",
            "object-src 'none'",
            "base-uri 'none'",
            "frame-ancestors 'none'",
            "form-action 'self'",
        ] {
            assert!(csp.contains(rule), "{path}: {rule} in {csp}");
        }
        assert!(
            !csp.contains("unsafe-eval")
                && !csp.split(';').any(|r| r.contains("script-src") && r.contains("unsafe-inline"))
        );
        assert_eq!(header(&headers, "x-frame-options"), "DENY");
        assert_eq!(header(&headers, "x-content-type-options"), "nosniff");
        assert_eq!(header(&headers, "referrer-policy"), "same-origin");
        assert_eq!(header(&headers, "cross-origin-opener-policy"), "same-origin");
    }
    // The page comes compressed when the browser takes it.
    let (_, headers, body) = get(&s, "/w/team", &[("accept-encoding", "gzip".into())]).await;
    assert_eq!((header(&headers, "content-encoding"), body.as_str()), ("gzip", "GZ-INDEX"));
    // A HEAD has the headers only.
    let head = send(&s, "HEAD", "/w/team", &[], None).await;
    assert_eq!(head.status(), 200);
    assert_eq!(head.text().await.unwrap(), "");
}

#[tokio::test]
async fn hashed_files_are_kept_for_good_and_sent_compressed() {
    let s = web_server().await;
    let js = "/assets/app-3f9a1c.js";
    let (code, headers, body) = get(&s, js, &[("accept-encoding", "br, gzip".into())]).await;
    assert_eq!((code.as_u16(), body.as_str()), (200, "BR-JS"));
    assert_eq!(header(&headers, "content-encoding"), "br");
    assert!(header(&headers, "content-type").contains("javascript"), "{headers:?}");
    assert_eq!(header(&headers, "cache-control"), "public, max-age=31536000, immutable");
    assert_eq!(header(&headers, "vary"), "accept-encoding");
    let (_, headers, body) = get(&s, js, &[("accept-encoding", "gzip".into())]).await;
    assert_eq!((header(&headers, "content-encoding"), body.as_str()), ("gzip", "GZ-JS"));
    let (_, headers, body) = get(&s, js, &[]).await;
    assert_eq!((header(&headers, "content-encoding"), body.as_str()), ("", "console.log('plain')"));
    let (code, headers, _) = get(&s, "/assets/app-77aa01.css", &[]).await;
    assert_eq!(code, 200);
    assert!(header(&headers, "content-type").starts_with("text/css"));

    // A missing file is missing, not the app (a script that is HTML would break the page), and
    // its answer is not kept.
    let (code, headers, body) = get(&s, "/assets/app-000000.js", &[]).await;
    assert_eq!(code, 404);
    assert!(!body.contains("id=app"));
    assert!(!header(&headers, "cache-control").contains("immutable"));

    // Files beside the page, such as its icon, are checked each time.
    let (code, headers, _) = get(&s, "/favicon.svg", &[]).await;
    assert_eq!(code, 200);
    assert!(header(&headers, "content-type").starts_with("image/svg+xml"));
    assert_eq!(header(&headers, "cache-control"), "no-cache");
    // A path that names a file which isn't there is missing too, not the app.
    for path in ["/favicon.ico", "/robots.txt", "/w/team/report.pdf"] {
        let (code, _, body) = get(&s, path, &[]).await;
        assert_eq!(code, 404, "{path}");
        assert!(!body.contains("id=app"), "{path}");
    }
}

#[tokio::test]
async fn nothing_outside_the_web_app_folder_and_no_hidden_file_is_sent() {
    let s = web_server().await;
    for target in [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/..%2fsecret.txt",
        "/..%5csecret.txt",
        "/assets/../../secret.txt",
        "/assets/%2e%2e/%2e%2e/secret.txt",
        "/assets/..%2f..%2fsecret.txt",
        "/.env",
        "/%2eenv",
        "/.git/config",
        "/%2Egit/config",
        "/assets/../.env",
    ] {
        let (_, answer) =
            raw(&s, &format!("GET {target} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", host(&s))).await;
        assert!(!answer.contains("TOP SECRET"), "{target}: {answer}");
    }
    // The same request for a file inside does get it.
    let (code, answer) =
        raw(&s, &format!("GET /favicon.svg HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", host(&s))).await;
    assert_eq!(code, 200);
    assert!(answer.ends_with("<svg xmlns='http://www.w3.org/2000/svg'/>"), "{answer}");
}

#[tokio::test]
async fn the_api_answers_as_before_and_is_never_stored() {
    let s = web_server().await;
    for path in ["/api/v1/nothing-here", "/api/v2/me", "/api", "/api/"] {
        let response = send(&s, "GET", path, &[], None).await;
        assert_eq!(response.status(), 404, "{path}");
        assert!(header(response.headers(), "content-type").starts_with("application/json"), "{path}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"]["code"], "not_found", "{path}");
    }
    let response = send(&s, "GET", "/api/v1/meta", &[], None).await;
    assert_eq!(response.status(), 200);
    assert_eq!(header(response.headers(), "cache-control"), "no-store");
    assert_eq!(header(response.headers(), "x-content-type-options"), "nosniff");
    // Only reading goes to the app's files.
    let (code, body) = status(send(&s, "POST", "/w/team", &[], Some(json!({}))).await).await;
    assert_eq!((code, &body["error"]["code"]), (404, &json!("not_found")));
    assert_eq!(send(&s, "GET", "/healthz", &[], None).await.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn without_the_web_app_the_server_says_so() {
    let s = TestServer::start().await;
    let response = send(&s, "GET", "/", &[], None).await;
    assert_eq!(response.status(), 404);
    assert!(header(response.headers(), "content-type").starts_with("text/plain"));
    let text = response.text().await.unwrap();
    assert!(text.contains("OB_WEB_DIR"), "{text}");
    let response = send(&s, "GET", "/api/v1/nothing-here", &[], None).await;
    assert_eq!(response.status(), 404);
    assert_eq!(response.json::<Value>().await.unwrap()["error"]["code"], "not_found");
}
