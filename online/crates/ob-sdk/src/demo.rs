//! The demo workspace of the requirements prototype, so the app can be tried with the same data:
//! Acme Studio with the sample projects (`samples/sample-data.json`), seven people in every role,
//! two private projects, two guests, assignees, Arabic tasks, pins and a pending invite.
//!
//! Everything is made through the API by the person who would do it, so the server's rules apply
//! on the way. `scripts/try.sh` runs it through `examples/demo.rs`; `ob-server/tests/demo.rs`
//! checks the result against the prototype. Chat and docs join here when their milestones land.
use std::collections::HashMap;

use chrono::NaiveDate;
use ob_shared::records::{Snapshot, TaskRecord};
use reqwest::Method;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::rest::{Client, SdkError};

pub const WORKSPACE: &str = "Acme Studio";

/// Everyone's password.
pub const PASSWORD: &str = "openboard-demo";

/// The prototype's today. Due dates keep their distance from it: what the prototype showed due
/// today is due on the day the demo is made.
pub fn prototype_today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 5).expect("a real date")
}

/// The sample file was exported 18 days before the prototype's today, which moved its due dates
/// by that much.
pub const SAMPLE_DAYS: i64 = 18;

/// Today on this computer's clock, for the demo's due dates.
pub fn local_today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

pub struct Person {
    /// The short name the tables below use.
    pub key: &'static str,
    pub name: &'static str,
    pub email: &'static str,
    /// `owner`, `admin`, `member` or `guest`.
    pub role: &'static str,
    pub color: &'static str,
    /// Project roles: (project key, `manager` | `editor` | `viewer`).
    pub projects: &'static [(&'static str, &'static str)],
    /// Who sent their invite (the prototype's audit log).
    pub invited_by: &'static str,
    /// Deactivated once the rest is made: can't sign in, keeps their history.
    pub deactivated: bool,
}

/// The owner first: setting up the server makes her.
pub const PEOPLE: &[Person] = &[
    Person {
        key: "maya",
        name: "Maya Chen",
        email: "maya@acme.test",
        role: "owner",
        color: "#7048e8",
        projects: &[],
        invited_by: "",
        deactivated: false,
    },
    Person {
        key: "omar",
        name: "Omar Haddad",
        email: "omar@acme.test",
        role: "admin",
        color: "#1c7ed6",
        projects: &[],
        invited_by: "maya",
        deactivated: false,
    },
    Person {
        key: "lina",
        name: "Lina Saleh",
        email: "lina@acme.test",
        role: "member",
        color: "#0ca678",
        projects: &[("OB", "editor"), ("WEB", "manager"), ("JP", "viewer")],
        invited_by: "maya",
        deactivated: false,
    },
    Person {
        key: "jonas",
        name: "Jonas Weber",
        email: "jonas@acme.test",
        role: "member",
        color: "#e8590c",
        projects: &[("OB", "manager"), ("HOME", "manager")],
        invited_by: "maya",
        deactivated: false,
    },
    Person {
        key: "rami",
        name: "Rami Kassem",
        email: "rami@contractor.test",
        role: "guest",
        color: "#c2255c",
        projects: &[("WEB", "editor")],
        invited_by: "omar",
        deactivated: false,
    },
    Person {
        key: "noura",
        name: "نورة العتيبي",
        email: "noura@client.test",
        role: "guest",
        color: "#5c940d",
        projects: &[("HOME", "viewer")],
        invited_by: "omar",
        deactivated: false,
    },
    Person {
        key: "tom",
        name: "Tom Price",
        email: "tom@acme.test",
        role: "member",
        color: "#868e96",
        projects: &[("OB", "editor")],
        invited_by: "maya",
        deactivated: true,
    },
];

/// Projects only their members see; the others are open to every member.
pub const PRIVATE_PROJECTS: &[&str] = &["WEB", "HOME"];

/// Who each sample task is assigned to: the prototype's rotation over each project's people.
pub const ASSIGNEES: &[(&str, &str)] = &[
    ("HOME-4", "jonas"),
    ("HOME-7", "maya"),
    ("HOME-10", "jonas"),
    ("HOME-2", "maya"),
    ("HOME-8", "jonas"),
    ("HOME-11", "maya"),
    ("HOME-6", "jonas"),
    ("HOME-12", "maya"),
    ("JP-1", "omar"),
    ("JP-5", "omar"),
    ("JP-2", "omar"),
    ("JP-7", "omar"),
    ("OB-1", "jonas"),
    ("OB-7", "lina"),
    ("OB-12", "omar"),
    ("OB-16", "maya"),
    ("OB-2", "jonas"),
    ("OB-8", "lina"),
    ("OB-13", "omar"),
    ("OB-17", "maya"),
    ("OB-3", "jonas"),
    ("OB-9", "lina"),
    ("OB-18", "omar"),
    ("OB-10", "maya"),
    ("OB-19", "jonas"),
    ("OB-5", "lina"),
    ("OB-11", "omar"),
    ("OB-6", "maya"),
    ("OB-21", "jonas"),
    ("OB-22", "lina"),
    ("WEB-5", "lina"),
    ("WEB-9", "rami"),
    ("WEB-11", "maya"),
    ("WEB-6", "lina"),
    ("WEB-10", "rami"),
    ("WEB-12", "maya"),
    ("WEB-7", "lina"),
    ("WEB-13", "rami"),
    ("WEB-4", "maya"),
];

