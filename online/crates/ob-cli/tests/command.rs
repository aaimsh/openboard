//! The `ob` binary as people and agents use it: signing in, commands and their errors, and MCP
//! over stdin and stdout. Each run gets a folder of its own for `ob.json` (`OB_APP_DIR`).
mod common;

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use common::World;
use serde_json::{Value, json};

struct Ob {
    dir: PathBuf,
}

struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl Ran {
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|e| panic!("{e}: {} / {}", self.out, self.err))
    }
}

impl Ob {
    fn new() -> Self {
        Self { dir: std::env::temp_dir().join(format!("ob-cli-{}", uuid::Uuid::new_v4())) }
    }

    fn file(&self) -> PathBuf {
        self.dir.join("ob.json")
    }

    fn run_with(&self, args: &[&str], stdin: &str, env: &[(&str, &str)]) -> Ran {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ob"));
        command
            .args(args)
            .env("OB_APP_DIR", &self.dir)
            .env_remove("OB_SERVER")
            .env_remove("OB_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in env {
            command.env(key, value);
        }
        let mut child = command.spawn().unwrap();
        child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        Ran {
            code: out.status.code().unwrap_or(-1),
            out: String::from_utf8(out.stdout).unwrap(),
            err: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn run(&self, args: &[&str]) -> Ran {
        self.run_with(args, "", &[])
    }
}

// The server runs on the test's other threads while `ob` runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_person_signs_in_with_a_token_and_ob_keeps_it_for_them_alone() {
    let w = World::new().await;
    let ob = Ob::new();
    let base = w.server.base.as_str();

    // Not signed in yet: it says how.
    let ran = ob.run(&["whoami"]);
    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert!(ran.err.starts_with("ob: Not signed in.") && ran.err.contains("ob login"), "{}", ran.err);

    // Not an API token, or a wrong one: refused, nothing kept.
    let ran = ob.run_with(&["login", base], "hunter2\n", &[]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains("API tokens start with obo_"), "{}", ran.err);
    let ran = ob.run_with(&["login", base], "obo_wrong\n", &[]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains("doesn't work") && ran.err.contains("Account > API Tokens"), "{}", ran.err);
    let ran = ob.run_with(&["login", "http://127.0.0.1:9"], "obo_wrong\n", &[]);
    assert!(ran.err.starts_with("ob: Couldn't reach a server at http://127.0.0.1:9"), "{}", ran.err);
    assert!(!ob.file().exists());

    // The right one, piped in: checked, kept, and who it is printed.
    let (secret, _) = w.token(&w.owner, "write").await;
    let ran = ob.run_with(&["login", &format!("{base}/")], &format!("{secret}\n"), &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let who = ran.json();
    assert_eq!((who["name"].as_str(), who["workspace"].as_str()), (Some("Olivia Owner"), Some("Team")));
    assert_eq!((who["server"].as_str(), who["token"]["access"].as_str()), (Some(base), Some("read and change")));
    assert_eq!(who["from"], json!(ob.file()));
    let saved: Value = serde_json::from_slice(&std::fs::read(ob.file()).unwrap()).unwrap();
    assert_eq!(saved, json!({ "server": base, "token": secret }));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(ob.file()).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert_eq!(ob.run(&["whoami"]).json()["email"], "owner@example.com");

    // Commands use it. Output is JSON on stdout.
    let ran =
        ob.run(&["add", "WEB", "From", "the", "shell", "--label", "Bug", "--assignee", "me", "--due", "2026-12-24"]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let task = ran.json();
    assert_eq!((task["id"].as_str(), task["title"].as_str()), (Some("WEB-1"), Some("From the shell")));
    assert_eq!((task["assignee"].as_str(), task["due"].as_str()), (Some("Olivia Owner"), Some("2026-12-24")));
    assert_eq!(ob.run(&["done", "WEB-1"]).json()["status"], "done");
    assert_eq!(ob.run(&["tasks", "WEB"]).json(), json!([]));
    assert_eq!(ob.run(&["tasks", "WEB", "--all", "--assignee", "me"]).json()[0]["id"], "WEB-1");
    assert_eq!(ob.run(&["projects"]).json()[0]["key"], "WEB");
    assert_eq!(ob.run(&["search", "shell"]).json()[0]["id"], "WEB-1");
    assert_eq!(ob.run(&["show", "WEB-1"]).json()["history"][0]["by"], "Olivia Owner");

    // Errors: in words on stderr, exit 1, nothing on stdout.
    let ran = ob.run(&["edit", "WEB-1", "--priority", "huge"]);
    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert_eq!(ran.err, "ob: Priority 'huge' is not one of none, low, medium, high, urgent.\n");
    let ran = ob.run(&["delete", "WEB-1"]);
    assert_eq!(ran.code, 1);
    assert!(ran.err.contains("ob delete WEB-1 --yes"), "{}", ran.err);
    assert_eq!(ob.run(&["delete", "WEB-1", "--yes"]).json(), json!({ "deleted": "WEB-1" }));

    // Logout forgets it.
    let ran = ob.run(&["logout"]);
    assert_eq!((ran.code, ran.json()), (0, json!({ "logged_out": true })));
    assert!(!ob.file().exists());
    assert!(ob.run(&["projects"]).err.starts_with("ob: Not signed in."));

    // OB_SERVER and OB_TOKEN work without `ob login`.
    let env = [("OB_SERVER", base), ("OB_TOKEN", secret.as_str())];
    assert_eq!(ob.run_with(&["projects"], "", &env).json()[0]["key"], "WEB");
    assert_eq!(ob.run_with(&["whoami"], "", &env).json()["from"], "OB_TOKEN");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_revoked_token_says_to_make_a_new_one() {
    let w = World::new().await;
    let ob = Ob::new();
    let (secret, token) = w.token(&w.owner, "write").await;
    assert_eq!(ob.run_with(&["login", &w.server.base], &secret, &[]).code, 0);
    w.revoke(&w.owner, token).await;
    let ran = ob.run(&["tasks", "WEB"]);
    assert_eq!(ran.code, 1);
    assert!(
        ran.err.contains("revoked or has expired")
            && ran.err.contains("Account > API Tokens")
            && ran.err.contains("ob login"),
        "{}",
        ran.err
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ob_mcp_serves_the_tools_over_stdin_and_stdout() {
    let w = World::new().await;
    let ob = Ob::new();
    let (secret, _) = w.token(&w.owner, "write").await;
    let messages = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "create_task", "arguments": { "project": "WEB", "title": "From MCP" } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "list_tasks", "arguments": { "project": "WEB" } } }),
    ];
    let mut input: String = messages.iter().map(|m| format!("{m}\n")).collect();
    input.push_str("\nnot json\n");
    let ran = ob.run_with(&["mcp"], &input, &[("OB_SERVER", &w.server.base), ("OB_TOKEN", &secret)]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let answers: Vec<Value> = ran.out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(answers.len(), 5, "{}", ran.out);
    assert_eq!(
        answers.iter().map(|a| a["id"].clone()).collect::<Vec<_>>(),
        [json!(1), json!(2), json!(3), json!(4), Value::Null]
    );
    assert!(answers[0]["result"]["instructions"].as_str().unwrap().starts_with("# Working with OpenBoard Online"));
    assert_eq!(answers[1]["result"]["tools"].as_array().unwrap().len(), ob_cli::agent::TOOLS.len());
    assert_eq!(answers[2]["result"]["isError"], false);
    assert!(answers[2]["result"]["content"][0]["text"].as_str().unwrap().contains("\"WEB-1\""));
    assert!(answers[3]["result"]["content"][0]["text"].as_str().unwrap().contains("From MCP"));
    assert_eq!(answers[4]["error"]["code"], -32700);
}

#[test]
fn ob_mcp_without_a_sign_in_starts_and_its_tools_say_how_to_sign_in() {
    let ob = Ob::new();
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "list_projects", "arguments": {} } }),
    ]
    .iter()
    .map(|m| format!("{m}\n"))
    .collect::<String>();
    let ran = ob.run_with(&["mcp"], &input, &[]);
    assert_eq!(ran.code, 0, "{}", ran.err);
    let answers: Vec<Value> = ran.out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "openboard-online");
    assert_eq!(answers[1]["result"]["isError"], true);
    assert!(answers[1]["result"]["content"][0]["text"].as_str().unwrap().starts_with("Not signed in."));
}

#[test]
fn help_version_and_mistakes_need_no_server() {
    let ob = Ob::new();
    let help = ob.run(&["help"]);
    assert_eq!(help.code, 0);
    assert!(help.out.starts_with("# Working with OpenBoard Online work items"));
    assert_eq!(ob.run(&[]).out, help.out);
    let version = ob.run(&["--version"]);
    assert_eq!((version.code, version.out.trim()), (0, format!("ob {}", env!("CARGO_PKG_VERSION")).as_str()));
    let unknown = ob.run(&["frobnicate"]);
    assert_eq!((unknown.code, unknown.err.as_str()), (1, "ob: Unknown command 'frobnicate'. Run `ob help`.\n"));
    let usage = ob.run(&["login"]);
    assert_eq!((usage.code, usage.err.as_str()), (1, "ob: Usage: ob login <SERVER>\n"));
}
