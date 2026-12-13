//! MCP: JSON-RPC 2.0 messages answered with the agent tools, and the built-in guide as the
//! server's instructions. `ob mcp` reads them one per line on stdin; the server's `/mcp` endpoint
//! takes one per HTTP POST. Neither keeps a session: every message stands alone.
use serde_json::{Value, json};

use crate::agent::TOOLS;

const AGENTS_MD: &str = include_str!("../../../AGENTS.md");
/// Where the guide ends in `online/AGENTS.md`; what follows is for changing OpenBoard Online.
const GUIDE_END: &str = "<!-- The built-in guide";

/// The protocol versions answered, newest first. The tools part of MCP is the same in all of
/// them; a client asking for another gets the newest (`initialize`), or, over HTTP, a refusal
/// that lists these.
pub const PROTOCOL_VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The guide for agents, shown by `ob help` and sent to MCP clients when they connect: the first
/// part of `online/AGENTS.md`, up to its marker line.
pub fn guide() -> &'static str {
    AGENTS_MD.split(GUIDE_END).next().unwrap_or(AGENTS_MD).trim_end()
}

/// What a message asks for.
#[derive(Debug, PartialEq)]
pub enum Step {
    /// The answer, or none for a notification.
    Answer(Option<Value>),
    /// Run this tool, then answer with [`tool_answer`].
    Call { id: Value, name: String, args: Value },
}

/// The tools offered: all of them, or only those that read for a token that can only read.
pub fn tools_list(can_write: bool) -> Value {
    json!({
        "tools": TOOLS.iter().filter(|tool| can_write || tool.reads).map(|tool| json!({
            "name": tool.name,
            "description": tool.description,
            "inputSchema": (tool.schema)(),
            "annotations": { "readOnlyHint": tool.reads, "destructiveHint": false, "openWorldHint": false },
        })).collect::<Vec<_>>()
    })
}

/// Answers one message, or says which tool to run. `can_write` is false for a read-only token,
/// when that is known; the server refuses its changes in any case.
pub fn step(message: &Value, can_write: bool) -> Step {
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = asked.filter(|v| PROTOCOL_VERSIONS.contains(v)).unwrap_or(PROTOCOL_VERSIONS[0]);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "openboard-online", "title": "OpenBoard Online", "version": env!("CARGO_PKG_VERSION") },
                "instructions": guide(),
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tools_list(can_write)),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let known = TOOLS.iter().find(|tool| tool.name == name);
            match (known, id) {
                (Some(tool), Some(id)) if can_write || tool.reads => return Step::Call { id, name, args },
                (Some(_), Some(id)) => {
                    return Step::Answer(Some(tool_answer(id, Err("This token can only read.".to_string()))));
                }
                (None, Some(id)) => return Step::Answer(Some(tool_answer(id, Err(format!("Unknown tool '{name}'."))))),
                (_, None) => return Step::Answer(None),
            }
        }
        _ if id.is_none() => return Step::Answer(None),
        _ => Err(json!({ "code": -32601, "message": format!("Method not found: {method}") })),
    };
    let Some(id) = id else { return Step::Answer(None) };
    Step::Answer(Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    }))
}

