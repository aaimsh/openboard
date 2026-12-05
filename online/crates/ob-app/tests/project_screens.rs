//! M6's project screens, driven like a person would: the Overview tab, Project Settings with the
//! icon picker, the theme editor, the project's look on the window, Pinned, Manage Projects and
//! Import.
mod common;

use chrono::Duration;
use common::screen::*;
use gpui_kit::{point, px};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::settings::{ProjectThemes, Settings};
use ob_app::views::actions::COMMANDS;
use ob_app::views::palette::{self, Item};
use ob_app::views::theme_editor::Hsb;
use ob_client::calls::{Call, ImportMode};
use ob_client::fixtures::*;
use ob_client::ops::{Op, ProjectPatch};
use ob_client::query::Filter;
use ob_shared::model::{PinKind, ThemeMode, Visibility};
use ob_shared::records::{LabelRecord, ModuleRecord, PinRecord, Snapshot, Theme};
use serde_json::json;

/// WEB with Header overdue and Footer due in 3 days, Logo finished, a label on Header and a
/// module on Footer.
fn planned_world(me: u128) -> Snapshot {
    let mut snap = world(me);
    let l = LabelRecord {
        id: uid(501),
        project_id: uid(WEB),
        name: "Bug".into(),
        color: "red".into(),
        position: "a".into(),
    };
    snap.labels.insert(l.id, l);
    let m = ModuleRecord {
        id: uid(601),
        project_id: uid(WEB),
        name: "Launch".into(),
        description: String::new(),
        position: "a".into(),
    };
    snap.modules.insert(m.id, m);
    let header = snap.tasks.get_mut(&uid(11)).unwrap();
    header.due_date = Some(today() - Duration::days(1));
    header.label_ids = vec![uid(501)];
    let footer = snap.tasks.get_mut(&uid(12)).unwrap();
    footer.due_date = Some(today() + Duration::days(3));
    footer.module_id = Some(uid(601));
    snap.tasks.get_mut(&uid(14)).unwrap().completed_at = Some(t0());
    snap
}

#[test]
fn the_overview_is_the_second_tab_and_shows_the_projects_numbers() {
    let mut s = open(OWNER, planned_world(OWNER), View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(s.shows("tab-Overview"));
    s.press(&format!("alt-{SECONDARY}-2"));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Overview });
    // Header and Footer to do, the Arabic one in progress, Logo done: 3 open, 1 of 4 done.
    for stat in ["stat-open-3", "stat-in-progress-1", "stat-overdue-1", "stat-done-1", "overview-percent-25"] {
        assert!(s.shows(stat), "{stat}");
    }
    for part in ["progress-done", "progress-doing", "progress-todo"] {
        assert!(s.shows(part), "{part}");
    }
    assert!(!s.shows("progress-backlog"), "no backlog work, no part for it");
    // Due soon: the overdue one first; Recently completed: Logo.
    let (overdue, soon) = (s.bounds(&id("due-soon", 11)), s.bounds(&id("due-soon", 12)));
    assert!(overdue.origin.y < soon.origin.y, "soonest first");
    assert!(s.shows(&id("recently-done", 14)));
    // The prototype's Per lane and Open work per person.
    for lane in [BACKLOG, TODO, DOING, DONE] {
        assert!(s.shows(&id("overview-lane", lane)), "lane {lane}");
    }
    assert!(s.shows(&id("overview-person", OWNER)) && s.shows(&id("overview-person", GUEST)));
    assert!(!s.shows(&id("overview-person", VIEWER)), "a viewer can't be assigned");
    // A work item opens from its row.
    s.click(&id("due-soon", 12));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(12))));
}

#[test]
fn a_label_or_module_on_the_overview_opens_the_board_filtered_by_it() {
    let mut s = open(OWNER, planned_world(OWNER), View::Project { id: uid(WEB), tab: Tab::Overview });
    s.click(&id("overview-label", 501));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(s.shows(&id("card", 11)) && !s.shows(&id("card", 12)), "only Bug work");
    let filter = s.ui.read_with(&s.cx, |ui, _| ui.filter(uid(WEB)));
    assert_eq!(filter, Filter { label: Some(uid(501)), ..Filter::default() });
    s.go_to(View::Project { id: uid(WEB), tab: Tab::Overview });
    s.click(&id("overview-module", 601));
    assert!(s.shows(&id("card", 12)) && !s.shows(&id("card", 11)), "only Launch work");
}

