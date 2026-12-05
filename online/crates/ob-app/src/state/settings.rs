//! What this computer remembers about how the app looks and works: the Settings screen and the
//! board's Display options (the Mac app's `Settings.swift`). Kept in `settings.json` beside the
//! session file. A value that is missing or not understood takes its default, so a file from an
//! older or newer app still opens.
use std::path::Path;

use ob_client::query::DoneWindow;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

pub const FILE: &str = "settings.json";

/// Work items as Kanban lanes or as a list with a section per lane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    Kanban,
    List,
}

impl Layout {
    pub const ALL: [Layout; 2] = [Layout::Kanban, Layout::List];

    pub fn title(self) -> &'static str {
        match self {
            Layout::Kanban => "Kanban",
            Layout::List => "List",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Layout::Kanban => "kanban",
            Layout::List => "list",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

impl Density {
    pub const ALL: [Density; 2] = [Density::Comfortable, Density::Compact];

    pub fn title(self) -> &'static str {
        match self {
            Density::Comfortable => "Comfortable",
            Density::Compact => "Compact",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Density::Comfortable => "comfortable",
            Density::Compact => "compact",
        }
    }
}

/// What the window shows when the app opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Launch {
    #[default]
    Home,
    LastProject,
}

impl Launch {
    pub const ALL: [Launch; 2] = [Launch::Home, Launch::LastProject];

    pub fn title(self) -> &'static str {
        match self {
            Launch::Home => "Home",
            Launch::LastProject => "Last viewed project",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Launch::Home => "home",
            Launch::LastProject => "last_project",
        }
    }
}

/// Where a new work item goes in its lane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewItems {
    Top,
    #[default]
    Bottom,
}

impl NewItems {
    pub const ALL: [NewItems; 2] = [NewItems::Top, NewItems::Bottom];

    pub fn title(self) -> &'static str {
        match self {
            NewItems::Top => "Top of the lane",
            NewItems::Bottom => "Bottom of the lane",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            NewItems::Top => "top",
            NewItems::Bottom => "bottom",
        }
    }

    pub fn on_top(self) -> bool {
        self == NewItems::Top
    }
}

/// Light or dark: as the system is, or chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn title(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    /// Whether the window draws dark, given whether the system is dark.
    pub fn dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }
}

/// The color of buttons, selection and links. Indigo is the prototype's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Accent {
    #[default]
    Indigo,
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Green,
    Teal,
    Graphite,
}

impl Accent {
    pub const ALL: [Accent; 9] = [
        Accent::Indigo,
        Accent::Blue,
        Accent::Purple,
        Accent::Pink,
        Accent::Red,
        Accent::Orange,
        Accent::Green,
        Accent::Teal,
        Accent::Graphite,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Accent::Indigo => "Indigo",
            Accent::Blue => "Blue",
            Accent::Purple => "Purple",
            Accent::Pink => "Pink",
            Accent::Red => "Red",
            Accent::Orange => "Orange",
            Accent::Green => "Green",
            Accent::Teal => "Teal",
            Accent::Graphite => "Graphite",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Accent::Indigo => "indigo",
            Accent::Blue => "blue",
            Accent::Purple => "purple",
            Accent::Pink => "pink",
            Accent::Red => "red",
            Accent::Orange => "orange",
            Accent::Green => "green",
            Accent::Teal => "teal",
            Accent::Graphite => "graphite",
        }
    }
}

/// Where the open project's theme shows (the Mac app's "Project theme").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectThemes {
    #[default]
    Window,
    Sidebar,
    Off,
}

impl ProjectThemes {
    pub const ALL: [ProjectThemes; 3] = [ProjectThemes::Window, ProjectThemes::Sidebar, ProjectThemes::Off];

    pub fn title(self) -> &'static str {
        match self {
            ProjectThemes::Window => "Sidebar and window",
            ProjectThemes::Sidebar => "Sidebar only",
            ProjectThemes::Off => "Off",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ProjectThemes::Window => "window",
            ProjectThemes::Sidebar => "sidebar",
            ProjectThemes::Off => "off",
        }
    }
}

