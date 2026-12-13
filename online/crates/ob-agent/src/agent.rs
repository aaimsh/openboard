//! What agents use: the `ob` command, its MCP server (`ob mcp`) and the server's `/mcp` endpoint all
//! call [`Agent::call`] with a tool name and JSON arguments, and get JSON back. Everything goes through the server's API as
//! the person whose API token the agent has, so agents follow the same rules as the app, with that
//! person's access, and every change lands in the work item's history and in everyone's app.
//!
//! Agents name things the way people see them: projects by key (`WEB`), work items by id
//! (`WEB-12`), lanes by name or status ("In Progress", "doing"), labels, modules and people by
//! name. Each call reads the workspace as the person sees it at that moment.
use chrono::{DateTime, NaiveDate, Utc};
use ob_client::query;
use ob_sdk::{Client, SdkError};
use ob_shared::fold::fold;
use ob_shared::model::{Priority, TaskKind, TaskStatus, TokenScope};
use ob_shared::records::{LabelRecord, LaneRecord, ModuleRecord, PersonRecord, ProjectRecord, Snapshot, TaskRecord};
use ob_shared::rules::text::validate_date;
use reqwest::Method;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use tokio::sync::OnceCell;
use uuid::Uuid;

use crate::Api;

/// What a revoked or expired token gets, whatever it asked.
pub const TOKEN_ENDED: &str = "This API token no longer works: it was revoked or has expired. Make a new one in \
     OpenBoard Online (Account > API Tokens) and run `ob login` with it.";

/// Why a tool changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentError {
    /// The server no longer takes the token (it answered 401).
    TokenEnded,
    /// Anything else, in words that say what to fix: the server's own where it refused.
    Refused(String),
}