#[test]
fn an_empty_overview_offers_labels_and_modules_to_those_who_can_edit() {
    let mut s = open(OWNER, world(OWNER), View::Project { id: uid(WEB), tab: Tab::Overview });
    assert!(s.shows("overview-add-labels") && s.shows("overview-add-module"));
    s.click("overview-add-module");
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::LabelsAndModules });
    let mut viewer = open(VIEWER, world(VIEWER), View::Project { id: uid(WEB), tab: Tab::Overview });
    assert!(viewer.shows("overview"));
    assert!(!viewer.shows("overview-add-labels") && !viewer.shows("overview-add-module"));
}

/// The error Project Settings shows, if any.
fn settings_error(s: &mut Screen) -> Option<String> {
    s.shell.read_with(&s.cx, |sh, cx| sh.project_settings.as_ref().and_then(|p| p.read(cx).error.clone()))
}

fn preview(s: &mut Screen) -> Option<(uuid::Uuid, Theme)> {
    s.ui.read_with(&s.cx, |ui, _| ui.theme_preview.clone())
}

#[test]
fn project_settings_save_only_what_changed_and_cancel_keeps_nothing() {
    let mut s = board(OWNER);
    s.press(&format!("alt-{SECONDARY}-e"));
    assert_eq!(s.overlay(), Some(Overlay::ProjectSettings(uid(WEB))));
    assert!(s.shows("project-settings-sheet") && s.shows("icon-picker"));
    // Nothing changed: Save sends nothing.
    s.click("project-settings-save");
    assert_eq!(s.overlay(), None);
    assert!(s.sent().is_empty());
    // The name has the keys; the picker opens on Icon for a symbol, and a pick waits for Save.
    s.click("project-settings");
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("Web site");
    s.click("icon-star.fill");
    assert!(s.sent().is_empty(), "nothing is saved before Save");
    s.click("project-settings-save");
    assert_eq!(s.overlay(), None);
    let patch =
        ProjectPatch { name: Some("Web site".into()), icon: Some("star.fill".into()), ..ProjectPatch::default() };
    assert_eq!(s.sent(), vec![Op::UpdateProject { id: uid(WEB), patch }]);
    let p = s.shown().projects[&uid(WEB)].clone();
    assert_eq!((p.name.as_str(), p.icon.as_str()), ("Web site", "star.fill"));
    // Cancel (and Escape) keep nothing.
    s.click("project-settings");
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("Gone");
    s.click("project-settings-cancel");
    s.click("project-settings");
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("Gone too");
    s.press("escape");
    assert_eq!(s.overlay(), None);
    assert!(s.sent().is_empty());
    assert_eq!(s.shown().projects[&uid(WEB)].name, "Web site");
}

#[test]
fn project_settings_refuse_an_empty_name_and_a_key_that_is_not_one_or_is_taken() {
    let mut s = board(OWNER);
    s.click("project-settings");
    s.press(&format!("{SECONDARY}-a"));
    s.press("backspace");
    s.click("project-settings-save");
    assert_eq!(settings_error(&mut s).as_deref(), Some("A project needs a name."));
    assert!(s.shows("project-settings-error"));
    s.type_text("Website");
    s.click("project-key");
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("sec");
    s.click("project-settings-save");
    assert_eq!(settings_error(&mut s).as_deref(), Some("Another project already uses the key SEC."));
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("1web");
    s.press("enter");
    assert_eq!(
        settings_error(&mut s).as_deref(),
        Some("A project key is 1 to 5 letters or digits and starts with a letter.")
    );
    assert_eq!(s.overlay(), Some(Overlay::ProjectSettings(uid(WEB))), "the sheet stays, with what was typed");
    assert!(s.sent().is_empty());
    // Return saves a good one; work items show the new key at once.
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("site");
    s.press("enter");
    assert_eq!(s.overlay(), None);
    let patch = ProjectPatch { key: Some("SITE".into()), ..ProjectPatch::default() };
    assert_eq!(s.sent(), vec![Op::UpdateProject { id: uid(WEB), patch }]);
    assert_eq!(s.shown().projects[&uid(WEB)].key, "SITE");
}