/// Tom's open tasks. Deactivating him unassigns them, as the prototype's audit log says
/// ("3 open tasks unassigned").
pub const TOM_TASKS: &[&str] = &["OB-4", "OB-14", "OB-15"];

pub struct NewTask {
    /// The id the task must get, such as `WEB-14`.
    pub reference: &'static str,
    /// Who makes it.
    pub by: &'static str,
    pub lane: &'static str,
    pub title: &'static str,
    pub notes: &'static str,
    pub kind: &'static str,
    pub priority: &'static str,
    /// As the prototype showed it; moved like the sample's.
    pub due: &'static str,
    pub assignee: &'static str,
    pub labels: &'static [&'static str],
    pub on_top: bool,
}

/// The prototype's Arabic and mixed-direction tasks.
pub const NEW_TASKS: &[NewTask] = &[
    NewTask {
        reference: "WEB-14",
        by: "lina",
        lane: "In Progress",
        title: "ترجمة صفحة «من نحن» إلى العربية",
        notes: "نحتاج نسخة عربية من صفحة **من نحن** قبل الإطلاق.\n\n- راجع النص الإنجليزي في WEB-9 أولاً.\n- استخدم الأرقام العربية: ١٢ مشروعاً منذ ٢٠٢٠.\n- الرابط النهائي: https://example.com/ar/about\n\nThe English source is final; only the Arabic copy is open.",
        kind: "task",
        priority: "high",
        due: "2026-12-09",
        assignee: "rami",
        labels: &["Content"],
        on_top: true,
    },
    NewTask {
        reference: "WEB-15",
        by: "rami",
        lane: "To Do",
        title: "إصلاح رابط WEB-12 في https://example.com/ar قبل ٢٠ ديسمبر",
        notes: "",
        kind: "bug",
        priority: "medium",
        due: "2026-12-20",
        assignee: "lina",
        labels: &["Bug"],
        on_top: true,
    },
    NewTask {
        reference: "HOME-13",
        by: "jonas",
        lane: "To Do",
        title: "Order the زليج tiles for the bathroom wall",
        notes: "",
        kind: "task",
        priority: "low",
        due: "2026-12-12",
        assignee: "jonas",
        labels: &[],
        on_top: false,
    },
];