impl std::fmt::Display for AgentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AgentError::TokenEnded => f.write_str(TOKEN_ENDED),
            AgentError::Refused(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for AgentError {}

pub fn invalid(message: impl Into<String>) -> AgentError {
    AgentError::Refused(message.into())
}

/// One tool: its name, what it does, and its JSON Schema, for `tools/list`.
pub struct Tool {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: fn() -> Value,
    /// Only reads: a read-only token is offered it, and clients may run it without asking.
    pub reads: bool,
}

/// The tools MCP clients see: work items, people, pages and chat. Deleting is left out on purpose:
/// agents archive, which people can undo in the app. The command has `delete` with `--yes`.
pub const TOOLS: &[Tool] = &[
    Tool {
        name: "list_projects",
        description: "List the projects you can see with their keys (WEB in WEB-12), what you may do in each (access: view, edit, or manage), task counts, lanes, labels, modules, and who can be assigned.",
        schema: || json!({ "type": "object", "properties": {} }),
        reads: true,
    },
    Tool {
        name: "list_tasks",
        description: "List a project's work items in board order, optionally only one status or lane, label, module, or assignee. Done items are left out unless include_done is true.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "project": { "type": "string", "description": "Project key, like WEB" },
                    "status": { "type": "string", "description": "Lane name or status: backlog, todo, doing, done" },
                    "label": { "type": "string" },
                    "module": { "type": "string" },
                    "assignee": { "type": "string", "description": "Name, email, me, or none for unassigned work" },
                    "include_done": { "type": "boolean" },
                    "archived": { "type": "boolean", "description": "List the archived work items instead" }
                },
                "required": ["project"]
            })
        },
        reads: true,
    },
    Tool {
        name: "get_task",
        description: "Get one work item by id (WEB-12), with its notes, its comments, and its change history: what changed, when, and by whom.",
        schema: || json!({ "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] }),
        reads: true,
    },
    Tool {
        name: "search_tasks",
        description: "Search work items in every project you can see. Every word must match the title, notes, id, labels, module, or project.",
        schema: || {
            json!({
                "type": "object",
                "properties": { "query": { "type": "string" }, "limit": { "type": "integer" } },
                "required": ["query"]
            })
        },
        reads: true,
    },
    Tool {
        name: "create_task",
        description: "Create a work item. Lands at the bottom of the first To Do lane unless status names another lane; top puts it at the top.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "project": { "type": "string", "description": "Project key, like WEB" },
                    "title": { "type": "string" },
                    "notes": { "type": "string" },
                    "status": { "type": "string", "description": "Lane name or status: backlog, todo, doing, done" },
                    "priority": { "type": "string", "enum": ["none", "low", "medium", "high", "urgent"] },
                    "type": { "type": "string", "enum": ["task", "bug", "feature", "improvement"] },
                    "due": { "type": "string", "description": "YYYY-MM-DD" },
                    "labels": { "type": "array", "items": { "type": "string" } },
                    "module": { "type": "string" },
                    "assignee": { "type": "string", "description": "Name, email, or me" },
                    "top": { "type": "boolean", "description": "Put it at the top of the lane" }
                },
                "required": ["project", "title"]
            })
        },
        reads: false,
    },
    Tool {
        name: "update_task",
        description: "Change a work item. Only the fields given change. due, module, or assignee set to an empty string clears them. labels replaces all labels; add_labels and remove_labels change some. append_notes adds a paragraph to the notes.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Task id, like WEB-12" },
                    "title": { "type": "string" },
                    "notes": { "type": "string" },
                    "append_notes": { "type": "string" },
                    "status": { "type": "string", "description": "Lane name or status: backlog, todo, doing, done" },
                    "priority": { "type": "string", "enum": ["none", "low", "medium", "high", "urgent"] },
                    "type": { "type": "string", "enum": ["task", "bug", "feature", "improvement"] },
                    "due": { "type": "string", "description": "YYYY-MM-DD, or empty to clear" },
                    "labels": { "type": "array", "items": { "type": "string" } },
                    "add_labels": { "type": "array", "items": { "type": "string" } },
                    "remove_labels": { "type": "array", "items": { "type": "string" } },
                    "module": { "type": "string", "description": "Module name, or empty to clear" },
                    "assignee": { "type": "string", "description": "Name, email, or me; empty to unassign" }
                },
                "required": ["id"]
            })
        },
        reads: false,
    },
    Tool {
        name: "archive_task",
        description: "Archive a work item: it leaves the board, lists, and search but is kept, with its history, until restored. Use this instead of deleting duplicates or dropped work.",
        schema: || json!({ "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] }),
        reads: false,
    },
    Tool {
        name: "restore_task",
        description: "Bring an archived work item back to the board, in the lane it left.",
        schema: || json!({ "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] }),
        reads: false,
    },
    Tool {
        name: "add_comment",
        description: "Comment on a work item (Markdown), as people do under its notes. @Full Name mentions someone; @WEB-12 links a work item. Comment only when asked to; anyone who can see the item can comment, unless it or its project is archived.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Work item id like WEB-12" },
                    "text": { "type": "string" }
                },
                "required": ["id", "text"]
            })
        },
        reads: false,
    },
    Tool {
        name: "list_people",
        description: "List the workspace's people you can see: name, email and role. Write @ and a person's full name in a message or page to mention them.",
        schema: || json!({ "type": "object", "properties": {} }),
        reads: true,
    },
    Tool {
        name: "list_pages",
        description: "List the pages (Docs) you can see, in each place's tree order with their depth: the workspace's pages, then each project's. Give project (a key, or workspace) for one place; archived lists the archived pages instead.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "project": { "type": "string", "description": "Project key like WEB, or workspace" },
                    "archived": { "type": "boolean" }
                }
            })
        },
        reads: true,
    },
    Tool {
        name: "get_page",
        description: "Get one page by id (or by its title, when only one page has it): its Markdown content, where it is, its version, whether you can edit it, and who is editing it now.",
        schema: || json!({ "type": "object", "properties": { "id": { "type": "string", "description": "Page id, or its title" } }, "required": ["id"] }),
        reads: true,
    },
    Tool {
        name: "search_pages",
        description: "Search the pages you can see. Every word must match the title or text.",
        schema: || {
            json!({
                "type": "object",
                "properties": { "query": { "type": "string" }, "limit": { "type": "integer" } },
                "required": ["query"]
            })
        },
        reads: true,
    },
    Tool {
        name: "create_page",
        description: "Create a page with a title and Markdown content: in the workspace, in a project (project), or under another page (parent, whose place it takes).",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "content": { "type": "string", "description": "Markdown" },
                    "project": { "type": "string", "description": "Project key like WEB; the workspace when left out" },
                    "parent": { "type": "string", "description": "Page id or title to put it under" }
                },
                "required": ["title"]
            })
        },
        reads: false,
    },
    Tool {
        name: "update_page",
        description: "Change a page: rename it (title), replace its Markdown (content), or add a paragraph at its end (append, preferred). Refused while someone is editing it in the app; try again later.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "Page id, or its title" },
                    "title": { "type": "string" },
                    "content": { "type": "string", "description": "The whole new Markdown" },
                    "append": { "type": "string", "description": "Markdown to add at the end" }
                },
                "required": ["id"]
            })
        },
        reads: false,
    },
    Tool {
        name: "list_channels",
        description: "List the chat channels and direct messages you can see: name, kind (public, private, project, direct), topic, unread count, and whether you can post.",
        schema: || json!({ "type": "object", "properties": {} }),
        reads: true,
    },
    Tool {
        name: "read_messages",
        description: "Read a channel's newest messages, oldest first (default 30, at most 100). channel is a channel's name or id, or a person's name or email for your direct messages with them. Pass before (a seq) for older ones.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "channel": { "type": "string", "description": "Channel name like general, its id, or a person" },
                    "limit": { "type": "integer" },
                    "before": { "type": "integer", "description": "Only messages before this seq" }
                },
                "required": ["channel"]
            })
        },
        reads: true,
    },
    Tool {
        name: "search_messages",
        description: "Search messages in the channels and direct messages you can see, newest first. Every word must match.",
        schema: || {
            json!({
                "type": "object",
                "properties": { "query": { "type": "string" }, "limit": { "type": "integer" } },
                "required": ["query"]
            })
        },
        reads: true,
    },
    Tool {
        name: "post_message",
        description: "Post a message (Markdown) to a channel, or to a person as a direct message. @Full Name mentions someone; @WEB-12 links a work item. Post only when asked to.",
        schema: || {
            json!({
                "type": "object",
                "properties": {
                    "channel": { "type": "string", "description": "Channel name like general, its id, or a person's name or email" },
                    "text": { "type": "string" }
                },
                "required": ["channel", "text"]
            })
        },
        reads: false,
    },
];