#[test]
fn only_a_projects_managers_change_its_settings_icon_and_theme() {
    let mut m = board(MEMBER);
    assert!(!m.shows("project-settings"), "no Settings button for an editor");
    for keys in [format!("alt-{SECONDARY}-e"), format!("alt-{SECONDARY}-i"), format!("{SECONDARY}-shift-t")] {
        m.press(&keys);
        assert_eq!(m.overlay(), None, "{keys}");
    }
    m.click("project-icon");
    assert_eq!(m.overlay(), None, "the icon isn't a button for an editor");
    assert!(m.toasts().iter().all(|t| t == "Only the project's managers can change its settings."));
    assert_eq!(m.toasts().len(), 3);
    // Outside a project there's nothing to change.
    let mut s = open(OWNER, world(OWNER), View::Home);
    s.press(&format!("alt-{SECONDARY}-e"));
    assert_eq!(s.overlay(), None);
    assert_eq!(s.toasts(), vec!["Open a project first.".to_string()]);
    // Managers keep manage on an archived project (to unarchive it), and so its settings too.
    let mut snap = world(OWNER);
    snap.projects.get_mut(&uid(WEB)).unwrap().archived_at = Some(t0());
    let mut a = open(OWNER, snap, View::Project { id: uid(WEB), tab: Tab::Board });
    a.press(&format!("{SECONDARY}-shift-t"));
    assert_eq!(a.overlay(), Some(Overlay::Theme(uid(WEB))));
}

#[test]
fn change_icon_saves_each_pick_at_once_from_the_emoji_search_categories_and_trash() {
    let mut s = board(OWNER);
    s.click("project-icon");
    assert_eq!(s.overlay(), Some(Overlay::ProjectIcon(uid(WEB))));
    assert!(s.shows("icon-popover"));
    let (icon, popover) = (s.bounds("project-icon"), s.bounds("icon-popover"));
    assert!(popover.origin.y >= icon.origin.y + icon.size.height, "under the project's icon");
    let sent_icon = |s: &mut Screen| -> Vec<Option<String>> {
        s.sent()
            .into_iter()
            .map(|op| match op {
                Op::UpdateProject { patch, .. } => patch.icon,
                other => panic!("{other:?}"),
            })
            .collect()
    };
    s.click("icon-star.fill");
    assert_eq!(sent_icon(&mut s), vec![Some("star.fill".to_string())]);
    assert_eq!(s.overlay(), Some(Overlay::ProjectIcon(uid(WEB))), "it stays open for another pick");
    // Emoji: the search finds by name and takes the keys.
    s.click("icon-tab-emoji");
    assert!(s.shows("emoji-😀"), "smileys first");
    s.type_text("rocket");
    assert!(s.shows("emoji-🚀") && !s.shows("emoji-😀"));
    s.click("emoji-🚀");
    assert_eq!(sent_icon(&mut s), vec![Some("🚀".to_string())]);
    assert_eq!(s.shown().projects[&uid(WEB)].icon, "🚀");
    // A category clears the search and jumps to its first emoji.
    s.type_text(" zzz");
    assert!(s.shows("emoji-cat-flags") && !s.shows("emoji-🏁"));
    s.click("emoji-cat-flags");
    assert!(s.shows("emoji-🏁"));
    // Trash leaves no icon (a dot); a click outside closes it.
    s.click("icon-remove");
    assert_eq!(sent_icon(&mut s), vec![Some(String::new())]);
    s.click("scrim");
    assert_eq!(s.overlay(), None);
    // From the menu, on one of the project's other tabs, it opens there too.
    s.go_to(View::Project { id: uid(WEB), tab: Tab::Overview });
    s.press(&format!("alt-{SECONDARY}-i"));
    assert_eq!(s.overlay(), Some(Overlay::ProjectIcon(uid(WEB))));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Overview });
    assert!(s.shows("icon-popover"));
}