/// A tool's answer: its JSON as text, or its error as text the agent can read and fix (a tool's
/// error is not a protocol error).
pub fn tool_answer(id: Value, outcome: Result<Value, String>) -> Value {
    let (text, is_error) = match outcome {
        Ok(value) => (serde_json::to_string_pretty(&value).unwrap_or_default(), false),
        Err(error) => (error, true),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": { "content": [{ "type": "text", "text": text }], "isError": is_error } })
}

/// Answers one MCP message, running the tool it asks for with `call`; notifications get no
/// answer.
pub async fn handle_mcp(message: &Value, call: &impl AsyncFn(&str, &Value) -> Result<Value, String>) -> Option<Value> {
    match step(message, true) {
        Step::Answer(answer) => answer,
        Step::Call { id, name, args } => Some(tool_answer(id, call(&name, &args).await)),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    #[test]
    fn the_built_in_guide_stops_before_the_notes_for_code_changes() {
        let guide = guide();
        assert!(guide.starts_with("# Working with OpenBoard Online work items"));
        assert!(guide.contains("## Signing in"));
        assert!(guide.contains("ob login"));
        assert!(!guide.contains("Working on OpenBoard Online"));
        assert!(!guide.contains("<!--"));
        // Every tool and every command is in it.
        for tool in TOOLS {
            assert!(guide.contains(&format!("`{}`", tool.name)), "{}", tool.name);
        }
        for command in [
            "projects", "tasks", "show", "search", "add", "edit", "move", "done", "archive", "restore", "delete",
            "mcp", "whoami", "logout",
        ] {
            assert!(guide.contains(&format!("ob {command}")), "{command}");
        }
    }

    #[tokio::test]
    async fn mcp_lists_tools_and_answers_calls() {
        let calls = Mutex::new(Vec::new());
        let call = async |tool: &str, args: &Value| -> Result<Value, String> {
            calls.lock().unwrap().push(tool.to_string());
            match tool {
                "create_task" => Ok(json!({ "id": "WEB-1", "title": args["title"] })),
                _ => Err("Priority 'huge' is not one of none, low, medium, high, urgent.".to_string()),
            }
        };
        let ask = async |message: Value| handle_mcp(&message, &call).await;

        let init = ask(
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
        )
        .await
        .unwrap();
        assert_eq!(init["id"], 1);
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(init["result"]["serverInfo"]["name"], "openboard-online");
        assert!(init["result"]["capabilities"]["tools"].is_object());
        assert!(init["result"]["instructions"].as_str().unwrap().contains("WEB-12"));
        let init = ask(json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize", "params": {} })).await.unwrap();
        assert_eq!((init["id"].as_str(), init["result"]["protocolVersion"].as_str()), (Some("a"), Some("2025-11-25")));
        let init = ask(
            json!({ "jsonrpc": "2.0", "id": 9, "method": "initialize", "params": { "protocolVersion": "1900-01-01" } }),
        )
        .await
        .unwrap();
        assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
        assert!(ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await.is_none());
        assert_eq!(ask(json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" })).await.unwrap()["result"], json!({}));

        let list = ask(json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" })).await.unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(
            names,
            [
                "list_projects",
                "list_tasks",
                "get_task",
                "search_tasks",
                "create_task",
                "update_task",
                "archive_task",
                "restore_task",
                "add_comment",
                "list_people",
                "list_pages",
                "get_page",
                "search_pages",
                "create_page",
                "update_page",
                "list_channels",
                "read_messages",
                "search_messages",
                "post_message"
            ]
        );
        for tool in tools {
            assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
            assert!(!tool["description"].as_str().unwrap().is_empty());
        }
        for (name, has_assignee) in
            [("list_tasks", true), ("create_task", true), ("update_task", true), ("get_task", false)]
        {
            let tool = tools.iter().find(|t| t["name"] == name).unwrap();
            assert_eq!(tool["inputSchema"]["properties"].get("assignee").is_some(), has_assignee, "{name}");
        }

        let created = ask(json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": { "name": "create_task", "arguments": { "project": "WEB", "title": "From MCP" } } }))
        .await
        .unwrap();
        assert_eq!(created["result"]["isError"], false);
        let text = created["result"]["content"][0]["text"].as_str().unwrap();
        assert_eq!(created["result"]["content"][0]["type"], "text");
        assert_eq!(serde_json::from_str::<Value>(text).unwrap(), json!({ "id": "WEB-1", "title": "From MCP" }));

        // No delete for agents: refused before anything runs.
        let refused = ask(json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call",
            "params": { "name": "delete_task", "arguments": { "id": "WEB-1" } } }))
        .await
        .unwrap();
        assert_eq!(refused["result"]["isError"], true);
        assert_eq!(refused["result"]["content"][0]["text"], "Unknown tool 'delete_task'.");
        let bad = ask(json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": { "name": "update_task", "arguments": { "id": "WEB-1", "priority": "huge" } } }))
        .await
        .unwrap();
        assert_eq!(bad["result"]["isError"], true);
        assert_eq!(
            bad["result"]["content"][0]["text"],
            "Priority 'huge' is not one of none, low, medium, high, urgent."
        );
        assert_eq!(*calls.lock().unwrap(), ["create_task", "update_task"]);

        let unknown = ask(json!({ "jsonrpc": "2.0", "id": 7, "method": "resources/list" })).await.unwrap();
        assert_eq!(unknown["error"]["code"], -32601);
        assert!(ask(json!({ "jsonrpc": "2.0", "method": "notifications/cancelled" })).await.is_none());
    }

    #[test]
    fn a_read_only_token_is_offered_only_the_tools_that_read() {
        let names = |list: Value| -> Vec<String> {
            list["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect()
        };
        let all = names(tools_list(true));
        let reading = names(tools_list(false));
        assert_eq!(all.len(), TOOLS.len());
        assert_eq!(
            reading,
            [
                "list_projects",
                "list_tasks",
                "get_task",
                "search_tasks",
                "list_people",
                "list_pages",
                "get_page",
                "search_pages",
                "list_channels",
                "read_messages",
                "search_messages"
            ]
        );
        for tool in tools_list(true)["tools"].as_array().unwrap() {
            let reads = reading.iter().any(|name| tool["name"] == name.as_str());
            assert_eq!(tool["annotations"]["readOnlyHint"], reads, "{tool}");
        }
        // A change asked of a read-only token is refused before anything runs.
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "post_message", "arguments": { "channel": "general", "text": "hi" } } });
        let Step::Answer(Some(answer)) = step(&call, false) else { panic!("refused at once") };
        assert_eq!(answer["result"]["isError"], true);
        assert_eq!(answer["result"]["content"][0]["text"], "This token can only read.");
        assert!(matches!(step(&call, true), Step::Call { ref name, .. } if name == "post_message"));
        let read = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "list_channels", "arguments": {} } });
        assert!(matches!(step(&read, false), Step::Call { .. }));
    }
}