/// The tools, as the person whose API token the agent has.
pub struct Agent<A: Api = Client> {
    api: A,
    /// The token's workspace, asked once.
    workspace: OnceCell<Uuid>,
}

impl Agent {
    /// Over the network, to the server at `server`.
    pub fn new(server: &str, token: &str) -> Self {
        Self::with_api(Client::new(server).with_token(token))
    }
}

impl<A: Api> Agent<A> {
    /// Through `api`, which carries the token.
    pub fn with_api(api: A) -> Self {
        Self { api, workspace: OnceCell::new() }
    }

    /// Where the token's workspace is known already (an API token belongs to one), so it isn't
    /// asked.
    pub fn in_workspace(self, workspace: Uuid) -> Self {
        let _ = self.workspace.set(workspace);
        self
    }

    pub fn server(&self) -> &str {
        self.api.base()
    }

    /// A failed request in words: the server's own where it refused.
    fn failed(&self, error: SdkError) -> AgentError {
        let server = self.server();
        match error {
            SdkError::Api(failure) if failure.status == 401 => AgentError::TokenEnded,
            // Something answered without the server's own error body: another server, or a proxy
            // in front of one that isn't running.
            SdkError::Api(failure) if failure.code == "unknown" => invalid(format!(
                "{server} answered {} without saying why. Check the address, and that OpenBoard Online is running there.",
                failure.status
            )),
            SdkError::Api(failure) => invalid(failure.message),
            SdkError::Network(why) => {
                invalid(format!("Couldn't reach a server at {server} ({why}). Check the address and your connection."))
            }
            SdkError::Decode(_) => invalid(format!("{server} doesn't look like an OpenBoard Online server.")),
            tls @ SdkError::Tls(_) => invalid(tls.to_string()),
        }
    }

    pub(crate) async fn send<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T, AgentError> {
        let body = body.map(|b| serde_json::to_vec(b).expect("request bodies serialize"));
        let value = self.api.send(method, path, body).await.map_err(|e| self.failed(e))?;
        serde_json::from_value(value).map_err(|e| self.failed(SdkError::Decode(e.to_string())))
    }

    pub(crate) async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, AgentError> {
        self.send::<(), T>(Method::GET, path, None).await
    }

    pub(crate) async fn post<T: DeserializeOwned>(&self, path: &str, body: &Value) -> Result<T, AgentError> {
        self.send(Method::POST, path, Some(body)).await
    }

    /// Who the token acts as, where, and until when (`ob whoami`, `ob login`).
    pub async fn whoami(&self) -> Result<Value, AgentError> {
        let me = self.me().await?;
        let workspace = &me.workspaces[0];
        let token = me.token.map(|token| {
            let access = TokenScope::parse(&token.scope).map(|scope| scope.display().to_lowercase());
            json!({ "name": token.name, "access": access, "expires_at": token.expires_at })
        });
        Ok(json!({
            "name": me.user.name,
            "email": me.user.email,
            "workspace": workspace.name,
            "role": workspace.role,
            "server": self.server(),
            "token": token,
        }))
    }

    /// The token's person and workspace (an API token belongs to one), which is kept for later
    /// calls.
    async fn me(&self) -> Result<Me, AgentError> {
        let me: Me = self.get("/me").await?;
        let Some(workspace) = me.workspaces.first() else {
            return Err(invalid("This token's person isn't in a workspace any more."));
        };
        let _ = self.workspace.set(workspace.id);
        Ok(me)
    }

    pub(crate) async fn workspace(&self) -> Result<Uuid, AgentError> {
        if let Some(id) = self.workspace.get() {
            return Ok(*id);
        }
        Ok(self.me().await?.workspaces[0].id)
    }

    /// The workspace as the person sees it now.
    pub(crate) async fn snapshot(&self) -> Result<Snapshot, AgentError> {
        let ws = self.workspace().await?;
        self.get(&format!("/workspaces/{ws}/snapshot")).await
    }