/// What a card shows besides its title (and its assignee, which always shows).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFields {
    pub type_and_id: bool,
    pub priority: bool,
    pub labels: bool,
    pub due_date: bool,
    pub module: bool,
}

impl Default for CardFields {
    fn default() -> Self {
        Self { type_and_id: true, priority: true, labels: true, due_date: true, module: true }
    }
}

/// One of the card's fields, for the Settings screen and the Display menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardField {
    TypeAndId,
    Priority,
    Labels,
    DueDate,
    Module,
}

impl CardField {
    pub const ALL: [CardField; 5] =
        [CardField::TypeAndId, CardField::Priority, CardField::Labels, CardField::DueDate, CardField::Module];

    pub fn title(self) -> &'static str {
        match self {
            CardField::TypeAndId => "Type and ID",
            CardField::Priority => "Priority",
            CardField::Labels => "Labels",
            CardField::DueDate => "Due date",
            CardField::Module => "Module",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            CardField::TypeAndId => "type_and_id",
            CardField::Priority => "priority",
            CardField::Labels => "labels",
            CardField::DueDate => "due_date",
            CardField::Module => "module",
        }
    }
}

impl CardFields {
    pub fn get(&self, f: CardField) -> bool {
        match f {
            CardField::TypeAndId => self.type_and_id,
            CardField::Priority => self.priority,
            CardField::Labels => self.labels,
            CardField::DueDate => self.due_date,
            CardField::Module => self.module,
        }
    }

    pub fn set(&mut self, f: CardField, on: bool) {
        match f {
            CardField::TypeAndId => self.type_and_id = on,
            CardField::Priority => self.priority = on,
            CardField::Labels => self.labels = on,
            CardField::DueDate => self.due_date = on,
            CardField::Module => self.module = on,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub layout: Layout,
    pub card: CardFields,
    /// The Backlog as the first Kanban column.
    pub backlog_column: bool,
    pub density: Density,
    pub done_window: DoneWindow,
    pub launch: Launch,
    /// The project viewed last, for "Open at launch: Last viewed project".
    pub last_project: Option<Uuid>,
    pub new_items: NewItems,
    pub appearance: Appearance,
    pub accent: Accent,
    pub project_themes: ProjectThemes,
}

impl Settings {
    /// The defaults (see design.md, M6): Kanban, every card field, the backlog column,
    /// Comfortable, all finished work, Home at launch, new items at the bottom, System, indigo,
    /// themes on the sidebar and window.
    pub fn new() -> Self {
        Self {
            layout: Layout::Kanban,
            card: CardFields::default(),
            backlog_column: true,
            density: Density::Comfortable,
            done_window: DoneWindow::All,
            launch: Launch::Home,
            last_project: None,
            new_items: NewItems::Bottom,
            appearance: Appearance::System,
            accent: Accent::Indigo,
            project_themes: ProjectThemes::Window,
        }
    }

    /// The settings in `dir`, or the defaults.
    pub fn load_from(dir: &Path) -> Settings {
        std::fs::read(dir.join(FILE))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .map(|v| Settings::from_value(&v))
            .unwrap_or_default()
    }

    /// Each value that is there and understood; the default for the rest.
    pub fn from_value(v: &Value) -> Settings {
        let mut s = Settings::new();
        take(v, "layout", &mut s.layout);
        if let Some(card) = v.get("card") {
            take(card, "type_and_id", &mut s.card.type_and_id);
            take(card, "priority", &mut s.card.priority);
            take(card, "labels", &mut s.card.labels);
            take(card, "due_date", &mut s.card.due_date);
            take(card, "module", &mut s.card.module);
        }
        take(v, "backlog_column", &mut s.backlog_column);
        take(v, "density", &mut s.density);
        take(v, "done_window", &mut s.done_window);
        take(v, "launch", &mut s.launch);
        take(v, "last_project", &mut s.last_project);
        take(v, "new_items", &mut s.new_items);
        take(v, "appearance", &mut s.appearance);
        take(v, "accent", &mut s.accent);
        take(v, "project_themes", &mut s.project_themes);
        s
    }

    pub fn save_to(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!("{FILE}.tmp"));
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("settings serialize"))?;
        std::fs::rename(tmp, dir.join(FILE))
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::new()
    }
}

