//! M7: the `ob-server` program as Docker runs it. Not set up and given no `OB_SETUP_TOKEN`, it
//! makes a setup token and prints it in its log; `ob-server check` says whether it is ready; it
//! stops cleanly on SIGTERM. Its log has no color codes when it goes to a file or a pipe, as under
//! Docker.
#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ob_sdk::Client;
use serde_json::{Value, json};

const BIN: &str = env!("CARGO_BIN_EXE_ob-server");

struct Server {
    child: Child,
    log: Arc<Mutex<Vec<String>>>,
    bind: String,
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn start(url: &str, bind: &str, setup_token: Option<&str>) -> Server {
    start_with(url, bind, setup_token, None)
}

fn start_with(url: &str, bind: &str, setup_token: Option<&str>, web_dir: Option<&Path>) -> Server {
    let mut command = Command::new(BIN);
    command
        .env("DATABASE_URL", url)
        .env("OB_BIND", bind)
        .env("RUST_LOG", "info")
        .env_remove("OB_SETUP_TOKEN")
        .env_remove("OB_WEB_DIR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(token) = setup_token {
        command.env("OB_SETUP_TOKEN", token);
    }
    if let Some(dir) = web_dir {
        command.env("OB_WEB_DIR", dir);
    }
    let mut child = command.spawn().expect("ob-server starts");
    let log = Arc::new(Mutex::new(Vec::new()));
    for stream in [
        Box::new(child.stdout.take().unwrap()) as Box<dyn std::io::Read + Send>,
        Box::new(child.stderr.take().unwrap()),
    ] {
        let log = log.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                log.lock().unwrap().push(line);
            }
        });
    }
    Server { child, log, bind: bind.to_string() }
}

fn check(bind: &str) -> bool {
    Command::new(BIN).arg("check").env("OB_BIND", bind).status().expect("ob-server check runs").success()
}

fn wait_ready(server: &Server) {
    let start = Instant::now();
    while !check(&server.bind) {
        assert!(start.elapsed() < Duration::from_secs(30), "not ready in time: {:?}", server.log.lock().unwrap());
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Sends SIGTERM and waits for a clean exit.
fn stop(mut server: Server) -> Vec<String> {
    let pid = server.child.id().to_string();
    assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
    let start = Instant::now();
    let status = loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            break status;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "still running 10 s after SIGTERM");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "{status:?}");
    std::thread::sleep(Duration::from_millis(100));
    server.log.lock().unwrap().clone()
}

fn setup_token_in(log: &[String]) -> Option<String> {
    log.iter()
        .find_map(|line| line.split("setup token: ").nth(1))
        .map(|rest| rest.split_whitespace().next().unwrap().to_string())
}

#[tokio::test]
async fn a_new_server_prints_a_setup_token_says_when_it_is_ready_and_stops_on_sigterm() {
    let (_pool, name) = ob_server::testing::empty_database().await;
    let url = ob_server::testing::url_for(&name);
    let bind = format!("127.0.0.1:{}", free_port());
    assert!(!check(&bind), "nothing is listening yet");

    // Not set up, no token given: it makes one and prints it.
    let server = start(&url, &bind, None);
    wait_ready(&server);
    let log = server.log.lock().unwrap().clone();
    let token = setup_token_in(&log).unwrap_or_else(|| panic!("no setup token in {log:?}"));
    assert_eq!(token.len(), 43, "{token}");
    let base = format!("http://{bind}");
    let wrong = Client::new(&base)
        .post::<_, Value>(
            "/setup",
            &json!({ "setup_token": "wrong", "workspace_name": "Team", "name": "Olivia", "email": "o@example.com", "password": "correct horse battery" }),
        )
        .await
        .unwrap_err();
    assert_eq!(wrong.status(), Some(403));
    let signed: Value = Client::new(&base)
        .post(
            "/setup",
            &json!({ "setup_token": token, "workspace_name": "Team", "name": "Olivia", "email": "o@example.com", "password": "correct horse battery" }),
        )
        .await
        .unwrap();
    assert!(signed["token"].is_string());
    stop(server);
    assert!(!check(&bind), "stopped");

    // Set up: no token is printed.
    let server = start(&url, &bind, None);
    wait_ready(&server);
    let log = stop(server);
    assert_eq!(setup_token_in(&log), None, "{log:?}");
}

#[tokio::test]
async fn a_server_given_a_setup_token_says_where_it_is_and_never_prints_it() {
    let (_pool, name) = ob_server::testing::empty_database().await;
    let url = ob_server::testing::url_for(&name);
    let bind = format!("127.0.0.1:{}", free_port());
    let server = start(&url, &bind, Some("chosen-by-me-0123456789"));
    wait_ready(&server);
    let log = stop(server);
    assert!(log.iter().all(|l| !l.contains("chosen-by-me-0123456789")), "{log:?}");
    assert!(log.iter().any(|l| l.contains("OB_SETUP_TOKEN")), "{log:?}");
    assert!(log.iter().all(|l| !l.contains('\u{1b}')), "color codes in a log that is not a terminal: {log:?}");
}

#[tokio::test]
async fn the_server_sends_the_web_app_from_ob_web_dir_and_stops_when_the_folder_lacks_it() {
    // A folder without the app is a mistake worth stopping for, before anything else.
    let dir = std::env::temp_dir().join(format!("ob-web-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = Command::new(BIN)
        .env("DATABASE_URL", "postgres://nobody@127.0.0.1:1/nothing")
        .env("OB_WEB_DIR", &dir)
        .output()
        .expect("ob-server runs");
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(&format!("OB_WEB_DIR has no index.html: {}", dir.display())), "{err}");

    std::fs::write(dir.join("index.html"), "<!doctype html><div id=app></div>").unwrap();
    let (_pool, name) = ob_server::testing::empty_database().await;
    let url = ob_server::testing::url_for(&name);
    let bind = format!("127.0.0.1:{}", free_port());
    let server = start_with(&url, &bind, None, Some(&dir));
    wait_ready(&server);
    let page = reqwest::get(format!("http://{bind}/w/team")).await.unwrap();
    assert_eq!(page.status(), 200);
    assert!(page.text().await.unwrap().contains("id=app"));
    let log = stop(server);
    assert!(log.iter().any(|l| l.contains("serving the web app")), "{log:?}");
}
