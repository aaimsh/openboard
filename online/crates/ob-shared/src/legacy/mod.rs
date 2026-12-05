//! OpenBoard (Mac app) export files: their shape and validation. The server turns a valid file into
//! an import plan and runs it in one transaction. Cycles are not part of OpenBoard Online: they are
//! counted and skipped, and the summary says so.
use std::collections::HashSet;

use serde::Deserialize;

use crate::model::{PinKind, Priority, TaskKind, TaskStatus, ThemeMode};
use crate::rules::text::{required_text, validate_date};

pub const FORMAT: &str = "openboard";
/// The app's previous name; its files still import.
pub const PREVIOUS_FORMAT: &str = "openagile";
/// The newest export version this server reads.
pub const VERSION: u32 = 8;

#[derive(Debug, Clone, Deserialize)]
pub struct ExportFile {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub exported_at: i64,
    pub projects: Vec<Project>,
    #[serde(default)]
    pub lanes: Vec<Lane>,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default)]
    pub cycles: Vec<Cycle>,
    #[serde(default)]
    pub modules: Vec<Module>,
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub pins: Vec<Pin>,
    #[serde(default)]
    pub history: Vec<Change>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub theme_colors: Vec<String>,
    #[serde(default)]
    pub theme_mode: ThemeMode,
    #[serde(default = "default_intensity")]
    pub theme_intensity: i64,
    #[serde(default)]
    pub theme_grain: i64,
}

fn default_intensity() -> i64 {
    crate::model::DEFAULT_THEME_INTENSITY
}

#[derive(Debug, Clone, Deserialize)]
pub struct Lane {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub status: TaskStatus,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Label {
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Cycle {
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(default)]
    pub start_date: String,
    #[serde(default)]
    pub end_date: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Module {
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    /// Empty in files from before lanes; the task then goes to a lane by status.
    #[serde(default)]
    pub lane_id: String,
    #[serde(default)]
    pub number: i64,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    pub status: TaskStatus,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub completed_at: Option<i64>,
    #[serde(default)]
    pub label_ids: Vec<String>,
    #[serde(default)]
    pub kind: TaskKind,
    #[serde(default)]
    pub cycle_id: Option<String>,
    #[serde(default)]
    pub module_id: Option<String>,
    #[serde(default)]
    pub archived_at: Option<i64>,
}

/// Pins of cycles are dropped with the cycles.
#[derive(Debug, Clone, Deserialize)]
pub struct Pin {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub item_id: String,
    #[serde(default)]
    pub sort_order: i64,
}

impl Pin {
    pub fn pin_kind(&self) -> Option<PinKind> {
        PinKind::parse(&self.kind)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Change {
    pub task_id: String,
    pub at: i64,
    pub field: String,
    #[serde(default)]
    pub old_value: String,
    #[serde(default)]
    pub new_value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ImportError(pub String);

pub fn parse(json: &str) -> Result<ExportFile, ImportError> {
    let file: ExportFile = serde_json::from_str(json)
        .map_err(|error| ImportError(format!("This is not an OpenBoard export file ({error}).")))?;
    validate(&file)?;
    Ok(file)
}

pub fn validate(file: &ExportFile) -> Result<(), ImportError> {
    if file.format != FORMAT && file.format != PREVIOUS_FORMAT {
        return Err(ImportError(format!("Unknown file format '{}'.", file.format)));
    }
    if file.version > VERSION {
        return Err(ImportError(format!(
            "This file was exported by a newer OpenBoard (format version {}).",
            file.version
        )));
    }
    let named = |value: &str, field: &str| required_text(value, field).map(|_| ()).map_err(|e| ImportError(e.message));
    let unique = |seen: &mut HashSet<String>, id: &str, what: &str| {
        if seen.insert(id.to_string()) { Ok(()) } else { Err(ImportError(format!("{what} id {id} appears twice."))) }
    };
    let mut ids = HashSet::new();
    for project in &file.projects {
        named(&project.name, "Project name")?;
        unique(&mut ids, &project.id, "Project")?;
    }
    let mut ids = HashSet::new();
    for lane in &file.lanes {
        named(&lane.name, "Lane name")?;
        unique(&mut ids, &lane.id, "Lane")?;
    }
    let mut ids = HashSet::new();
    for label in &file.labels {
        named(&label.name, "Label name")?;
        unique(&mut ids, &label.id, "Label")?;
    }
    for module in &file.modules {
        named(&module.name, "Module name")?;
    }
    let mut ids = HashSet::new();
    for task in &file.tasks {
        named(&task.title, "Task title")?;
        if let Some(due) = &task.due_date {
            validate_date(due).map_err(|e| ImportError(e.message))?;
        }
        unique(&mut ids, &task.id, "Task")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = include_str!("../../../../../samples/sample-data.json");

    #[test]
    fn legacy_sample_file_parses_and_validates() {
        let file = parse(SAMPLE).unwrap();
        assert_eq!(file.projects.len(), 5);
        assert_eq!(file.tasks.len(), 56);
        assert_eq!(file.cycles.len(), 3);
        assert!(file.pins.iter().all(|p| p.pin_kind().is_some() || p.kind == "cycle"));
    }

    #[test]
    fn legacy_file_validation_names_the_problem() {
        let base =
            r#"{"format":"openboard","version":8,"exported_at":0,"projects":[{"id":"p","name":"A"}],"tasks":[]}"#;
        assert!(parse(base).is_ok());
        let err = |json: &str| parse(json).unwrap_err().0;
        assert_eq!(err(&base.replace("openboard", "trello")), "Unknown file format 'trello'.");
        assert!(parse(&base.replace("openboard", "openagile")).is_ok());
        assert!(err(&base.replace("\"version\":8", "\"version\":9")).contains("newer OpenBoard"));
        assert_eq!(err(&base.replace("\"A\"", "\"  \"")), "Project name cannot be empty.");
        let twice = base.replace(r#"{"id":"p","name":"A"}"#, r#"{"id":"p","name":"A"},{"id":"p","name":"B"}"#);
        assert_eq!(err(&twice), "Project id p appears twice.");
        let bad_date = base.replace(
            "\"tasks\":[]",
            r#""tasks":[{"id":"t","project_id":"p","title":"T","status":"todo","due_date":"2026-02-30"}]"#,
        );
        assert!(err(&bad_date).contains("is not a date"));
        assert!(err("[]").starts_with("This is not an OpenBoard export file"));
    }
}