fn take<T: DeserializeOwned>(v: &Value, key: &str, into: &mut T) {
    if let Some(x) = v.get(key).and_then(|x| T::deserialize(x).ok()) {
        *into = x;
    }
}

/// What a Done lane says under its cards when its window hides some: "4 older hidden · last 30
/// days shown".
pub fn hidden_note(hidden: usize, window: DoneWindow) -> String {
    format!("{hidden} older hidden · {} shown", window.title().to_lowercase())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_defaults_are_the_ones_design_md_names() {
        let s = Settings::new();
        assert_eq!(s.layout, Layout::Kanban);
        assert_eq!(
            s.card,
            CardFields { type_and_id: true, priority: true, labels: true, due_date: true, module: true }
        );
        assert!(s.backlog_column);
        assert_eq!(s.density, Density::Comfortable);
        assert_eq!(s.done_window, DoneWindow::All);
        assert_eq!((s.launch, s.last_project), (Launch::Home, None));
        assert_eq!(s.new_items, NewItems::Bottom, "the Mac app's and the prototype's");
        assert_eq!(
            (s.appearance, s.accent, s.project_themes),
            (Appearance::System, Accent::Indigo, ProjectThemes::Window)
        );
    }

    #[test]
    fn settings_round_trip_through_their_file() {
        let dir = std::env::temp_dir().join(format!("ob-settings-{}", Uuid::new_v4()));
        assert_eq!(Settings::load_from(&dir), Settings::new(), "no file yet: the defaults");
        let mut s = Settings::new();
        s.layout = Layout::List;
        s.card.labels = false;
        s.backlog_column = false;
        s.density = Density::Compact;
        s.done_window = DoneWindow::Month;
        s.launch = Launch::LastProject;
        s.last_project = Some(Uuid::from_u128(100));
        s.new_items = NewItems::Top;
        s.appearance = Appearance::Dark;
        s.accent = Accent::Teal;
        s.project_themes = ProjectThemes::Off;
        s.save_to(&dir).unwrap();
        assert_eq!(Settings::load_from(&dir), s);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_value_that_is_missing_or_not_understood_takes_its_default() {
        let v = json!({
            "layout": "list",
            "density": "roomy",
            "accent": 7,
            "card": { "labels": false, "module": "no" },
            "done_window": "month",
            "appearance": null,
            "from_a_newer_app": true
        });
        let s = Settings::from_value(&v);
        assert_eq!(s.layout, Layout::List);
        assert_eq!(s.density, Density::Comfortable);
        assert_eq!(s.accent, Accent::Indigo);
        assert!(!s.card.labels);
        assert!(s.card.module && s.card.type_and_id, "the card's other fields keep theirs");
        assert_eq!(s.done_window, DoneWindow::Month);
        assert_eq!(s.appearance, Appearance::System);
        assert!(s.backlog_column);
        // A file that isn't JSON at all: the defaults.
        let dir = std::env::temp_dir().join(format!("ob-settings-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), b"{ not json").unwrap();
        assert_eq!(Settings::load_from(&dir), Settings::new());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_done_lane_says_how_much_its_window_hides() {
        assert_eq!(hidden_note(4, DoneWindow::Month), "4 older hidden · last 30 days shown");
        assert_eq!(hidden_note(1, DoneWindow::Week), "1 older hidden · last 7 days shown");
    }

    #[test]
    fn system_appearance_follows_the_system_and_the_others_dont() {
        assert!(Appearance::System.dark(true) && !Appearance::System.dark(false));
        assert!(!Appearance::Light.dark(true));
        assert!(Appearance::Dark.dark(false));
    }
}
