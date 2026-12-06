//! The `ob` command: read and change OpenBoard Online work items from a shell or an agent, as the
//! person whose API token it uses. Output is JSON on stdout; errors go to stderr with status 1.
use std::io::{BufRead, Read, Write};

use ob_client::place::normalized_server;
use ob_shared::rules::tokens::TOKEN_PREFIX;
use serde_json::{Value, json};

use crate::agent::{Agent, AgentError};
use crate::command::{Command, parse_command};
use crate::config::{self, Saved, Source};
use crate::mcp::{guide, handle_mcp};

/// Runs one command line (the arguments after the program name) and returns its exit status.
pub fn run(args: Vec<String>) -> i32 {
    let command = match parse_command(&args) {
        Ok(command) => command,
        Err(error) => return fail(&error.to_string()),
    };
    match command {
        Command::Help => {
            println!("{}", guide());
            0
        }
        Command::Version => {
            println!("ob {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Command::Refused(message) => fail(&message),
        Command::Login(server) => login(&server),
        Command::Logout => logout(),
        Command::Whoami => whoami(),
        Command::Mcp => serve_mcp(),
        Command::Tool(tool, arguments) => {
            let sign_in = match config::sign_in() {
                Ok(sign_in) => sign_in,
                Err(message) => return fail(&message),
            };
            let agent = Agent::new(&sign_in.server, &sign_in.token);
            match runtime().block_on(agent.call(tool, &arguments)) {
                Ok(value) => print(&value),
                Err(error) => fail(&error.to_string()),
            }
        }
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().expect("the async runtime starts")
}

/// `ob login <SERVER>`: asks for a token (typed without showing it, or piped in), checks it with
/// the server, and keeps both for this person.
fn login(typed: &str) -> i32 {
    let server = normalized_server(typed);
    let Some(path) = config::file() else {
        return fail("There is no folder to keep the sign-in in: HOME (APPDATA on Windows) isn't set.");
    };
    let token = match read_token() {
        Ok(token) => token,
        Err(message) => return fail(&message),
    };
    if token.is_empty() {
        return fail("No token given. Make one in OpenBoard Online (Account > API Tokens) and paste it.");
    }
    if !token.starts_with(TOKEN_PREFIX) {
        return fail(&format!(
            "That isn't an API token: API tokens start with {TOKEN_PREFIX}. Make one in OpenBoard Online (Account > API Tokens)."
        ));
    }
    let agent = Agent::new(&server, &token);
    let mut who = match runtime().block_on(agent.whoami()) {
        Ok(who) => who,
        Err(AgentError::TokenEnded) => {
            return fail(&format!(
                "That token doesn't work on {server}: it was mistyped, revoked, or has expired. Make a new one in OpenBoard Online (Account > API Tokens)."
            ));
        }
        Err(error) => return fail(&error.to_string()),
    };
    if let Err(error) = config::save(&path, &Saved { server, token }) {
        return fail(&format!("Couldn't keep the sign-in in {}: {error}", path.display()));
    }
    who["from"] = json!(path);
    print(&who)
}

/// The token from the terminal without showing it, or the first line piped in.
fn read_token() -> Result<String, String> {
    use std::io::IsTerminal;
    if std::io::stdin().is_terminal() {
        return rpassword::prompt_password("API token (from OpenBoard Online, Account > API Tokens): ")
            .map(|token| token.trim().to_string())
            .map_err(|error| format!("Couldn't read the token: {error}"));
    }
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).map_err(|error| format!("Couldn't read the token: {error}"))?;
    Ok(text.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_string())
}

fn logout() -> i32 {
    let Some(path) = config::file() else { return print(&json!({ "logged_out": true })) };
    match config::forget(&path) {
        Ok(_) => print(&json!({ "logged_out": true })),
        Err(error) => fail(&format!("Couldn't forget the sign-in in {}: {error}", path.display())),
    }
}

fn whoami() -> i32 {
    let sign_in = match config::sign_in() {
        Ok(sign_in) => sign_in,
        Err(message) => return fail(&message),
    };
    let agent = Agent::new(&sign_in.server, &sign_in.token);
    match runtime().block_on(agent.whoami()) {
        Ok(mut who) => {
            who["from"] = match sign_in.from {
                Source::Env => json!("OB_TOKEN"),
                Source::File(path) => json!(path),
            };
            print(&who)
        }
        Err(error) => fail(&error.to_string()),
    }
}

/// MCP over stdio: one JSON-RPC message per line in, one per line out. Without a sign-in it still
/// starts, and every tool answers how to sign in, so the agent can tell its person.
fn serve_mcp() -> i32 {
    let agent = config::sign_in().map(|sign_in| Agent::new(&sign_in.server, &sign_in.token));
    let call = async |tool: &str, args: &Value| -> Result<Value, String> {
        match &agent {
            Ok(agent) => agent.call(tool, args).await.map_err(|error| error.to_string()),
            Err(message) => Err(message.clone()),
        }
    };
    let runtime = runtime();
    let mut stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(message) => runtime.block_on(handle_mcp(&message, &call)),
            Err(error) => Some(json!({
                "jsonrpc": "2.0", "id": null,
                "error": { "code": -32700, "message": format!("Parse error: {error}") }
            })),
        };
        if let Some(answer) = answer
            && writeln!(stdout, "{answer}").and_then(|()| stdout.flush()).is_err()
        {
            break;
        }
    }
    0
}

fn print(value: &Value) -> i32 {
    println!("{}", serde_json::to_string_pretty(value).unwrap_or_default());
    0
}

fn fail(message: &str) -> i32 {
    eprintln!("ob: {message}");
    1
}