#[test]
fn the_theme_editor_shows_each_change_on_the_window_and_saves_once_when_it_closes() {
    let mut s = board(OWNER);
    // Opened and closed with no change: nothing is saved.
    s.press(&format!("{SECONDARY}-shift-t"));
    assert_eq!(s.overlay(), Some(Overlay::Theme(uid(WEB))));
    s.press("escape");
    assert_eq!(s.overlay(), None);
    assert!(s.sent().is_empty());
    s.press(&format!("{SECONDARY}-shift-t"));
    assert!(s.shows("theme-editor") && s.shows("scrim"));
    // No theme colors yet: one handle, in the project color.
    assert!(s.shows("theme-handle-0") && !s.shows("theme-handle-1"));
    s.click("theme-swatch-E5484D");
    let (id, theme) = preview(&mut s).expect("a preview");
    assert_eq!((id, theme.colors.clone()), (uid(WEB), vec!["#E5484D".to_string()]));
    assert_eq!(s.shown().projects[&uid(WEB)].theme, Theme::default(), "not saved while open");
    assert!(s.sent().is_empty());
    s.click("theme-add");
    assert!(s.shows("theme-handle-1"));
    s.click("theme-mode-dark");
    // The big handle turns the whole set: dragged to the left of the center, it is cyan.
    let (handle, field) = (s.bounds("theme-handle-0"), s.bounds("theme-field"));
    let radius = f32::from(field.size.width.min(field.size.height)) / 2. - 18.;
    let to = point(field.center().x - px(radius * 0.6), field.center().y);
    s.drag(handle.center(), to);
    let (_, theme) = preview(&mut s).unwrap();
    let first = Hsb::from_hex(&theme.colors[0]).unwrap();
    assert!((first.hue - 0.5).abs() < 0.01 && (first.saturation - 0.6).abs() < 0.02, "{first:?}");
    let second = Hsb::from_hex(&theme.colors[1]).unwrap();
    assert!((second.hue - (0.5 + 0.18)).abs() < 0.01, "the second turned with it: {second:?}");
    // Intensity: the wave's thumb to the far left is none; the dial's middle is half grain.
    let (thumb, slider) = (s.bounds("theme-intensity-thumb"), s.bounds("theme-intensity"));
    s.drag(thumb.center(), point(slider.origin.x - px(40.), thumb.center().y));
    assert_eq!(preview(&mut s).unwrap().1.intensity, 0);
    s.click("theme-grain");
    assert_eq!(preview(&mut s).unwrap().1.grain, 50);
    // A swatch turns the tint back on.
    s.click("theme-swatch-0090FF");
    assert_eq!(preview(&mut s).unwrap().1.intensity, 50);
    // A click outside closes it and saves the theme once.
    s.click("project-settings");
    assert_eq!(s.overlay(), None, "the click closed the editor, it didn't reach the button");
    let sent = s.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    let Op::UpdateProject { id, patch } = &sent[0] else { panic!("{sent:?}") };
    let saved = patch.theme.clone().expect("the theme");
    assert_eq!(*id, uid(WEB));
    assert_eq!(patch, &ProjectPatch { theme: Some(saved.clone()), ..ProjectPatch::default() });
    assert_eq!((saved.colors.len(), saved.colors[0].as_str(), saved.mode), (2, "#0090FF", ThemeMode::Dark));
    assert_eq!((saved.intensity, saved.grain), (50, 50));
    assert_eq!(preview(&mut s), None);
    assert_eq!(s.shown().projects[&uid(WEB)].theme, saved);
}

#[test]
fn edit_theme_in_project_settings_saves_the_sheet_then_opens_the_editor() {
    let mut s = board(OWNER);
    s.click("project-settings");
    s.press(&format!("{SECONDARY}-a"));
    s.type_text("Site");
    s.click("project-edit-theme");
    assert_eq!(s.overlay(), Some(Overlay::Theme(uid(WEB))));
    let patch = ProjectPatch { name: Some("Site".into()), ..ProjectPatch::default() };
    assert_eq!(s.sent(), vec![Op::UpdateProject { id: uid(WEB), patch }]);
    // Going elsewhere closes the editor (and would save it).
    s.press(&format!("{SECONDARY}-1"));
    assert_eq!(s.overlay(), None);
    assert_eq!(s.view(), View::Home);
}

#[test]
fn the_open_projects_theme_tints_the_sidebar_and_window_as_project_themes_says() {
    let mut s = board(OWNER);
    assert!(s.shows("theme-tint-sidebar") && s.shows("theme-tint-window"), "Sidebar and window, the default");
    s.go_to(View::Home);
    assert!(!s.shows("theme-tint-sidebar") && !s.shows("theme-tint-window"), "only a project's pages");
    for (themes, sidebar, window) in [(ProjectThemes::Sidebar, true, false), (ProjectThemes::Off, false, false)] {
        let mut settings = Settings::new();
        settings.project_themes = themes;
        let mut s =
            open_with_settings(OWNER, world(OWNER), View::Project { id: uid(WEB), tab: Tab::Board }, settings, None);
        assert_eq!((s.shows("theme-tint-sidebar"), s.shows("theme-tint-window")), (sidebar, window), "{themes:?}");
    }
}

