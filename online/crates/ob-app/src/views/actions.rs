//! Every action the window has, once: its name, its shortcut, its menu. The menu bar, the key
//! bindings and the command bar are all made from [`COMMANDS`], so an action can't have one
//! without the others. Shortcuts use `secondary` (Cmd on macOS, Ctrl elsewhere).
use gpui_kit::{Action, App, KeyBinding, Menu, MenuItem};

gpui_kit::actions!(
    openboard,
    [
        OpenPalette,
        NewTask,
        NewProject,
        NewPage,
        GoHome,
        GoAssigned,
        GoPinned,
        ShowBoard,
        ShowOverview,
        ShowDocs,
        ShowArchive,
        ShowLabels,
        ShowAccess,
        InvitePeople,
        GoMembers,
        GoInvites,
        GoAudit,
        ShowAccount,
        NewApiToken,
        ShowSettings,
        ToggleLayout,
        ShowProjectSettings,
        ChangeIcon,
        EditTheme,
        ManageProjects,
        ArchiveProject,
        DeleteProject,
        ImportFile,
        TogglePin,
        ArchiveTask,
        NewChannel,
        NewDirectMessage,
        ShowChannelMembers,
        EditChannel,
        EditOrViewPage,
        PageHistory,
        MovePage,
        ArchivePage,
        CloseOverlay,
        SignOut,
        Quit,
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuName {
    App,
    File,
    Go,
    View,
    Project,
    WorkItem,
    Channel,
    Page,
}

impl MenuName {
    pub const ALL: [MenuName; 8] = [
        MenuName::App,
        MenuName::File,
        MenuName::Go,
        MenuName::View,
        MenuName::Project,
        MenuName::WorkItem,
        MenuName::Channel,
        MenuName::Page,
    ];

    pub fn title(self) -> &'static str {
        match self {
            MenuName::App => "OpenBoard Online",
            MenuName::File => "File",
            MenuName::Go => "Go",
            MenuName::View => "View",
            MenuName::Project => "Project",
            MenuName::WorkItem => "Work Item",
            MenuName::Channel => "Channel",
            MenuName::Page => "Page",
        }
    }
}

pub struct Command {
    pub name: &'static str,
    /// The shortcut, in GPUI's notation.
    pub keys: &'static str,
    pub menu: MenuName,
    pub action: fn() -> Box<dyn Action>,
    /// Shown in the command bar (Close and Quit are not).
    pub in_palette: bool,
}

macro_rules! cmd {
    ($name:literal, $keys:literal, $menu:ident, $action:ident, $palette:literal) => {
        Command { name: $name, keys: $keys, menu: MenuName::$menu, action: || Box::new($action), in_palette: $palette }
    };
}

pub const COMMANDS: &[Command] = &[
    cmd!("Settings…", "secondary-,", App, ShowSettings, true),
    cmd!("Account…", "alt-secondary-u", App, ShowAccount, true),
    cmd!("New API Token…", "alt-secondary-t", App, NewApiToken, true),
    cmd!("Sign Out", "secondary-shift-o", App, SignOut, true),
    cmd!("Quit OpenBoard Online", "secondary-q", App, Quit, false),
    cmd!("New Work Item…", "secondary-n", File, NewTask, true),
    cmd!("New Project…", "secondary-shift-n", File, NewProject, true),
    cmd!("New Page", "alt-secondary-n", File, NewPage, true),
    cmd!("New Channel…", "secondary-shift-c", File, NewChannel, true),
    cmd!("New Direct Message…", "secondary-shift-m", File, NewDirectMessage, true),
    cmd!("Invite People…", "secondary-shift-i", File, InvitePeople, true),
    cmd!("Import…", "secondary-o", File, ImportFile, true),
    cmd!("Search…", "secondary-k", File, OpenPalette, false),
    cmd!("Go to Home", "secondary-1", Go, GoHome, true),
    cmd!("Show Work Assigned to Me", "secondary-2", Go, GoAssigned, true),
    cmd!("Show Pinned", "secondary-3", Go, GoPinned, true),
    cmd!("Members", "secondary-4", Go, GoMembers, true),
    cmd!("Invites", "secondary-5", Go, GoInvites, true),
    cmd!("Audit Log", "secondary-6", Go, GoAudit, true),
    cmd!("Board", "alt-secondary-1", View, ShowBoard, true),
    cmd!("Overview", "alt-secondary-2", View, ShowOverview, true),
    cmd!("Docs", "alt-secondary-3", View, ShowDocs, true),
    cmd!("Archive", "alt-secondary-4", View, ShowArchive, true),
    cmd!("Labels and Modules", "alt-secondary-5", View, ShowLabels, true),
    cmd!("Members & Access", "alt-secondary-6", View, ShowAccess, true),
    cmd!("Kanban or List", "alt-secondary-l", View, ToggleLayout, true),
    cmd!("Close", "escape", View, CloseOverlay, false),
    cmd!("Project Settings…", "alt-secondary-e", Project, ShowProjectSettings, true),
    cmd!("Change Icon…", "alt-secondary-i", Project, ChangeIcon, true),
    cmd!("Edit Theme…", "secondary-shift-t", Project, EditTheme, true),
    cmd!("Manage Projects…", "alt-secondary-p", Project, ManageProjects, true),
    cmd!("Archive or Restore Project", "alt-secondary-shift-a", Project, ArchiveProject, true),
    // Not a text-editing key such as Cmd-Delete: those fire while typing in a field.
    cmd!("Delete Project…", "alt-secondary-shift-d", Project, DeleteProject, true),
    cmd!("Pin or Unpin Work Item", "secondary-shift-p", WorkItem, TogglePin, true),
    cmd!("Archive or Restore Work Item", "secondary-shift-a", WorkItem, ArchiveTask, true),
    cmd!("Channel Members…", "secondary-shift-u", Channel, ShowChannelMembers, true),
    cmd!("Edit Channel…", "secondary-shift-r", Channel, EditChannel, true),
    cmd!("Edit or View Page", "secondary-shift-e", Page, EditOrViewPage, true),
    cmd!("Page History…", "secondary-shift-h", Page, PageHistory, true),
    cmd!("Move Page…", "alt-secondary-m", Page, MovePage, true),
    cmd!("Archive or Restore Page", "alt-secondary-a", Page, ArchivePage, true),
];

/// The key context the shell's root element sets.
pub const CONTEXT: &str = "OpenBoard";

pub fn bind_keys(cx: &mut App) {
    let context = gpui_kit::KeyBindingContextPredicate::parse(CONTEXT).ok().map(std::rc::Rc::new);
    let bindings: Vec<KeyBinding> = COMMANDS
        .iter()
        .map(|c| {
            // Quit works everywhere, the sign-in screen too.
            let context = if c.name.starts_with("Quit") { None } else { context.clone() };
            KeyBinding::load(c.keys, (c.action)(), context, false, None, cx).expect("a valid shortcut")
        })
        .collect();
    cx.bind_keys(bindings);
}

pub fn menus() -> Vec<Menu> {
    MenuName::ALL
        .iter()
        .map(|m| {
            let mut menu = Menu::new(m.title());
            menu.items = COMMANDS
                .iter()
                .filter(|c| c.menu == *m)
                .map(|c| MenuItem::Action {
                    name: c.name.into(),
                    action: (c.action)(),
                    os_action: None,
                    checked: false,
                    disabled: false,
                })
                .collect();
            menu
        })
        .collect()
}

pub fn set_menus(cx: &mut App) {
    cx.set_menus(menus());
}
