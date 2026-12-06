//! Requests whose answer the window needs, not only "accepted": a new invite link, reset link or
//! API token (shown once: the server keeps only its hash), the audit log, the person's sessions
//! and tokens, a password change, an import. Nothing is shown before the answer, so they don't go through the store's optimistic
//! changes; the live session sends them in the same queue as the changes, so an invite naming a
//! project made a moment ago arrives after that project.
use chrono::{DateTime, Utc};
use ob_shared::model::{TokenScope, Visibility, WorkspaceRole};
use ob_shared::records::{InviteProjectRecord, Snapshot};
use ob_shared::wire::ImportSummary;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::ops::Request;

pub type CallId = u64;

/// How many audit rows one request reads.
pub const AUDIT_PAGE: i64 = 100;

#[derive(Clone, PartialEq)]
pub enum Call {
    CreateInvite {
        role: WorkspaceRole,
        projects: Vec<InviteProjectRecord>,
        max_uses: i32,
    },
    /// A one-time password reset link for someone (the owner and admins).
    ResetLink {
        user: Uuid,
    },
    /// Audit rows older than `before`, newest first; the newest without it.
    Audit {
        before: Option<i64>,
    },
    /// The signed-in person's sessions.
    Sessions,
    EndSession {
        id: Uuid,
    },
    ChangePassword {
        current: String,
        new: String,
    },
    /// The command bar's search on the server, for the messages in it (the window has the rest).
    Search {
        q: String,
    },
    /// The messages that mention a work item, in channels the reader can see (its sheet's
    /// "Mentioned in"; the window only has the messages of channels it opened).
    TaskMentions {
        task: Uuid,
    },
    /// A page's revisions, newest first (its History).
    DocRevisions {
        doc: Uuid,
    },
    /// The messages that mention a page, in channels the reader can see (its "Mentioned in").
    DocMentions {
        doc: Uuid,
    },
    /// An OpenBoard export file into the workspace (the owner and admins). New projects get
    /// `visibility`. The answer is an `ImportSummary`; everyone's window reloads.
    Import {
        mode: ImportMode,
        visibility: Visibility,
        file: Value,
    },
    /// The person's API tokens in the workspace that aren't revoked, newest first (Account).
    ApiTokens,
    /// A new API token for the person, in the workspace. The answer, a `MadeApiToken`, carries
    /// its secret this once.
    MakeApiToken {
        name: String,
        scope: TokenScope,
        /// Days until it expires; `None` never expires.
        expires_in_days: Option<i64>,
    },
    /// Ends one of the person's API tokens at once.
    RevokeApiToken {
        id: Uuid,
    },
}

/// What an import does with the workspace's projects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportMode {
    /// Adds the file's items and updates the ones it brought before; everything else stays.
    Merge,
    /// Deletes every project in the workspace first.
    Replace,
}

impl ImportMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ImportMode::Merge => "merge",
            ImportMode::Replace => "replace",
        }
    }
}

/// How many results of each kind the command bar asks the server for.
pub const SEARCH_LIMIT: u32 = 8;

/// Passwords and import files stay out of logs.
impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Call::CreateInvite { role, projects, max_uses } => f
                .debug_struct("CreateInvite")
                .field("role", role)
                .field("projects", projects)
                .field("max_uses", max_uses)
                .finish(),
            Call::ResetLink { user } => f.debug_struct("ResetLink").field("user", user).finish(),
            Call::Audit { before } => f.debug_struct("Audit").field("before", before).finish(),
            Call::Sessions => f.write_str("Sessions"),
            Call::EndSession { id } => f.debug_struct("EndSession").field("id", id).finish(),
            Call::ChangePassword { .. } => f.write_str("ChangePassword { .. }"),
            Call::Search { q } => f.debug_struct("Search").field("q", q).finish(),
            Call::TaskMentions { task } => f.debug_struct("TaskMentions").field("task", task).finish(),
            Call::DocRevisions { doc } => f.debug_struct("DocRevisions").field("doc", doc).finish(),
            Call::DocMentions { doc } => f.debug_struct("DocMentions").field("doc", doc).finish(),
            Call::Import { mode, visibility, .. } => {
                f.debug_struct("Import").field("mode", mode).field("visibility", visibility).finish_non_exhaustive()
            }
            Call::ApiTokens => f.write_str("ApiTokens"),
            Call::MakeApiToken { name, scope, expires_in_days } => f
                .debug_struct("MakeApiToken")
                .field("name", name)
                .field("scope", scope)
                .field("expires_in_days", expires_in_days)
                .finish(),
            Call::RevokeApiToken { id } => f.debug_struct("RevokeApiToken").field("id", id).finish(),
        }
    }
}