#[test]
fn a_manager_archives_and_unarchives_the_project_at_the_end_of_members_and_access() {
    let mut s = open(OWNER, world(OWNER), View::Project { id: uid(WEB), tab: Tab::Access });
    s.click("project-archive");
    assert_eq!(s.sent(), vec![Op::ArchiveProject { id: uid(WEB) }]);
    assert!(s.shown().projects[&uid(WEB)].archived_at.is_some());
    s.click("project-archive");
    assert_eq!(s.sent(), vec![Op::UnarchiveProject { id: uid(WEB) }]);
    assert!(s.shown().projects[&uid(WEB)].archived_at.is_none());
    // Not in the header (as in the prototype), and not for an editor.
    s.go_to(View::Project { id: uid(WEB), tab: Tab::Board });
    assert!(!s.shows("project-archive"));
    let mut m = open(MEMBER, world(MEMBER), View::Project { id: uid(WEB), tab: Tab::Access });
    assert!(m.shows("access") && !m.shows("project-archive"));
}

// --- 6.5: Pinned, module pins, Manage Projects, Import ---

fn command_names(items: &[Item]) -> Vec<&'static str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Command(n) => Some(COMMANDS[*n].name),
            _ => None,
        })
        .collect()
}

/// `planned_world` with the person's pins: Header, the Launch module and Footer in WEB, and the
/// Secret plan (only the owner sees Secret).
fn pins_world(me: u128) -> Snapshot {
    let mut snap = planned_world(me);
    let pin = |n: u128, project: u128, item: u128, kind: PinKind, position: &str| PinRecord {
        id: uid(n),
        project_id: uid(project),
        kind,
        item_id: uid(item),
        position: position.into(),
    };
    for p in [
        pin(901, WEB, 11, PinKind::Task, "a"),
        pin(902, WEB, 601, PinKind::Module, "b"),
        pin(903, WEB, 12, PinKind::Task, "c"),
        pin(904, SECRET, 21, PinKind::Task, "a"),
    ] {
        if snap.projects.contains_key(&p.project_id) {
            snap.pins.insert(p.id, p);
        }
    }
    snap
}

/// `world` with a third project, Operations, open to all members.
fn three_projects(me: u128) -> Snapshot {
    let mut snap = world(me);
    let (id, ops) = project(300, "OPS", "Operations", Visibility::Open, "c");
    snap.projects.insert(id, ops);
    snap
}

#[test]
fn pinned_shows_each_projects_pins_under_it_and_unpin_removes_one() {
    let mut s = open(OWNER, pins_world(OWNER), View::Pinned);
    let (web, secret) = (s.bounds(&id("pinned-project", WEB)), s.bounds(&id("pinned-project", SECRET)));
    assert!(web.origin.y < secret.origin.y, "in the workspace's project order");
    let ys: Vec<_> = [901, 902, 903].iter().map(|n| s.bounds(&id("pin", *n)).origin.y).collect();
    assert!(ys.windows(2).all(|w| w[0] < w[1]), "each project's pins in their order");
    assert!(web.contains(&s.bounds(&id("pin", 903)).center()));
    assert!(secret.contains(&s.bounds(&id("pin", 904)).center()));
    s.click(&id("unpin", 902));
    assert_eq!(s.sent(), vec![Op::Unpin { pin_id: uid(902) }]);
    assert!(!s.shows(&id("pin", 902)));
    // A pinned work item opens its sheet; the project's name opens its board.
    s.click(&id("pinned-task", 11));
    assert_eq!(s.overlay(), Some(Overlay::Task(uid(11))));
    s.press("escape");
    s.click(&id("pinned-open", SECRET));
    assert_eq!(s.view(), View::Project { id: uid(SECRET), tab: Tab::Board });
    // Nothing pinned: the page says how to pin.
    let mut m = open(MEMBER, planned_world(MEMBER), View::Pinned);
    assert!(m.shows("pinned-empty"));
}