    /// Runs one tool. `delete_task` is here too, for the command; MCP clients don't see it.
    pub async fn call(&self, tool: &str, args: &Value) -> Result<Value, AgentError> {
        let args = Args(args.as_object().cloned().unwrap_or_default());
        match tool {
            "list_projects" => self.list_projects().await,
            "list_tasks" => self.list_tasks(&args).await,
            "get_task" => self.get_task(&args).await,
            "search_tasks" => self.search_tasks(&args).await,
            "create_task" => self.create_task(&args).await,
            "update_task" => self.update_task(&args).await,
            "archive_task" => self.set_archived(&args, "archive").await,
            "restore_task" => self.set_archived(&args, "restore").await,
            "delete_task" => self.delete_task(&args).await,
            "add_comment" => self.add_comment(&args).await,
            "list_people" => self.list_people().await,
            "list_pages" => self.list_pages(&args).await,
            "get_page" => self.get_page(&args).await,
            "search_pages" => self.search_pages(&args).await,
            "create_page" => self.create_page(&args).await,
            "update_page" => self.update_page(&args).await,
            "list_channels" => self.list_channels().await,
            "read_messages" => self.read_messages(&args).await,
            "search_messages" => self.search_messages(&args).await,
            "post_message" => self.post_message(&args).await,
            other => Err(invalid(format!("Unknown tool '{other}'."))),
        }
    }

    async fn list_projects(&self) -> Result<Value, AgentError> {
        let snap = self.snapshot().await?;
        let (active, _) = query::projects(&snap);
        let projects: Vec<Value> = active
            .into_iter()
            .map(|project| {
                let ctx = Ctx::new(&snap, project);
                let tasks: Vec<&TaskRecord> =
                    snap.tasks.values().filter(|t| t.project_id == project.id && t.archived_at.is_none()).collect();
                let open = tasks.iter().filter(|t| query::status(&snap, t) != TaskStatus::Done).count();
                json!({
                    "key": project.key,
                    "name": project.name,
                    "access": query::level(&snap, project.id).as_str(),
                    "open_tasks": open,
                    "done_tasks": tasks.len() - open,
                    "lanes": ctx.lanes.iter().map(|l| json!({ "name": l.name, "status": l.status.as_str() })).collect::<Vec<_>>(),
                    "labels": ctx.labels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
                    "modules": ctx.modules.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
                    "assignable": query::assignable(&snap, project.id).iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
                })
            })
            .collect();
        Ok(json!(projects))
    }

    async fn list_tasks(&self, args: &Args) -> Result<Value, AgentError> {
        let key = args.required("project")?;
        let snap = self.snapshot().await?;
        let ctx = Ctx::new(&snap, project_by_key(&snap, &key)?);
        let given = |key: &str| args.text(key).filter(|text| !text.trim().is_empty());
        let lanes = given("status").map(|s| ctx.lanes_matching(&s)).transpose()?;
        // The command sends `labels` (from --label); MCP sends `label`.
        let label_names = given("label").map(|s| vec![s]).or_else(|| args.list("labels"));
        let labels = label_names.filter(|names| !names.is_empty()).map(|names| ctx.label_ids(&names)).transpose()?;
        let module = given("module").map(|s| ctx.module_id(&s)).transpose()?.flatten();
        let assignee = given("assignee").map(|s| ctx.assignee_filter(&s)).transpose()?;
        let include_done = args.flag("include_done")
            || lanes.as_ref().is_some_and(|ids| {
                ctx.lanes.iter().any(|lane| ids.contains(&lane.id) && lane.status == TaskStatus::Done)
            });
        let wanted = |task: &&TaskRecord| {
            lanes.as_ref().is_none_or(|ids| ids.contains(&task.lane_id))
                && labels.as_ref().is_none_or(|ids| ids.iter().all(|id| task.label_ids.contains(id)))
                && module.is_none_or(|id| task.module_id == Some(id))
                && assignee.is_none_or(|who| task.assignee_id == who)
        };
        if args.flag("archived") {
            let archived = query::archived_tasks(&snap, ctx.project.id);
            return Ok(json!(archived.into_iter().filter(wanted).map(|t| ctx.task_json(t, false)).collect::<Vec<_>>()));
        }
        // Board order: lane by lane, then each lane's order.
        let lane_index =
            |task: &TaskRecord| ctx.lanes.iter().position(|lane| lane.id == task.lane_id).unwrap_or(usize::MAX);
        let mut tasks: Vec<&TaskRecord> =
            snap.tasks.values().filter(|t| t.project_id == ctx.project.id && t.archived_at.is_none()).collect();
        tasks.sort_by(|a, b| lane_index(a).cmp(&lane_index(b)).then(a.position.cmp(&b.position)));
        let listed: Vec<Value> = tasks
            .into_iter()
            .filter(|task| include_done || query::status(&snap, task) != TaskStatus::Done)
            .filter(wanted)
            .map(|task| ctx.task_json(task, false))
            .collect();
        Ok(json!(listed))
    }