impl Call {
    pub fn request_in(&self, ws: Uuid) -> Request {
        use reqwest::Method as M;
        let (method, path, body) = match self {
            Call::CreateInvite { role, projects, max_uses } => (
                M::POST,
                format!("/workspaces/{ws}/invites"),
                Some(json!({ "role": role, "projects": projects, "max_uses": max_uses })),
            ),
            Call::ResetLink { user } => (M::POST, format!("/workspaces/{ws}/members/{user}/password-reset"), None),
            Call::Audit { before } => {
                let mut path = format!("/workspaces/{ws}/audit?limit={AUDIT_PAGE}");
                if let Some(b) = before {
                    path.push_str(&format!("&before={b}"));
                }
                (M::GET, path, None)
            }
            Call::Sessions => (M::GET, "/me/sessions".into(), None),
            Call::EndSession { id } => (M::DELETE, format!("/me/sessions/{id}"), None),
            Call::ChangePassword { current, new } => {
                (M::POST, "/me/password".into(), Some(json!({ "current_password": current, "new_password": new })))
            }
            Call::Search { q } => {
                (M::GET, format!("/workspaces/{ws}/search?q={}&limit={SEARCH_LIMIT}", query_value(q)), None)
            }
            Call::TaskMentions { task } => (M::GET, format!("/tasks/{task}/mentions"), None),
            Call::DocRevisions { doc } => (M::GET, format!("/docs/{doc}/revisions"), None),
            Call::DocMentions { doc } => (M::GET, format!("/docs/{doc}/mentions"), None),
            Call::Import { mode, visibility, file } => (
                M::POST,
                format!("/workspaces/{ws}/import?mode={}&visibility={}", mode.as_str(), visibility.as_str()),
                Some(file.clone()),
            ),
            Call::ApiTokens => (M::GET, format!("/workspaces/{ws}/api-tokens"), None),
            // `null` is "never"; a missing one would be the server's default.
            Call::MakeApiToken { name, scope, expires_in_days } => (
                M::POST,
                format!("/workspaces/{ws}/api-tokens"),
                Some(json!({ "name": name, "scope": scope.as_str(), "expires_in_days": expires_in_days })),
            ),
            Call::RevokeApiToken { id } => (M::DELETE, format!("/workspaces/{ws}/api-tokens/{id}"), None),
        };
        Request { method, path, body }
    }
}

/// A query string value: everything but letters, digits and `-._~` percent-encoded as UTF-8.
pub fn query_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The answer to [`Call::CreateInvite`] or [`Call::ResetLink`]: the token, shown once.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MadeLink {
    pub token: String,
    pub expires_at: DateTime<Utc>,
}

/// One row of the audit log.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AuditRow {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub actor_id: Option<Uuid>,
    pub action: String,
    pub target: String,
    pub data: Value,
}