#[test]
fn a_pin_dragged_among_its_projects_pins_moves_there_and_nowhere_else() {
    let mut s = open(OWNER, pins_world(OWNER), View::Pinned);
    let (header, footer) = (s.bounds(&id("pin", 901)), s.bounds(&id("pin", 903)));
    // Footer onto Header's upper half: first.
    s.drag(footer.center(), header.origin + point(px(60.), px(4.)));
    assert_eq!(s.sent(), vec![Op::MovePin { pin_id: uid(903), after: None, before: Some(uid(901)) }]);
    assert!(s.bounds(&id("pin", 903)).origin.y < s.bounds(&id("pin", 901)).origin.y, "shown at once");
    // Header onto the lower half of the last one, the module: last, with the line below it.
    let (header, module) = (s.bounds(&id("pin", 901)), s.bounds(&id("pin", 902)));
    let to = module.bottom_left() + point(px(60.), px(-4.));
    s.drag_hold(header.center(), to);
    let line = s.bounds("drop-line");
    assert!(
        line.top() >= module.bottom() - px(1.) && line.bottom() <= module.bottom() + px(4.),
        "{line:?} below {module:?}"
    );
    s.release(to);
    assert!(!s.shows("drop-line"));
    assert_eq!(s.sent(), vec![Op::MovePin { pin_id: uid(901), after: Some(uid(902)), before: None }]);
    // Dropped where it already is, or on another project's pin: nothing moves, nothing opens.
    let (module, plan) = (s.bounds(&id("pin", 902)), s.bounds(&id("pin", 904)));
    s.drag(module.center(), module.center() + point(px(40.), px(2.)));
    s.drag(module.center(), plan.center());
    assert_eq!(s.sent(), vec![]);
    assert_eq!(s.overlay(), None);
    assert_eq!(s.view(), View::Pinned);
}

#[test]
fn modules_are_pinned_from_labels_and_modules_and_from_the_overview() {
    // Pins are each person's own: a viewer pins too.
    let mut s = open(VIEWER, planned_world(VIEWER), View::Project { id: uid(WEB), tab: Tab::LabelsAndModules });
    let pin = Op::Pin { project_id: uid(WEB), kind: PinKind::Module, item_id: uid(601) };
    s.click(&id("module-pin", 601));
    assert_eq!(s.sent(), vec![pin.clone()]);
    let pin_id = s.shown().pins.values().find(|p| p.item_id == uid(601)).map(|p| p.id).expect("pinned at once");
    s.click(&id("module-pin", 601));
    assert_eq!(s.sent(), vec![Op::Unpin { pin_id }]);
    s.go_to(View::Project { id: uid(WEB), tab: Tab::Overview });
    s.click(&id("overview-pin", 601));
    assert_eq!(s.sent(), vec![pin]);
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Overview }, "pinning doesn't open the board");
    // On Pinned, the module opens its project's board filtered by it.
    s.go_to(View::Pinned);
    s.click(&id("pinned-module", 601));
    assert_eq!(s.view(), View::Project { id: uid(WEB), tab: Tab::Board });
    let filter = s.ui.read_with(&s.cx, |ui, _| ui.filter(uid(WEB)));
    assert_eq!(filter.module, Some(uid(601)));
}

#[test]
fn manage_projects_reorders_them_by_drag_for_everyone_but_guests() {
    let mut s = open(MEMBER, three_projects(MEMBER), View::Home);
    s.press(&format!("alt-{SECONDARY}-p"));
    assert_eq!(s.overlay(), Some(Overlay::ManageProjects));
    let (web, ops) = (s.bounds(&id("manage-project", WEB)), s.bounds(&id("manage-project", 300)));
    // While dragging, a line shows where it lands: above Website.
    let to = web.origin + point(px(60.), px(4.));
    assert!(!s.shows("drop-line"));
    s.drag_hold(ops.center(), to);
    let line = s.bounds("drop-line");
    assert!(line.bottom() <= web.top() + px(1.) && line.top() >= web.top() - px(4.), "{line:?} above {web:?}");
    s.release(to);
    assert!(!s.shows("drop-line"), "gone once dropped");
    assert_eq!(s.sent(), vec![Op::MoveProject { id: uid(300), after: None, before: Some(uid(WEB)) }]);
    assert!(s.bounds(&id("manage-project", 300)).origin.y < s.bounds(&id("manage-project", WEB)).origin.y);
    assert!(s.bounds(&id("nav-project", 300)).origin.y < s.bounds(&id("nav-project", WEB)).origin.y, "sidebar too");
    // An editor neither archives nor deletes.
    assert!(!s.shows(&id("manage-archive", WEB)) && !s.shows(&id("manage-delete", WEB)));
    s.click("manage-done");
    assert_eq!(s.overlay(), None);
    let mut g = open(GUEST, three_projects(GUEST), View::Home);
    g.press(&format!("alt-{SECONDARY}-p"));
    assert_eq!(g.overlay(), None);
    assert_eq!(g.toasts(), vec!["Guests can't manage projects.".to_string()]);
}