    async fn get_task(&self, args: &Args) -> Result<Value, AgentError> {
        let id = args.required("id")?;
        let snap = self.snapshot().await?;
        let (ctx, task) = find_task(&snap, &id)?;
        let changes: Vec<Change> = self.get(&format!("/tasks/{}/history", task.id)).await?;
        let mut value = ctx.task_json(task, true);
        value["history"] = json!(
            changes
                .iter()
                .map(|change| json!({
                    "at": change.at,
                    "field": change.field,
                    "from": change.old_value,
                    "to": change.new_value,
                    "by": change.actor_id.and_then(|id| snap.people.get(&id)).map(|p| p.name.as_str()),
                }))
                .collect::<Vec<_>>()
        );
        value["comments"] = self.comments(&snap, task.id).await?;
        Ok(value)
    }

    async fn search_tasks(&self, args: &Args) -> Result<Value, AgentError> {
        let words = args.required("query")?;
        let limit = args.0.get("limit").and_then(Value::as_u64).unwrap_or(20).min(100) as usize;
        let snap = self.snapshot().await?;
        let found = query::search(&snap, &words, limit);
        let results: Vec<Value> = found
            .tasks
            .iter()
            .filter_map(|task| snap.projects.get(&task.project_id).map(|p| Ctx::new(&snap, p).task_json(task, false)))
            .collect();
        Ok(json!(results))
    }

    async fn create_task(&self, args: &Args) -> Result<Value, AgentError> {
        let key = args.required("project")?;
        let title = args.required("title")?;
        let snap = self.snapshot().await?;
        let ctx = Ctx::new(&snap, project_by_key(&snap, &key)?);
        let lane = match args.text("status").filter(|s| !s.trim().is_empty()) {
            Some(status) => ctx.lane(&status)?,
            None => ctx.lane("todo").or_else(|_| ctx.lane("backlog"))?,
        };
        // Check everything before creating, so a bad name leaves nothing half made.
        let labels = args.list("labels").map(|names| ctx.label_ids(&names)).transpose()?.unwrap_or_default();
        let module = args.text("module").map(|name| ctx.module_id(&name)).transpose()?.flatten();
        let priority = args.text("priority").map(|p| parse_priority(&p)).transpose()?.unwrap_or_default();
        let kind = args.text("type").map(|k| parse_kind(&k)).transpose()?.unwrap_or_default();
        let due = args.text("due").map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
        if let Some(due) = &due {
            validate_date(due).map_err(|e| invalid(e.message))?;
        }
        let assignee = args.text("assignee").filter(|a| !a.trim().is_empty()).map(|a| ctx.assignee(&a)).transpose()?;
        let body = json!({
            "lane_id": lane.id,
            "title": title,
            "notes": args.text("notes").unwrap_or_default(),
            "kind": kind,
            "priority": priority,
            "due_date": due,
            "module_id": module,
            "label_ids": labels,
            "assignee_id": assignee,
            "on_top": args.flag("top"),
        });
        let task: TaskRecord = self.post(&format!("/projects/{}/tasks", ctx.project.id), &body).await?;
        Ok(ctx.task_json(&task, true))
    }

