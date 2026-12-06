//! The MCP server (`ob mcp`): JSON-RPC 2.0 over stdin and stdout, one message per line, with the
//! agent tools and the built-in guide as its instructions.
use serde_json::{Value, json};

use crate::agent::TOOLS;

const AGENTS_MD: &str = include_str!("../../../AGENTS.md");
/// Where the guide ends in `online/AGENTS.md`; what follows is for changing OpenBoard Online.
const GUIDE_END: &str = "<!-- The built-in guide";
/// Answered when a client names no protocol version. A client's own version is echoed: the tools
/// part of MCP is the same in every version so far.
const PROTOCOL_VERSION: &str = "2025-06-18";

/// The guide for agents, shown by `ob help` and sent to MCP clients when they connect: the first
/// part of `online/AGENTS.md`, up to its marker line.
pub fn guide() -> &'static str {
    AGENTS_MD.split(GUIDE_END).next().unwrap_or(AGENTS_MD).trim_end()
}

/// Answers one MCP message; notifications get no answer. `call` runs a tool, and its errors are
/// answers the agent can read and fix, not protocol errors.
pub async fn handle_mcp(message: &Value, call: &impl AsyncFn(&str, &Value) -> Result<Value, String>) -> Option<Value> {
    let id = message.get("id").cloned();
    let method = message.get("method").and_then(Value::as_str).unwrap_or("");
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": params.get("protocolVersion").and_then(Value::as_str).unwrap_or(PROTOCOL_VERSION),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "openboard-online", "version": env!("CARGO_PKG_VERSION") },
            "instructions": guide(),
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": TOOLS.iter().map(|tool| json!({
                "name": tool.name,
                "description": tool.description,
                "inputSchema": (tool.schema)(),
            })).collect::<Vec<_>>()
        })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let (text, is_error) = if TOOLS.iter().any(|tool| tool.name == name) {
                match call(name, &args).await {
                    Ok(value) => (serde_json::to_string_pretty(&value).unwrap_or_default(), false),
                    Err(error) => (error, true),
                }
            } else {
                (format!("Unknown tool '{name}'."), true)
            };
            Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
        }
        _ if id.is_none() => return None,
        _ => Err(json!({ "code": -32601, "message": format!("Method not found: {method}") })),
    };
    let id = id?;
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    })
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
        assert_eq!((init["id"].as_str(), init["result"]["protocolVersion"].as_str()), (Some("a"), Some("2025-06-18")));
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
                "restore_task"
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
}