#[test]
fn manage_projects_archives_restores_and_deletes_only_after_asking() {
    let mut s = open(OWNER, three_projects(OWNER), View::Home);
    s.press(&format!("alt-{SECONDARY}-p"));
    assert!(s.shows("manage-archived-empty"));
    s.click(&id("manage-archive", WEB));
    assert_eq!(s.sent(), vec![Op::ArchiveProject { id: uid(WEB) }]);
    // It waits under Archived, where it keeps its place: no dragging.
    assert!(s.bounds("manage-archived").contains(&s.bounds(&id("manage-project", WEB)).center()));
    let (web, ops) = (s.bounds(&id("manage-project", WEB)), s.bounds(&id("manage-project", 300)));
    s.drag(web.center(), ops.origin + point(px(60.), px(4.)));
    assert_eq!(s.sent(), vec![]);
    s.click(&id("manage-restore", WEB));
    assert_eq!(s.sent(), vec![Op::UnarchiveProject { id: uid(WEB) }]);
    // Delete asks first, and Cancel goes back to the list.
    s.click(&id("manage-delete", SECRET));
    assert_eq!(s.overlay(), Some(Overlay::DeleteProject { id: uid(SECRET), from_manage: true }));
    assert!(s.shows("delete-project-note"));
    s.click("delete-project-cancel");
    assert_eq!(s.overlay(), Some(Overlay::ManageProjects));
    assert_eq!(s.sent(), vec![]);
    s.click(&id("manage-delete", SECRET));
    s.click("delete-project-confirm");
    assert_eq!(s.sent(), vec![Op::DeleteProject { id: uid(SECRET) }]);
    assert_eq!(s.overlay(), Some(Overlay::ManageProjects));
    assert!(!s.shows(&id("manage-project", SECRET)) && !s.shown().projects.contains_key(&uid(SECRET)));
}

#[test]
fn the_project_menu_archives_restores_and_deletes_the_project_in_view() {
    let (archive, delete) = (format!("alt-{SECONDARY}-shift-a"), format!("alt-{SECONDARY}-shift-d"));
    let mut s = board(OWNER);
    s.press(&archive);
    assert_eq!(s.sent(), vec![Op::ArchiveProject { id: uid(WEB) }]);
    s.press(&archive);
    assert_eq!(s.sent(), vec![Op::UnarchiveProject { id: uid(WEB) }]);
    s.press(&delete);
    assert_eq!(s.overlay(), Some(Overlay::DeleteProject { id: uid(WEB), from_manage: false }));
    s.press("escape");
    assert_eq!(s.overlay(), None);
    s.press(&delete);
    s.click("delete-project-confirm");
    assert_eq!(s.sent(), vec![Op::DeleteProject { id: uid(WEB) }]);
    assert_eq!((s.overlay(), s.view()), (None, View::Home), "its page is gone");
    let mut m = board(MEMBER);
    m.press(&archive);
    m.press(&delete);
    assert_eq!((m.sent(), m.overlay()), (vec![], None));
    assert_eq!(m.toasts(), vec!["Only the project's managers can archive or delete it.".to_string(); 2]);
    // The command bar offers them to its managers; Manage Projects to all but guests; Import to
    // the owner and admins.
    let on_web = View::Project { id: uid(WEB), tab: Tab::Board };
    let owner = command_names(&palette::items(&world(OWNER), on_web, ""));
    for name in ["Archive or Restore Project", "Delete Project…", "Manage Projects…", "Import…"] {
        assert!(owner.contains(&name), "{name}");
    }
    let member = command_names(&palette::items(&world(MEMBER), on_web, ""));
    assert!(member.contains(&"Manage Projects…"));
    assert!(!member.contains(&"Delete Project…") && !member.contains(&"Import…"));
    assert!(command_names(&palette::items(&world(MEMBER), View::Home, "")).contains(&"Manage Projects…"));
    assert!(!command_names(&palette::items(&world(GUEST), on_web, "")).contains(&"Manage Projects…"));
}