    async fn update_task(&self, args: &Args) -> Result<Value, AgentError> {
        let id = args.required("id")?;
        let snap = self.snapshot().await?;
        let (ctx, task) = find_task(&snap, &id)?;
        // Every name is checked before anything is sent, so a bad one changes nothing.
        let mut patch = Map::new();
        if let Some(title) = args.text("title")
            && title != task.title
        {
            patch.insert("title".into(), json!(title));
        }
        let mut notes = task.notes.clone();
        if let Some(text) = args.text("notes") {
            notes = text;
        }
        if let Some(more) = args.text("append_notes").filter(|text| !text.trim().is_empty()) {
            notes = if notes.trim().is_empty() { more } else { format!("{}\n\n{}", notes.trim_end(), more) };
        }
        if notes != task.notes {
            patch.insert("notes".into(), json!(notes));
            patch.insert("notes_version".into(), json!(task.notes_version));
        }
        if let Some(priority) = args.text("priority").map(|p| parse_priority(&p)).transpose()?
            && priority != task.priority
        {
            patch.insert("priority".into(), json!(priority));
        }
        if let Some(kind) = args.text("type").map(|k| parse_kind(&k)).transpose()?
            && kind != task.kind
        {
            patch.insert("kind".into(), json!(kind));
        }
        if let Some(due) = args.text("due") {
            let due = due.trim();
            let date = if due.is_empty() {
                None
            } else {
                validate_date(due).map_err(|e| invalid(e.message))?;
                NaiveDate::parse_from_str(due, "%Y-%m-%d").ok()
            };
            if date != task.due_date {
                patch.insert("due_date".into(), json!(date));
            }
        }
        if let Some(module) = args.text("module").map(|name| ctx.module_id(&name)).transpose()?
            && module != task.module_id
        {
            patch.insert("module_id".into(), json!(module));
        }
        if let Some(wanted) = args.text("assignee") {
            let assignee = if wanted.trim().is_empty() { None } else { Some(ctx.assignee(&wanted)?) };
            if assignee != task.assignee_id {
                patch.insert("assignee_id".into(), json!(assignee));
            }
        }
        let mut labels = task.label_ids.clone();
        if let Some(names) = args.list("labels") {
            labels = ctx.label_ids(&names)?;
        }
        for id in args.list("add_labels").map(|names| ctx.label_ids(&names)).transpose()?.unwrap_or_default() {
            if !labels.contains(&id) {
                labels.push(id);
            }
        }
        let removed = args.list("remove_labels").map(|names| ctx.label_ids(&names)).transpose()?.unwrap_or_default();
        labels.retain(|id| !removed.contains(id));
        let (mut had, mut wanted) = (task.label_ids.clone(), labels.clone());
        had.sort();
        wanted.sort();
        wanted.dedup();
        if had != wanted {
            patch.insert("label_ids".into(), json!(wanted));
        }
        let lane = args.text("status").filter(|s| !s.trim().is_empty()).map(|status| ctx.lane(&status)).transpose()?;

        let mut saved = task.clone();
        if !patch.is_empty() {
            saved = self.send(Method::PATCH, &format!("/tasks/{}", task.id), Some(&Value::Object(patch))).await?;
        }
        // A new lane: the top of it, like a move in the app.
        if let Some(lane) = lane.filter(|lane| lane.id != saved.lane_id) {
            saved = self.post(&format!("/tasks/{}/move", task.id), &json!({ "lane_id": lane.id })).await?;
        }
        Ok(ctx.task_json(&saved, true))
    }

    async fn set_archived(&self, args: &Args, action: &str) -> Result<Value, AgentError> {
        let id = args.required("id")?;
        let snap = self.snapshot().await?;
        let (ctx, task) = find_task(&snap, &id)?;
        let saved: TaskRecord = self.post(&format!("/tasks/{}/{action}", task.id), &json!({})).await?;
        Ok(ctx.task_json(&saved, true))
    }

    async fn delete_task(&self, args: &Args) -> Result<Value, AgentError> {
        let id = args.required("id")?;
        let snap = self.snapshot().await?;
        let (ctx, task) = find_task(&snap, &id)?;
        self.send::<(), Value>(Method::DELETE, &format!("/tasks/{}", task.id), None).await?;
        Ok(json!({ "deleted": ctx.task_id(task) }))
    }
}

/// `GET /me`, for a token.
#[derive(Deserialize)]
struct Me {
    user: MeUser,
    workspaces: Vec<MeWorkspace>,
    #[serde(default)]
    token: Option<MeToken>,
}

#[derive(Deserialize)]
struct MeUser {
    name: String,
    email: String,
}

#[derive(Deserialize)]
struct MeWorkspace {
    id: Uuid,
    name: String,
    role: String,
}

#[derive(Deserialize)]
struct MeToken {
    name: String,
    scope: String,
    expires_at: Option<DateTime<Utc>>,
}

/// One entry of a work item's history, as the server sends it.
#[derive(Deserialize)]
struct Change {
    at: DateTime<Utc>,
    actor_id: Option<Uuid>,
    field: String,
    old_value: String,
    new_value: String,
}

pub(crate) struct Args(pub(crate) Map<String, Value>);

impl Args {
    pub(crate) fn text(&self, key: &str) -> Option<String> {
        match self.0.get(key)? {
            Value::String(text) => Some(text.clone()),
            Value::Null => Some(String::new()),
            other => Some(other.to_string()),
        }
    }

    pub(crate) fn required(&self, key: &str) -> Result<String, AgentError> {
        self.text(key).filter(|text| !text.trim().is_empty()).ok_or_else(|| invalid(format!("'{key}' is required.")))
    }

    pub(crate) fn flag(&self, key: &str) -> bool {
        self.0.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub(crate) fn list(&self, key: &str) -> Option<Vec<String>> {
        match self.0.get(key)? {
            Value::Array(items) => Some(items.iter().filter_map(|item| item.as_str().map(str::to_string)).collect()),
            Value::String(text) => {
                Some(text.split(',').map(|part| part.trim().to_string()).filter(|p| !p.is_empty()).collect())
            }
            _ => None,
        }
    }
}

/// The item named `wanted`: exactly first, then ignoring case, Arabic marks and letter forms (as
/// search does).
pub(crate) fn find_named<'a, T>(items: &[&'a T], wanted: &str, name: impl Fn(&T) -> &str) -> Option<&'a T> {
    let wanted = wanted.trim();
    items.iter().copied().find(|item| name(item).trim() == wanted).or_else(|| {
        let folded = fold(wanted);
        items.iter().copied().find(|item| fold(name(item).trim()) == folded)
    })
}