/// Pins besides the owner's, which come with the sample file (OB-1 and the module Board).
pub const PINS: &[(&str, &str)] = &[("rami", "WEB-14")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filled {
    /// The server was new; the demo workspace is made.
    Made,
    /// The server was already set up; nothing changed.
    AlreadySetUp,
}

/// Makes the demo workspace on a server that isn't set up yet. `sample` is the text of
/// `samples/sample-data.json`; `today` decides the due dates.
pub async fn fill(server: &str, setup_token: &str, sample: &str, today: NaiveDate) -> Result<Filled, String> {
    let anon = Client::new(server);
    if anon.meta().await.map_err(failed("reaching the server"))?.set_up {
        return Ok(Filled::AlreadySetUp);
    }
    let owner = &PEOPLE[0];
    let signed = anon
        .setup(setup_token, WORKSPACE, owner.name, owner.email, PASSWORD)
        .await
        .map_err(failed("setting up the workspace"))?;
    let ws = signed.workspaces.first().ok_or("setting up gave no workspace")?.id;
    let maya = anon.with_token(&signed.token);
    let mut people: HashMap<&str, (Client, Uuid)> = HashMap::from([(owner.key, (maya.clone(), signed.user.id))]);

    // The sample projects, with their due dates moved to today.
    let shift = SAMPLE_DAYS + (today - prototype_today()).num_days();
    let file = move_due_dates(sample, shift)?;
    maya.send_raw(
        Method::POST,
        &format!("/workspaces/{ws}/import?mode=merge&visibility=open"),
        Some(file.into_bytes()),
    )
    .await
    .map_err(failed("importing the sample projects"))?;
    let snapshot: Snapshot =
        maya.get(&format!("/workspaces/{ws}/snapshot")).await.map_err(failed("reading the workspace"))?;
    let index = Index(&snapshot);
    for key in PRIVATE_PROJECTS {
        let body = json!({ "visibility": "private" });
        let _: Value = maya
            .patch(&format!("/projects/{}", index.project(key)?), &body)
            .await
            .map_err(failed(&format!("making {key} private")))?;
    }

    // Everyone else joins by invite, with their project roles.
    for person in &PEOPLE[1..] {
        let inviter = &people.get(person.invited_by).ok_or("an inviter joins before the people they invite")?.0;
        let projects = person
            .projects
            .iter()
            .map(|(key, role)| Ok(json!({ "project_id": index.project(key)?, "role": role })))
            .collect::<Result<Vec<Value>, String>>()?;
        let invite: Value = inviter
            .post(&format!("/workspaces/{ws}/invites"), &json!({ "role": person.role, "projects": projects }))
            .await
            .map_err(failed(&format!("inviting {}", person.name)))?;
        let token = invite["token"].as_str().ok_or("an invite came without its token")?;
        let joined = anon
            .accept_invite(token, person.name, person.email, PASSWORD)
            .await
            .map_err(failed(&format!("{} joining", person.name)))?;
        people.insert(person.key, (anon.with_token(&joined.token), joined.user.id));
    }
    for person in PEOPLE {
        let _: Value = people[person.key]
            .0
            .patch("/me", &json!({ "color": person.color }))
            .await
            .map_err(failed(&format!("setting {}'s color", person.name)))?;
    }

    // Assignees: Lina manages WEB and hands out its work; Maya the rest.
    for (reference, who) in ASSIGNEES.iter().copied().chain(TOM_TASKS.iter().map(|r| (*r, "tom"))) {
        let by = if reference.starts_with("WEB-") { "lina" } else { "maya" };
        let body = json!({ "assignee_id": people[who].1 });
        let _: TaskRecord = people[by]
            .0
            .patch(&format!("/tasks/{}", index.task(reference)?), &body)
            .await
            .map_err(failed(&format!("assigning {reference}")))?;
    }

    let mut made: HashMap<&str, Uuid> = HashMap::new();
    for task in NEW_TASKS {
        let (key, _) = split(task.reference)?;
        let project = index.project(key)?;
        let labels = task.labels.iter().map(|name| index.label(project, name)).collect::<Result<Vec<_>, _>>()?;
        let due = move_date(task.due, (today - prototype_today()).num_days())?;
        let body = json!({
            "lane_id": index.lane(project, task.lane)?, "title": task.title, "notes": task.notes,
            "kind": task.kind, "priority": task.priority, "due_date": due, "label_ids": labels,
            "assignee_id": people[task.assignee].1, "on_top": task.on_top,
        });
        let record: TaskRecord = people[task.by]
            .0
            .post(&format!("/projects/{project}/tasks"), &body)
            .await
            .map_err(failed(&format!("making {}", task.reference)))?;
        let got = format!("{key}-{}", record.number);
        if got != task.reference {
            return Err(format!("the server numbered {} as {got}", task.reference));
        }
        made.insert(task.reference, record.id);
    }
    for (who, reference) in PINS {
        let task = match made.get(reference) {
            Some(id) => *id,
            None => index.task(reference)?,
        };
        let _: Value = people[who]
            .0
            .post(&format!("/workspaces/{ws}/pins"), &json!({ "kind": "task", "item_id": task }))
            .await
            .map_err(failed(&format!("pinning {reference}")))?;
    }

    // An invite nobody has used yet: Omar's, for a guest who may read HOME.
    let body = json!({ "role": "guest", "projects": [{ "project_id": index.project("HOME")?, "role": "viewer" }] });
    let _: Value = people["omar"]
        .0
        .post(&format!("/workspaces/{ws}/invites"), &body)
        .await
        .map_err(failed("making the pending invite"))?;

    for person in PEOPLE.iter().filter(|p| p.deactivated) {
        maya.send_raw(Method::POST, &format!("/workspaces/{ws}/members/{}/deactivate", people[person.key].1), None)
            .await
            .map_err(failed(&format!("deactivating {}", person.name)))?;
    }
    Ok(Filled::Made)
}

/// Who can sign in, for the terminal.
pub fn people_table() -> String {
    let mut out = format!("Everyone's password is {PASSWORD}\n\n");
    for p in PEOPLE {
        let mut what = p.role.to_string();
        if !p.projects.is_empty() {
            let roles: Vec<String> = p.projects.iter().map(|(key, role)| format!("{key} {role}")).collect();
            what = format!("{what}: {}", roles.join(", "));
        }
        if p.deactivated {
            what = format!("{}, deactivated (can't sign in)", p.role);
        }
        out.push_str(&format!("  {:<22} {:<14} {what}\n", p.email, p.name));
    }
    out
}

fn failed(what: &str) -> impl Fn(SdkError) -> String + '_ {
    move |e| format!("{what}: {e}")
}