/// An export file on disk, as the Open dialog would pick it.
fn export_on_disk(name: &str, text: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ob-import-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn pick(s: &mut Screen, path: Option<std::path::PathBuf>) {
    assert!(s.cx.did_prompt_for_paths(), "the Open dialog shows");
    s.cx.simulate_path_prompt_response(move |_| path.map(|p| vec![p]));
    // The window reads the file and draws what follows.
    s.act(|_, _, _| {});
}

fn import_call(s: &mut Screen) -> (ob_client::calls::CallId, Call) {
    let mut calls = s.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    calls.pop().unwrap()
}

#[test]
fn import_takes_a_file_asks_merge_or_replace_all_and_shows_what_came_in() {
    let file = json!({ "projects": [], "tasks": [] });
    let path = export_on_disk("OpenBoard Export.json", &file.to_string());
    let mut s = open(OWNER, world(OWNER), View::Home);
    s.press(&format!("{SECONDARY}-o"));
    pick(&mut s, Some(path.clone()));
    assert_eq!(s.overlay(), Some(Overlay::Import));
    assert!(s.shows("import-open") && s.shows("import-private"));
    s.click("import-private");
    s.click("import-merge");
    let (call, what) = import_call(&mut s);
    assert_eq!(what, Call::Import { mode: ImportMode::Merge, visibility: Visibility::Private, file: file.clone() });
    assert!(s.shows("import-working") && !s.shows("import-merge"));
    let summary = json!({ "projects": 2, "lanes": 8, "labels": 1, "modules": 1, "tasks": 5, "history": 9,
                          "pins": 0, "skipped_cycles": 1, "skipped_pins": 0, "renumbered": 0 });
    s.answer(call, summary);
    assert!(s.shows("import-summary"));
    s.click("import-done");
    assert_eq!(s.overlay(), None);

    // Replace All asks again, and Go Back returns to the choice.
    s.press(&format!("{SECONDARY}-o"));
    pick(&mut s, Some(path));
    s.click("import-replace");
    assert!(s.shows("import-replace-note") && !s.shows("import-merge"));
    s.click("import-replace-back");
    assert!(s.shows("import-merge"));
    s.click("import-replace");
    s.click("import-replace-confirm");
    let (call, what) = import_call(&mut s);
    assert_eq!(what, Call::Import { mode: ImportMode::Replace, visibility: Visibility::Open, file });
    // A refusal shows in the sheet, which stays.
    let refusal = ob_sdk::SdkError::from_status(
        422,
        &json!({ "error": { "code": "invalid", "message": "This isn't an OpenBoard export file." } }).to_string(),
    );
    s.receive(ob_client::store::Update::Answer { id: call, result: Err(refusal) });
    assert_eq!(s.overlay(), Some(Overlay::Import));
    assert!(s.shows("import-error") && s.shows("import-merge"));
    s.press("escape");
    assert_eq!(s.overlay(), None);
}

#[test]
fn import_is_for_the_owner_and_admins_and_wants_a_json_file() {
    let mut m = open(MEMBER, world(MEMBER), View::Home);
    m.press(&format!("{SECONDARY}-o"));
    assert!(!m.cx.did_prompt_for_paths());
    assert_eq!(m.toasts(), vec!["Only the workspace's owner and admins can import.".to_string()]);
    m.go_to(View::Settings);
    assert!(m.shows("settings") && !m.shows("settings-import"));
    let mut s = open(OWNER, world(OWNER), View::Settings);
    // A button of its own width, not a bar across the row.
    assert!(s.bounds("settings-import").size.width < px(140.), "{:?}", s.bounds("settings-import"));
    s.click("settings-import");
    pick(&mut s, Some(export_on_disk("notes.txt", "Buy milk")));
    assert_eq!(s.overlay(), None);
    assert_eq!(s.toasts(), vec!["“notes.txt” isn't an OpenBoard export file.".to_string()]);
    // Cancelling the Open dialog does nothing.
    s.click("settings-import");
    pick(&mut s, None);
    assert_eq!((s.overlay(), s.calls()), (None, vec![]));
}