fn same_name(a: &str, b: &str) -> bool {
    a.trim() == b.trim() || fold(a.trim()) == fold(b.trim())
}

/// Names for a "these exist" list.
pub(crate) fn known<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
    let names: Vec<&str> = names.into_iter().collect();
    if names.is_empty() { "none yet".to_string() } else { names.join(", ") }
}

/// A project with what's needed to read and name its work items.
pub(crate) struct Ctx<'a> {
    snap: &'a Snapshot,
    project: &'a ProjectRecord,
    lanes: Vec<&'a LaneRecord>,
    labels: Vec<&'a LabelRecord>,
    modules: Vec<&'a ModuleRecord>,
}

impl<'a> Ctx<'a> {
    fn new(snap: &'a Snapshot, project: &'a ProjectRecord) -> Self {
        Ctx {
            lanes: query::lanes(snap, project.id),
            labels: query::labels(snap, project.id),
            modules: query::modules(snap, project.id),
            snap,
            project,
        }
    }

    pub(crate) fn task_id(&self, task: &TaskRecord) -> String {
        format!("{}-{}", self.project.key, task.number)
    }

    fn task_json(&self, task: &TaskRecord, full: bool) -> Value {
        let lane = self.snap.lanes.get(&task.lane_id);
        let mut value = json!({
            "id": self.task_id(task),
            "title": task.title,
            "status": lane.map_or(TaskStatus::Todo.as_str(), |lane| lane.status.as_str()),
            "lane": lane.map_or("", |lane| lane.name.as_str()),
            "type": task.kind.as_str(),
            "priority": task.priority.as_str(),
            "due": task.due_date,
            "labels": self.labels.iter().filter(|l| task.label_ids.contains(&l.id)).map(|l| l.name.as_str()).collect::<Vec<_>>(),
            "module": task.module_id.and_then(|id| self.snap.modules.get(&id)).map(|m| m.name.as_str()),
            "assignee": task.assignee_id.and_then(|id| self.snap.people.get(&id)).map(|p| p.name.as_str()),
        });
        if task.archived_at.is_some() {
            value["archived"] = json!(true);
        }
        if full {
            value["project"] = json!(self.project.name);
            value["notes"] = json!(task.notes);
            value["created_at"] = json!(task.created_at);
            value["completed_at"] = json!(task.completed_at);
        } else if !task.notes.is_empty() {
            value["has_notes"] = json!(true);
        }
        value
    }

