//! M6's project screens, driven like a person would: the Overview tab, Project Settings with the
//! icon picker, the theme editor, and the project's look on the window.
mod common;

use chrono::Duration;
use common::screen::*;
use gpui_kit::{point, px};
use ob_app::state::nav::{Tab, View};
use ob_app::state::overlay::Overlay;
use ob_app::state::settings::{ProjectThemes, Settings};
use ob_app::views::theme_editor::Hsb;
use ob_client::fixtures::*;
use ob_client::ops::{Op, ProjectPatch};
use ob_client::query::Filter;
use ob_shared::model::ThemeMode;
use ob_shared::records::{LabelRecord, ModuleRecord, Snapshot, Theme};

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