/// `WEB-14` as (`WEB`, 14).
fn split(reference: &str) -> Result<(&str, i64), String> {
    reference
        .split_once('-')
        .and_then(|(key, n)| Some((key, n.parse().ok()?)))
        .ok_or_else(|| format!("{reference} is not a task id"))
}

fn move_date(date: &str, days: i64) -> Result<String, String> {
    let date: NaiveDate = date.parse().map_err(|_| format!("{date} is not a date"))?;
    let moved = date
        .checked_add_signed(chrono::Duration::days(days))
        .ok_or_else(|| format!("{date} moved by {days} days is no date"))?;
    Ok(moved.format("%Y-%m-%d").to_string())
}

/// The export file with every task's due date moved by `days`.
fn move_due_dates(file: &str, days: i64) -> Result<String, String> {
    let mut value: Value = serde_json::from_str(file).map_err(|e| format!("the sample file: {e}"))?;
    let tasks = value["tasks"].as_array_mut().ok_or("the sample file has no tasks")?;
    for task in tasks {
        if let Some(due) = task["due_date"].as_str() {
            task["due_date"] = Value::String(move_date(due, days)?);
        }
    }
    Ok(value.to_string())
}

/// Finds the sample's projects, lanes, labels and tasks by the names people see.
struct Index<'a>(&'a Snapshot);

impl Index<'_> {
    fn project(&self, key: &str) -> Result<Uuid, String> {
        self.0.projects.values().find(|p| p.key == key).map(|p| p.id).ok_or_else(|| format!("no project {key}"))
    }

    fn task(&self, reference: &str) -> Result<Uuid, String> {
        let (key, number) = split(reference)?;
        let project = self.project(key)?;
        let task = self.0.tasks.values().find(|t| t.project_id == project && t.number == number);
        task.map(|t| t.id).ok_or_else(|| format!("no task {reference}"))
    }

    /// The first lane of that name in the project.
    fn lane(&self, project: Uuid, name: &str) -> Result<Uuid, String> {
        let lanes = self.0.lanes.values().filter(|l| l.project_id == project && l.name == name);
        let lane = lanes.min_by(|a, b| a.position.cmp(&b.position));
        lane.map(|l| l.id).ok_or_else(|| format!("no lane {name}"))
    }

    fn label(&self, project: Uuid, name: &str) -> Result<Uuid, String> {
        let label = self.0.labels.values().find(|l| l.project_id == project && l.name == name);
        label.map(|l| l.id).ok_or_else(|| format!("no label {name}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_dates_move_by_whole_days() {
        assert_eq!(move_date("2026-11-17", 18).unwrap(), "2026-12-05");
        assert_eq!(move_date("2026-12-31", 1).unwrap(), "2027-01-01");
        assert_eq!(move_date("2026-12-05", -5).unwrap(), "2026-11-30");
        assert!(move_date("17/11/2026", 1).is_err());
        let file = r#"{"tasks":[{"due_date":"2026-11-17"},{"due_date":null}]}"#;
        let moved: Value = serde_json::from_str(&move_due_dates(file, 18).unwrap()).unwrap();
        assert_eq!(moved["tasks"][0]["due_date"], "2026-12-05");
        assert_eq!(moved["tasks"][1]["due_date"], Value::Null);
    }

    #[test]
    fn task_ids_split_into_key_and_number() {
        assert_eq!(split("WEB-14").unwrap(), ("WEB", 14));
        assert!(split("WEB").is_err());
        assert!(split("WEB-x").is_err());
    }

    #[test]
    fn every_table_names_real_people() {
        let keys: Vec<&str> = PEOPLE.iter().map(|p| p.key).collect();
        let named =
            ASSIGNEES.iter().map(|(_, who)| *who).chain(PINS.iter().map(|(who, _)| *who)).chain(
                NEW_TASKS.iter().flat_map(|t| [t.by, t.assignee]).chain(PEOPLE[1..].iter().map(|p| p.invited_by)),
            );
        for who in named {
            assert!(keys.contains(&who), "{who}");
        }
        // Inviters join before the people they invite.
        for (i, p) in PEOPLE.iter().enumerate().skip(1) {
            let inviter = keys.iter().position(|k| *k == p.invited_by).unwrap();
            assert!(inviter < i, "{} is invited by someone who joins later", p.name);
        }
    }
}
