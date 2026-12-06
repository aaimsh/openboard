//! Command lines: `ob edit WEB-12 --title X --add-label Bug` becomes a tool and its arguments.
use serde_json::{Map, Value, json};

use crate::agent::{AgentError, invalid};

/// What a command line asks for.
#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Version,
    Mcp,
    /// `ob login <SERVER>`: ask for a token, check it, keep it.
    Login(String),
    Logout,
    Whoami,
    Tool(&'static str, Value),
    /// Delete needs `--yes`; without it the command explains instead.
    Refused(String),
}

/// Turns the arguments after the program name into a command: the Mac app's command lines, plus
/// `--assignee` and signing in.
pub fn parse_command(args: &[String]) -> Result<Command, AgentError> {
    let Some((command, rest)) = args.split_first() else { return Ok(Command::Help) };
    let mut positional = Vec::new();
    let mut options = Map::new();
    let mut index = 0;
    while index < rest.len() {
        let arg = &rest[index];
        if let Some(name) = arg.strip_prefix("--") {
            let key = name.replace('-', "_");
            match key.as_str() {
                "all" | "top" | "yes" | "archived" => {
                    options.insert(key, json!(true));
                }
                "no_due" => {
                    options.insert("due".into(), json!(""));
                }
                "no_module" => {
                    options.insert("module".into(), json!(""));
                }
                "no_assignee" => {
                    options.insert("assignee".into(), json!(""));
                }
                _ => {
                    let value = rest.get(index + 1).ok_or_else(|| invalid(format!("--{name} needs a value.")))?;
                    index += 1;
                    let key = match key.as_str() {
                        "label" => "labels".to_string(),
                        "add_label" => "add_labels".to_string(),
                        "remove_label" => "remove_labels".to_string(),
                        _ => key,
                    };
                    if key.ends_with("labels") {
                        let list = options.entry(key).or_insert_with(|| json!([]));
                        if let Some(items) = list.as_array_mut() {
                            items.extend(value.split(',').map(|part| json!(part.trim())));
                        }
                    } else if key == "limit" {
                        let limit = value.parse::<u64>().map_err(|_| invalid("--limit takes a number."))?;
                        options.insert(key, json!(limit));
                    } else {
                        options.insert(key, json!(value));
                    }
                }
            }
        } else {
            positional.push(arg.clone());
        }
        index += 1;
    }
    let need = |count: usize, usage: &str| -> Result<(), AgentError> {
        if positional.len() < count { Err(invalid(format!("Usage: ob {usage}"))) } else { Ok(()) }
    };
    let tool = match command.as_str() {
        "help" | "--help" | "-h" => return Ok(Command::Help),
        "version" | "--version" | "-V" => return Ok(Command::Version),
        "mcp" => return Ok(Command::Mcp),
        "login" => {
            need(1, "login <SERVER>")?;
            return Ok(Command::Login(positional[0].clone()));
        }
        "logout" => return Ok(Command::Logout),
        "whoami" => return Ok(Command::Whoami),
        "projects" => "list_projects",
        "tasks" => {
            need(
                1,
                "tasks <PROJECT> [--status S] [--label L] [--module M] [--assignee A | --no-assignee] [--all] [--archived]",
            )?;
            options.insert("project".into(), json!(positional[0]));
            if options.remove("all").is_some() {
                options.insert("include_done".into(), json!(true));
            }
            // Listing, --no-assignee means the work nobody has.
            if options.get("assignee").and_then(Value::as_str) == Some("") {
                options.insert("assignee".into(), json!("none"));
            }
            "list_tasks"
        }
        "show" | "history" => {
            need(1, "show <ID>")?;
            options.insert("id".into(), json!(positional[0]));
            "get_task"
        }
        "search" => {
            need(1, "search <WORDS> [--limit N]")?;
            options.insert("query".into(), json!(positional.join(" ")));
            "search_tasks"
        }
        "add" => {
            need(
                2,
                "add <PROJECT> <TITLE> [--notes …] [--status …] [--priority …] [--type …] [--due …] [--label …] [--module …] [--assignee …] [--top]",
            )?;
            options.insert("project".into(), json!(positional[0]));
            options.insert("title".into(), json!(positional[1..].join(" ")));
            "create_task"
        }
        "edit" => {
            need(
                1,
                "edit <ID> [--title …] [--notes …] [--append-notes …] [--status …] [--priority …] [--label …] [--assignee …] …",
            )?;
            options.insert("id".into(), json!(positional[0]));
            "update_task"
        }
        "move" => {
            need(2, "move <ID> <LANE OR STATUS>")?;
            options.insert("id".into(), json!(positional[0]));
            options.insert("status".into(), json!(positional[1..].join(" ")));
            "update_task"
        }
        "done" => {
            need(1, "done <ID>")?;
            options.insert("id".into(), json!(positional[0]));
            options.insert("status".into(), json!("done"));
            "update_task"
        }
        "archive" | "restore" => {
            need(1, &format!("{command} <ID>"))?;
            options.insert("id".into(), json!(positional[0]));
            if command == "archive" { "archive_task" } else { "restore_task" }
        }
        "delete" => {
            need(1, "delete <ID> --yes")?;
            if options.remove("yes").is_none() {
                return Ok(Command::Refused(format!(
                    "Deleting {} can't be undone. Run `ob delete {} --yes` to confirm.",
                    positional[0], positional[0]
                )));
            }
            options.insert("id".into(), json!(positional[0]));
            "delete_task"
        }
        other => return Err(invalid(format!("Unknown command '{other}'. Run `ob help`."))),
    };
    Ok(Command::Tool(tool, Value::Object(options)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(line: &str) -> Vec<String> {
        line.split('|').map(str::to_string).collect()
    }

    fn parse(line: &str) -> Command {
        parse_command(&argv(line)).unwrap()
    }

    fn refused(line: &str) -> String {
        parse_command(&argv(line)).unwrap_err().to_string()
    }

    /// The Mac app's command lines, with `ob` for `openboard`.
    #[test]
    fn command_lines_become_tool_calls() {
        assert_eq!(parse_command(&[]).unwrap(), Command::Help);
        assert_eq!(
            parse("add|WEB|Fix the header|--label|Bug,Design|--priority|high|--top"),
            Command::Tool(
                "create_task",
                json!({
                    "project": "WEB", "title": "Fix the header", "labels": ["Bug", "Design"], "priority": "high", "top": true
                })
            )
        );
        assert_eq!(
            parse("edit|WEB-1|--add-label|Bug|--add-label|Docs|--no-due|--append-notes|Done."),
            Command::Tool(
                "update_task",
                json!({ "id": "WEB-1", "add_labels": ["Bug", "Docs"], "due": "", "append_notes": "Done." })
            )
        );
        assert_eq!(
            parse("move|WEB-1|In|Progress"),
            Command::Tool("update_task", json!({ "id": "WEB-1", "status": "In Progress" }))
        );
        assert_eq!(parse("done|WEB-1"), Command::Tool("update_task", json!({ "id": "WEB-1", "status": "done" })));
        assert_eq!(
            parse("tasks|WEB|--all"),
            Command::Tool("list_tasks", json!({ "project": "WEB", "include_done": true }))
        );
        assert_eq!(parse("show|WEB-1"), Command::Tool("get_task", json!({ "id": "WEB-1" })));
        assert_eq!(parse("history|WEB-1"), Command::Tool("get_task", json!({ "id": "WEB-1" })));
        assert_eq!(
            parse("search|sticky|header|--limit|5"),
            Command::Tool("search_tasks", json!({ "query": "sticky header", "limit": 5 }))
        );
        assert_eq!(parse("projects"), Command::Tool("list_projects", json!({})));
        assert!(matches!(parse("delete|WEB-1"), Command::Refused(_)));
        assert_eq!(parse("archive|WEB-1"), Command::Tool("archive_task", json!({ "id": "WEB-1" })));
        assert_eq!(parse("restore|WEB-1"), Command::Tool("restore_task", json!({ "id": "WEB-1" })));
        assert_eq!(
            parse("tasks|WEB|--archived"),
            Command::Tool("list_tasks", json!({ "project": "WEB", "archived": true }))
        );
        assert_eq!(parse("delete|WEB-1|--yes"), Command::Tool("delete_task", json!({ "id": "WEB-1" })));
        assert!(parse_command(&argv("add|WEB")).is_err());
        assert!(parse_command(&argv("edit|WEB-1|--title")).is_err());
        assert!(parse_command(&argv("search|x|--limit|many")).is_err());
        assert!(parse_command(&argv("frobnicate")).is_err());
    }

    #[test]
    fn online_adds_assignees_signing_in_and_names_ob_in_its_answers() {
        assert_eq!(
            parse("add|WEB|Fix it|--assignee|me"),
            Command::Tool("create_task", json!({ "project": "WEB", "title": "Fix it", "assignee": "me" }))
        );
        assert_eq!(
            parse("edit|WEB-1|--assignee|lina@example.com"),
            Command::Tool("update_task", json!({ "id": "WEB-1", "assignee": "lina@example.com" }))
        );
        assert_eq!(
            parse("edit|WEB-1|--no-assignee"),
            Command::Tool("update_task", json!({ "id": "WEB-1", "assignee": "" }))
        );
        assert_eq!(
            parse("tasks|WEB|--assignee|Lina Haddad"),
            Command::Tool("list_tasks", json!({ "project": "WEB", "assignee": "Lina Haddad" }))
        );
        // On `tasks`, --no-assignee lists the work nobody has.
        assert_eq!(
            parse("tasks|WEB|--no-assignee"),
            Command::Tool("list_tasks", json!({ "project": "WEB", "assignee": "none" }))
        );

        assert_eq!(parse("login|https://board.example.com"), Command::Login("https://board.example.com".into()));
        assert_eq!(parse("logout"), Command::Logout);
        assert_eq!(parse("whoami"), Command::Whoami);
        assert_eq!(parse("mcp"), Command::Mcp);
        for help in ["help", "--help", "-h"] {
            assert_eq!(parse(help), Command::Help);
        }
        for version in ["version", "--version", "-V"] {
            assert_eq!(parse(version), Command::Version);
        }

        assert_eq!(refused("login"), "Usage: ob login <SERVER>");
        assert!(refused("add|WEB").starts_with("Usage: ob add <PROJECT> <TITLE>"), "{}", refused("add|WEB"));
        assert_eq!(refused("frobnicate"), "Unknown command 'frobnicate'. Run `ob help`.");
        assert_eq!(refused("edit|WEB-1|--title"), "--title needs a value.");
        let Command::Refused(why) = parse("delete|WEB-1") else { panic!() };
        assert_eq!(why, "Deleting WEB-1 can't be undone. Run `ob delete WEB-1 --yes` to confirm.");
    }
}