impl AuditRow {
    /// The row in words, with names as they are now (a deleted project by its name then).
    pub fn text(&self, snap: &Snapshot) -> String {
        let d = &self.data;
        let s = |key: &str| d[key].as_str().unwrap_or_default().to_string();
        let person = |id: Option<&str>| {
            id.and_then(|id| id.parse::<Uuid>().ok())
                .and_then(|id| snap.people.get(&id))
                .map_or_else(|| "someone".to_string(), |p| p.name.clone())
        };
        let target = person(Some(&self.target));
        let user = person(d["user_id"].as_str());
        let project = || {
            self.target
                .parse::<Uuid>()
                .ok()
                .and_then(|id| snap.projects.get(&id))
                .map(|p| p.name.clone())
                .or_else(|| d["name"].as_str().map(str::to_string))
                .unwrap_or_else(|| "a deleted project".into())
        };
        let n = |key: &str| d[key].as_u64().unwrap_or_default();
        match self.action.as_str() {
            "workspace.setup" => "Set up the workspace".into(),
            "workspace.renamed" => format!("Renamed the workspace to {}", s("name")),
            "workspace.ownership" => format!("Made {target} the owner"),
            "workspace.import" => format!(
                "Imported {} and {} ({})",
                plural(n("projects"), "project", "projects"),
                plural(n("tasks"), "work item", "work items"),
                self.target
            ),
            "member.role" => format!("Changed {target} from {} to {}", s("from"), s("role")),
            "member.deactivated" => {
                format!("Deactivated {target}; {} unassigned", plural(n("unassigned"), "open task", "open tasks"))
            }
            "member.reactivated" => format!("Reactivated {target}"),
            "password_reset.created" => format!("Created a password reset link for {target}"),
            "invite.created" => {
                let keys: Vec<&str> =
                    d["projects"].as_array().into_iter().flatten().filter_map(|p| p["key"].as_str()).collect();
                let role = s("role");
                let article = if role == "admin" { "an" } else { "a" };
                let keys = if keys.is_empty() { "no projects".to_string() } else { keys.join(", ") };
                format!("Created {article} {role} invite ({keys})")
            }
            "invite.revoked" => "Revoked an invite link".into(),
            "invite.accepted" => {
                format!("Joined as {} with invite from {}", s("role"), person(d["invited_by"].as_str()))
            }
            "project.visibility" => format!("Made {} {}", project(), s("visibility")),
            "project.member_set" => match d["from"].as_str() {
                None => format!("Added {user} to {} as {}", project(), s("role")),
                Some(_) => format!("Set {user} to {} on {}", s("role"), project()),
            },
            "project.member_removed" => format!("Removed {user} from {}", project()),
            "project.deleted" => format!("Deleted the project {} ({})", s("name"), s("key")),
            "api_token.created" => {
                let scope = TokenScope::parse(&s("scope")).unwrap_or(TokenScope::Read);
                format!("Created the API token “{}” ({})", s("name"), scope.display().to_lowercase())
            }
            "api_token.revoked" => format!("Revoked the API token “{}”", s("name")),
            other => other.to_string(),
        }
    }
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// An import's answer in words: what came in, and what was left out.
pub fn import_text(s: &ImportSummary) -> String {
    let n = |v: u32| u64::from(v);
    let mut text = format!(
        "Imported {} and {}.",
        plural(n(s.projects), "project", "projects"),
        plural(n(s.tasks), "work item", "work items")
    );
    if s.skipped_cycles > 0 {
        text.push_str(&format!(" Cycles aren't part of OpenBoard Online: {} left out.", were(s.skipped_cycles)));
    }
    if s.skipped_pins > 0 {
        let pins = plural(n(s.skipped_pins), "pin", "pins");
        text.push_str(&format!(" {pins} {} left out.", if s.skipped_pins == 1 { "was" } else { "were" }));
    }
    if s.renumbered > 0 {
        let items = plural(n(s.renumbered), "work item", "work items");
        let numbers = if s.renumbered == 1 { "a new number: its was" } else { "new numbers: theirs were" };
        text.push_str(&format!(" {items} got {numbers} taken."));
    }
    text
}

fn were(n: u32) -> String {
    format!("{n} {}", if n == 1 { "was" } else { "were" })
}

/// One of the person's sessions (a signed-in app).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SessionRow {
    pub id: Uuid,
    pub label: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    /// This app's own session.
    pub current: bool,
}

/// The link someone opens to join: `<server>/join#TOKEN`.
pub fn invite_link(server: &str, token: &str) -> String {
    format!("{}/join#{token}", server.trim_end_matches('/'))
}

/// The link someone opens to choose a new password: `<server>/join#reset-TOKEN`.
pub fn reset_link(server: &str, token: &str) -> String {
    format!("{}/join#reset-{token}", server.trim_end_matches('/'))
}