    /// A lane by name ("In Progress") or status word ("doing", "to do", "done").
    fn lane(&self, wanted: &str) -> Result<&'a LaneRecord, AgentError> {
        if let Some(lane) = find_named(&self.lanes, wanted, |lane| &lane.name) {
            return Ok(lane);
        }
        let status = match wanted.trim().to_lowercase().replace(['-', '_'], " ").as_str() {
            "backlog" => Some(TaskStatus::Backlog),
            "todo" | "to do" => Some(TaskStatus::Todo),
            "doing" | "in progress" | "started" => Some(TaskStatus::Doing),
            "done" | "complete" | "completed" | "closed" => Some(TaskStatus::Done),
            _ => None,
        };
        status.and_then(|status| self.lanes.iter().copied().find(|lane| lane.status == status)).ok_or_else(|| {
            invalid(format!(
                "No lane '{}' in {}. Lanes: {}.",
                wanted.trim(),
                self.project.key,
                known(self.lanes.iter().map(|lane| lane.name.as_str()))
            ))
        })
    }

    /// For filtering: the lane with this name, or every lane with this status ("doing" is In
    /// Progress and Review).
    fn lanes_matching(&self, wanted: &str) -> Result<Vec<Uuid>, AgentError> {
        let lane = self.lane(wanted)?;
        if same_name(&lane.name, wanted) {
            return Ok(vec![lane.id]);
        }
        Ok(self.lanes.iter().filter(|other| other.status == lane.status).map(|other| other.id).collect())
    }

    fn label_ids(&self, names: &[String]) -> Result<Vec<Uuid>, AgentError> {
        names
            .iter()
            .map(|name| {
                find_named(&self.labels, name, |label| &label.name).map(|label| label.id).ok_or_else(|| {
                    invalid(format!(
                        "No label '{}' in {}. Labels: {}.",
                        name.trim(),
                        self.project.key,
                        known(self.labels.iter().map(|label| label.name.as_str()))
                    ))
                })
            })
            .collect()
    }

    fn module_id(&self, name: &str) -> Result<Option<Uuid>, AgentError> {
        if name.trim().is_empty() {
            return Ok(None);
        }
        find_named(&self.modules, name, |module| &module.name).map(|module| Some(module.id)).ok_or_else(|| {
            invalid(format!(
                "No module '{}' in {}. Modules: {}.",
                name.trim(),
                self.project.key,
                known(self.modules.iter().map(|module| module.name.as_str()))
            ))
        })
    }

    fn assignable(&self) -> String {
        known(query::assignable(self.snap, self.project.id).into_iter().map(|p| p.name.as_str()))
    }

    /// Someone the person can see: `me`, an email, or a name.
    fn person(&self, wanted: &str) -> Result<&'a PersonRecord, AgentError> {
        let wanted = wanted.trim();
        let people: Vec<&'a PersonRecord> = self.snap.people.values().collect();
        if wanted.eq_ignore_ascii_case("me") {
            return query::me(self.snap).ok_or_else(|| invalid("This token's person can't be found."));
        }
        if let Some(person) = people.iter().copied().find(|p| p.email.trim().eq_ignore_ascii_case(wanted)) {
            return Ok(person);
        }
        let exact: Vec<&'a PersonRecord> = people.iter().copied().filter(|p| p.name.trim() == wanted).collect();
        let named = if exact.is_empty() {
            people.iter().copied().filter(|p| fold(p.name.trim()) == fold(wanted)).collect()
        } else {
            exact
        };
        match named[..] {
            [person] => Ok(person),
            [] => Err(invalid(format!(
                "No one called '{wanted}' in {}. People who can be assigned in {}: {}.",
                self.snap.workspace.name,
                self.project.key,
                self.assignable()
            ))),
            _ => Err(invalid(format!(
                "More than one person is called '{wanted}': use an email ({}).",
                named.iter().map(|p| p.email.as_str()).collect::<Vec<_>>().join(", ")
            ))),
        }
    }

    /// Someone to assign: only people who can change the project can be.
    fn assignee(&self, wanted: &str) -> Result<Uuid, AgentError> {
        let person = self.person(wanted)?;
        if query::assignable(self.snap, self.project.id).iter().any(|p| p.id == person.id) {
            return Ok(person.id);
        }
        Err(invalid(format!(
            "{} can't be assigned in {}: only people who can change it can. People who can be assigned: {}.",
            person.name,
            self.project.key,
            self.assignable()
        )))
    }

    /// For filtering: someone's work, or (`none`) the work nobody has.
    fn assignee_filter(&self, wanted: &str) -> Result<Option<Uuid>, AgentError> {
        match wanted.trim().to_lowercase().as_str() {
            "none" | "nobody" | "unassigned" => Ok(None),
            _ => self.person(wanted).map(|person| Some(person.id)),
        }
    }
}

/// A project by key (`WEB`) or name, among those the person can see.
pub(crate) fn project_by_key<'a>(snap: &'a Snapshot, key: &str) -> Result<&'a ProjectRecord, AgentError> {
    let (active, archived) = query::projects(snap);
    let all: Vec<&ProjectRecord> = active.iter().chain(archived.iter()).copied().collect();
    find_named(&all, key, |project| &project.key).or_else(|| find_named(&all, key, |project| &project.name)).ok_or_else(
        || {
            let keys: Vec<String> = active.iter().map(|p| format!("{} ({})", p.key, p.name)).collect();
            let known = if keys.is_empty() { "none you can see yet".to_string() } else { keys.join(", ") };
            invalid(format!("No project '{}'. Projects: {known}.", key.trim()))
        },
    )
}

/// `WEB-12` → the project's context and the work item.
pub(crate) fn find_task<'a>(snap: &'a Snapshot, id: &str) -> Result<(Ctx<'a>, &'a TaskRecord), AgentError> {
    let id = id.trim();
    let (key, number) = id
        .rsplit_once('-')
        .and_then(|(key, number)| number.parse::<i64>().ok().map(|number| (key, number)))
        .ok_or_else(|| invalid(format!("'{id}' is not a task id. Ids look like WEB-12.")))?;
    let ctx = Ctx::new(snap, project_by_key(snap, key)?);
    let task = snap
        .tasks
        .values()
        .find(|task| task.project_id == ctx.project.id && task.number == number)
        .ok_or_else(|| invalid(format!("No task {}-{number}.", ctx.project.key)))?;
    Ok((ctx, task))
}

fn parse_priority(text: &str) -> Result<Priority, AgentError> {
    let text = text.trim().to_lowercase();
    let text = if text == "no priority" || text.is_empty() { "none".to_string() } else { text };
    Priority::parse(&text)
        .ok_or_else(|| invalid(format!("Priority '{text}' is not one of none, low, medium, high, urgent.")))
}

fn parse_kind(text: &str) -> Result<TaskKind, AgentError> {
    let text = text.trim().to_lowercase();
    TaskKind::parse(&text)
        .ok_or_else(|| invalid(format!("Type '{text}' is not one of task, bug, feature, improvement.")))
}
