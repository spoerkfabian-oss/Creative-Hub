//! Drawing the settings page. Pure like `view`: returns what the user asked for.

use std::path::{Path, PathBuf};

use egui::{vec2, Align, Button, Layout, Sense, Stroke, StrokeKind, Ui, WidgetInfo};
use hub_core::backup::{list, Backup, Contents, Item, Kind, Part, Plan};
use hub_core::catalog::{app as app_info, AppId, HUB};
use hub_core::install::Env;
use hub_core::measure;
use hub_core::prefs::{Accent, CheckEvery, Choice, Prefs};

use crate::computer::Computer;
use crate::health_view::health_ui;
use crate::job::Stage;
use crate::language::tr;
use crate::look;
use crate::view::{job_ui, Action, AppCard, JobView};

/// Width of the list of sections.
const SECTIONS: f32 = 104.0;
/// Most of a row's width that its controls may take.
const CONTROLS: f32 = 236.0;
/// Size of a switch.
const SWITCH: egui::Vec2 = vec2(34.0, 18.0);

/// A section of the settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Whether everything is fine.
    Overview,
    /// The hub itself.
    General,
    /// Looking for builds and installing them.
    Updates,
    /// Colours, text and window buttons.
    Appearance,
    /// Backing up and bringing back.
    Backup,
    /// How much space things take.
    Storage,
    /// For problems.
    Advanced,
}

impl Page {
    const ALL: [Page; 7] = [
        Page::Overview,
        Page::General,
        Page::Updates,
        Page::Appearance,
        Page::Backup,
        Page::Storage,
        Page::Advanced,
    ];

    fn name(self) -> &'static str {
        match self {
            Page::Overview => "Overview",
            Page::General => "General",
            Page::Updates => "Updates",
            Page::Appearance => "Appearance",
            Page::Backup => "Backup",
            Page::Storage => "Storage",
            Page::Advanced => "Advanced",
        }
    }
}

/// How much space the apps and the hub's downloads take, in bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Space {
    /// Every installed app that has a folder of its own.
    pub apps: Vec<(AppId, u64)>,
    /// What is left of downloads, and what the apps wrote about problems.
    pub downloads: u64,
}

/// What there is to back up, and the backups made so far.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Backups {
    /// Where backups go (`None` = not chosen yet).
    pub folder: Option<PathBuf>,
    /// The user's own folders that are backed up too.
    pub extra: Vec<PathBuf>,
    /// What the next backup would hold.
    pub plan: Plan,
    /// The backups in the folder, newest first.
    pub found: Vec<Backup>,
    /// The time when this was looked up, in seconds since 1970.
    pub now: u64,
}

impl Backups {
    /// Looks it up; touches the disk.
    pub fn look(computer: &Computer) -> Self {
        let (folder, extra) = {
            let store = computer.store();
            let settings = store.settings();
            let folder = settings.backup_folder().map(Path::to_path_buf);
            (folder, settings.backup_extra().to_vec())
        };
        Backups {
            found: folder.as_deref().map(list).unwrap_or_default(),
            plan: computer.backup_plan(None),
            folder,
            extra,
            now: (computer.now)(),
        }
    }
}

/// The backup whose parts are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenBackup {
    /// Its file.
    pub file: PathBuf,
    /// What is in it, or why it cannot be read.
    pub contents: Result<Contents, String>,
}

/// The name of an app or the word for the user's own folders.
fn owner(app: Option<AppId>) -> &'static str {
    app.and_then(app_info).map_or("Own folder", |a| a.name)
}

/// `part` in words.
pub fn part_name(part: &Part) -> String {
    match part.kind {
        Kind::Settings(key) => format!("{} {key}", owner(part.app)),
        Kind::Project => part.name.clone(),
    }
}

/// How long ago `then` was, seen from `now`; both in seconds.
pub fn ago(now: u64, then: u64) -> String {
    let past = now.saturating_sub(then);
    let (count, unit) = match past {
        0..60 => return "Just now".to_owned(),
        60..3_600 => (past / 60, "minute"),
        3_600..86_400 => (past / 3_600, "hour"),
        _ => (past / 86_400, "day"),
    };
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{s} ago")
}

/// What the settings page shows.
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    /// The chosen section.
    pub page: Page,
    /// The user's choices.
    pub prefs: Prefs,
    /// The apps.
    pub cards: &'a [AppCard],
    /// This computer.
    pub env: &'a Env,
    /// Build of the running hub (`None` = built by hand).
    pub build: Option<u64>,
    /// How much space things take (`None` = still being counted).
    pub space: Option<&'a Space>,
    /// Something is being installed or removed.
    pub busy: bool,
    /// The running job.
    pub job: Option<JobView>,
    /// The backups (`None` = still being looked up).
    pub backups: Option<&'a Backups>,
    /// The backup whose parts are shown.
    pub open: Option<&'a OpenBackup>,
}

/// `bytes` for people.
pub fn size_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    match mb {
        _ if mb >= 1000.0 => format!("{:.1} GB", mb / 1000.0),
        _ if mb >= 10.0 => format!("{mb:.0} MB"),
        _ if mb >= 0.1 => format!("{mb:.1} MB"),
        _ => format!("{} KB", bytes.div_ceil(1000)),
    }
}

/// Draws the settings page; returns the actions the user triggered this frame.
pub fn settings_ui(ui: &mut Ui, shown: Shown<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(SECTIONS, ui.available_height()),
            Layout::top_down_justified(Align::Min),
            |ui| {
                for page in Page::ALL {
                    let button = Button::selectable(page == shown.page, tr(page.name()));
                    if ui.add(button).clicked() {
                        actions.push(Action::OpenSettings(page));
                    }
                }
            },
        );
        egui::ScrollArea::vertical()
            .id_salt(shown.page.name())
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    match shown.page {
                        Page::Overview => health_ui(ui, shown, &mut actions),
                        Page::General => general_ui(ui, shown, &mut actions),
                        Page::Updates => updates_ui(ui, shown, &mut actions),
                        Page::Appearance => appearance_ui(ui, shown, &mut actions),
                        Page::Backup => backup_ui(ui, shown, &mut actions),
                        Page::Storage => storage_ui(ui, shown, &mut actions),
                        Page::Advanced => advanced_ui(ui, shown, &mut actions),
                    }
                });
            });
    });
    actions
}

/// One setting: what it is and does on the left, its controls on the right. `add` places them
/// from right to left.
pub fn row(ui: &mut Ui, title: &str, text: &str, add: impl FnOnce(&mut Ui)) {
    plain_row(ui, &tr(title), &tr(text), add);
}

/// The same for names and paths, which are never translated.
pub fn plain_row(ui: &mut Ui, title: &str, text: &str, add: impl FnOnce(&mut Ui)) {
    look::area(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - CONTROLS).max(120.0);
            // As high as the controls, so that one line and several both start at the top.
            let size = vec2(width, ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.label(look::title(ui, title));
                if !text.is_empty() {
                    ui.weak(text);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), add);
        });
    });
}

/// A switch that is on or off; whether it was clicked. `name`: for the screen reader.
fn switch(ui: &mut Ui, on: bool, name: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(SWITCH, Sense::click());
    response.widget_info(|| WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    let visuals = ui.style().interact_selectable(&response, on);
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, visuals.bg_fill);
    let mut knob = rect.shrink(4.0);
    knob.set_width(knob.height());
    if on {
        knob = knob.translate(vec2(rect.width() - 8.0 - knob.width(), 0.0));
    }
    painter.rect_filled(knob, 0.0, visuals.fg_stroke.color);
    if response.has_focus() {
        painter.rect_stroke(rect, 0.0, visuals.fg_stroke, StrokeKind::Outside);
    }
    response.clicked()
}

/// A setting that is on or off.
fn switch_row(ui: &mut Ui, title: &str, text: &str, on: bool) -> bool {
    let mut clicked = false;
    row(ui, title, text, |ui| clicked = switch(ui, on, &tr(title)));
    clicked
}

/// Buttons side by side, one of them chosen; the one that was clicked.
fn segments<C: Choice>(ui: &mut Ui, chosen: C) -> Option<C> {
    let mut clicked = None;
    // The row is filled from the right.
    for choice in C::ALL.iter().rev() {
        let button = Button::selectable(*choice == chosen, tr(choice.label()));
        if ui.add(button.frame_when_inactive(true)).clicked() {
            clicked = Some(*choice);
        }
    }
    clicked
}

/// A setting with a button.
fn button_row(ui: &mut Ui, title: &str, text: &str, enabled: bool, button: &str) -> bool {
    plain_button_row(ui, &tr(title), &tr(text), enabled, button)
}

/// The same for names and paths; only the `button` is translated.
fn plain_button_row(ui: &mut Ui, title: &str, text: &str, enabled: bool, button: &str) -> bool {
    let mut clicked = false;
    plain_row(ui, title, text, |ui| {
        clicked = ui.add_enabled(enabled, Button::new(tr(button))).clicked();
    });
    clicked
}

fn general_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let prefs = shown.prefs;
    row(ui, "Language", "The apps have their own", |ui| {
        if let Some(language) = segments(ui, prefs.language) {
            actions.push(Action::SetPrefs(Prefs { language, ..prefs }));
        }
    });
    let build = shown
        .build
        .map_or("Built by hand".to_owned(), |b| format!("Build {b}"));
    if button_row(ui, "Creative Hub", &build, true, "All versions") {
        actions.push(Action::ShowVersions(HUB.id));
    }
    let text = "A small book about the hub and every app";
    if button_row(ui, "Guide", text, true, "Read") {
        actions.push(Action::OpenGuide(0));
    }
    heading(ui, "When the window is closed:");
    let text = "When you close the window, a symbol stays beside the clock and goes on looking \
                for new builds";
    if switch_row(ui, "Go on without a window", text, prefs.background) {
        actions.push(Action::SetPrefs(Prefs {
            background: !prefs.background,
            ..prefs
        }));
    }
    let text = "Without a window, only the symbol beside the clock";
    if switch_row(ui, "Start with the computer", text, prefs.autostart) {
        actions.push(Action::SetPrefs(Prefs {
            autostart: !prefs.autostart,
            ..prefs
        }));
    }
    heading(ui, "The list of apps:");
    let text = "Lists also the apps that you can still install";
    if switch_row(ui, "Show available apps", text, prefs.available) {
        actions.push(Action::SetPrefs(Prefs {
            available: !prefs.available,
            ..prefs
        }));
    }
}

fn updates_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let prefs = shown.prefs;
    let text = "While the hub is open; it always looks when it starts";
    row(ui, "Look for new builds", text, |ui| {
        ui.menu_button(tr(&format!("{}…", prefs.check.label())), |ui| {
            for check in CheckEvery::ALL {
                let button = Button::selectable(*check == prefs.check, tr(check.label()));
                if ui.add(button).clicked() {
                    actions.push(Action::SetPrefs(Prefs {
                        check: *check,
                        ..prefs
                    }));
                }
            }
        });
    });
    let text = "When you do not have the hub in front";
    if switch_row(ui, "Messages on the desktop", text, prefs.messages) {
        actions.push(Action::SetPrefs(Prefs {
            messages: !prefs.messages,
            ..prefs
        }));
    }
    heading(ui, "Update without a click:");
    let mut none = true;
    for card in shown.cards.iter().filter(|c| c.auto || c.can_go_back()) {
        none = false;
        if switch_row(ui, card.info.name, "", card.auto) {
            actions.push(Action::ChangeAuto(card.info.id));
        }
    }
    if none {
        ui.weak(tr("No installed app can be updated by itself"));
    }
}

fn appearance_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let prefs = shown.prefs;
    row(ui, "Look", "", |ui| {
        if let Some(mode) = segments(ui, prefs.mode) {
            actions.push(Action::SetPrefs(Prefs { mode, ..prefs }));
        }
    });
    row(ui, "Apps", "", |ui| {
        if let Some(layout) = segments(ui, prefs.layout) {
            actions.push(Action::SetPrefs(Prefs { layout, ..prefs }));
        }
    });
    heading(ui, "Colour and text:");
    let text = "For main buttons, chosen things and progress";
    row(ui, "Colour", text, |ui| {
        for accent in Accent::ALL.iter().rev() {
            if color_ui(ui, *accent, *accent == prefs.accent) {
                actions.push(Action::SetPrefs(Prefs {
                    accent: *accent,
                    ..prefs
                }));
            }
        }
    });
    row(ui, "Text size", "", |ui| {
        if let Some(text) = segments(ui, prefs.text) {
            actions.push(Action::SetPrefs(Prefs { text, ..prefs }));
        }
    });
    heading(ui, "The window:");
    let text = "Instead of the hub's own window buttons";
    if switch_row(ui, "System title bar", text, prefs.system_frame) {
        actions.push(Action::SetPrefs(Prefs {
            system_frame: !prefs.system_frame,
            ..prefs
        }));
    }
}

/// A square in the colour of `accent`; whether it was clicked.
fn color_ui(ui: &mut Ui, accent: Accent, chosen: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let name = tr(accent.label());
    response.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, chosen, &name));
    let painter = ui.painter();
    painter.rect_filled(rect.shrink(3.0), 0.0, look::sample(accent));
    if chosen || response.hovered() || response.has_focus() {
        let color = if chosen {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        painter.rect_stroke(rect, 0.0, Stroke::new(1.5, color), StrokeKind::Inside);
    }
    response.on_hover_text(name).clicked()
}

/// How far the hub is with a backup or a zip file, if `job` is one.
pub fn own_job_ui(ui: &mut Ui, job: Option<JobView>, actions: &mut Vec<Action>) {
    let own =
        |job: &JobView| job.id == HUB.id && matches!(job.stage, Stage::Saving | Stage::Restoring);
    if let Some(job) = job.filter(own) {
        look::area(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                job_ui(ui, job, actions);
                ui.add_space(ui.available_width());
            });
        });
        ui.add_space(8.0);
    }
}

fn backup_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let Some(backups) = shown.backups else {
        ui.weak(tr("Looking…"));
        return;
    };
    own_job_ui(ui, shown.job, actions);
    if let Some(open) = shown.open {
        parts_ui(ui, open, shown, actions);
        return;
    }
    let prefs = shown.prefs;
    let ready = backups.folder.is_some();
    let text = "Settings of all apps, the projects they opened last, and your own folders. \
                Not the apps themselves.";
    row(ui, "Back up everything", text, |ui| {
        let enabled = ready && !shown.busy && !backups.plan.items.is_empty();
        if look::main_button(ui, enabled, "Back up now").clicked() {
            actions.push(Action::BackUp);
        }
    });
    let text = match &backups.folder {
        Some(folder) => folder.display().to_string(),
        None => "Choose one first, best on another drive".to_owned(),
    };
    row(ui, "Folder for backups", &text, |ui| {
        let choose = Button::new(tr("Choose…"));
        if ui.add_enabled(!shown.busy, choose).clicked() {
            actions.push(Action::ChooseBackupFolder);
        }
        if ready && ui.button(tr("Open")).clicked() {
            actions.push(Action::OpenBackupFolder);
        }
    });
    let text = "Only that app, into the same folder";
    if switch_row(
        ui,
        "Back up an app before its update",
        text,
        prefs.save_first,
    ) {
        actions.push(Action::SetPrefs(Prefs {
            save_first: !prefs.save_first,
            ..prefs
        }));
    }
    row(ui, "Backups to keep", "Older ones are deleted", |ui| {
        if let Some(keep) = segments(ui, prefs.keep) {
            actions.push(Action::SetPrefs(Prefs { keep, ..prefs }));
        }
    });
    heading(ui, "Backups:");
    if backups.found.is_empty() {
        ui.weak(tr("None yet"));
    }
    for backup in &backups.found {
        let what = backup.app.map_or("Everything", |app| owner(Some(app)));
        let text = format!("{}, {}", tr(what), size_text(backup.size));
        if button_row(ui, &ago(backups.now, backup.created), &text, true, "Show…") {
            actions.push(Action::ShowBackup(backup.file.clone()));
        }
    }
    heading(ui, "What goes into the next one:");
    for item in &backups.plan.items {
        let Kind::Project = item.kind else {
            continue;
        };
        let path = item.root.display().to_string();
        let own = item.app.is_none();
        let title = format!("{}: {}", tr(owner(item.app)), item.name);
        plain_row(ui, &title, &path, |ui| {
            if own && ui.button(tr("Leave out")).clicked() {
                actions.push(Action::ForgetBackupFolder(item.root.clone()));
            }
        });
    }
    // Own folders that are gone, or lie in another one, are not in the plan.
    for folder in &backups.extra {
        let planned = |i: &Item| i.app.is_none() && i.root == *folder;
        if !backups.plan.items.iter().any(planned) {
            let path = folder.display().to_string();
            let text = if backups.plan.missing.contains(&path) {
                "Cannot be backed up: it is gone, or it is your whole home folder"
            } else {
                "Already in another folder of this list"
            };
            if plain_button_row(ui, &path, &tr(text), true, "Leave out") {
                actions.push(Action::ForgetBackupFolder(folder.clone()));
            }
        }
    }
    let text = "For sounds, presets and anything else that no app remembers";
    if button_row(ui, "Your own folders", text, true, "Add…") {
        actions.push(Action::AddBackupFolder);
    }
}

/// A line and a small heading between groups of rows.
pub fn heading(ui: &mut Ui, text: &str) {
    // The first group needs no line.
    if ui.min_rect().height() > 1.0 {
        ui.add_space(10.0);
        ui.separator();
    }
    ui.add_space(4.0);
    ui.weak(tr(text));
    ui.add_space(4.0);
}

/// What is in a backup, to bring it back.
fn parts_ui(ui: &mut Ui, open: &OpenBackup, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let busy = shown.busy;
    let name = open.file.file_name().unwrap_or_default().to_string_lossy();
    if plain_button_row(ui, &tr("Backup"), &name, true, "All backups") {
        actions.push(Action::CloseBackup);
    }
    let contents = match &open.contents {
        Ok(contents) => contents,
        Err(e) => {
            ui.label(tr(e));
            return;
        }
    };
    let text = "Nothing is overwritten: projects that are still there get a copy beside them, \
                replaced settings are kept in a folder \"before restore\".";
    if button_row(ui, "Bring everything back", text, !busy, "Bring all back") {
        actions.push(Action::BringBack(None));
    }
    let missing = shown.cards.iter().filter(|c| c.can_install(shown.env));
    let missing = missing.filter(|c| contents.apps.contains(&c.info.id));
    let missing: Vec<_> = missing.map(|c| c.info.name).collect();
    if !missing.is_empty() {
        let text = format!("Not on this computer yet: {}", missing.join(", "));
        if button_row(ui, "Its apps", &text, !busy, "Install") {
            actions.push(Action::InstallFromBackup);
        }
    }
    heading(ui, "In this backup:");
    for part in &contents.parts {
        let (name, text) = match part.kind {
            Kind::Settings(_) => (tr(&part_name(part)), String::new()),
            // The user gave it its name.
            Kind::Project => (part_name(part), tr(owner(part.app))),
        };
        if plain_button_row(ui, &name, &text, !busy, "Bring back") {
            actions.push(Action::BringBack(Some(part.folder.clone())));
        }
    }
}

fn storage_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let Some(space) = shown.space else {
        ui.weak(tr("Counting…"));
        return;
    };
    let text = "Left over from downloads, and what the apps wrote about problems";
    row(ui, "The hub's own files", text, |ui| {
        let enabled = space.downloads > 0 && !shown.busy;
        if ui.add_enabled(enabled, Button::new(tr("Delete"))).clicked() {
            actions.push(Action::DeleteDownloads);
        }
        ui.label(size_text(space.downloads));
    });
    heading(ui, "The apps, without your own files:");
    for card in shown.cards {
        let size = space.apps.iter().find(|(id, _)| *id == card.info.id);
        if let Some((_, size)) = size {
            row(ui, card.info.name, "", |ui| {
                ui.label(size_text(*size));
            });
        }
    }
}

fn advanced_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let prefs = shown.prefs;
    let text = "While you use Creative Hub, Timesaver watches how smoothly your open apps run. \
                Creative Hub sends nothing itself.";
    if switch_row(ui, "Measure in the background", text, prefs.measure) {
        actions.push(Action::SetPrefs(Prefs {
            measure: !prefs.measure,
            ..prefs
        }));
    }
    let timesaver = shown.cards.iter().find(|c| c.info.id == AppId::Timesaver);
    let installed = timesaver.and_then(|c| c.installed.as_ref());
    let platform = shown.env.platform;
    let able = installed.is_none_or(|i| measure::program(i, platform).is_some());
    let text = match able {
        true => "A short summary, to paste into the chat with Claude".to_owned(),
        false => format!("Needs Timesaver build {} or newer", measure::SINCE),
    };
    row(ui, "Measurements", &text, |ui| {
        for (button, action) in [
            ("Open measurements", Action::OpenMeasurements),
            ("Copy measurements", Action::CopyMeasurements),
        ] {
            if ui.add_enabled(able, Button::new(tr(button))).clicked() {
                actions.push(action);
            }
        }
    });
    heading(ui, "If something does not work:");
    let text = "System, the hub's build and the build of every app, to paste into the chat with \
                Claude. The hub sends nothing itself.";
    if button_row(ui, "State of the hub", text, true, "Copy") {
        actions.push(Action::CopyOverview);
    }
    let text = "Your apps, folders and automatic updates stay as they are";
    if button_row(ui, "Choices on these pages", text, true, "Set back") {
        actions.push(Action::SetPrefs(Prefs::default()));
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use hub_core::install::Installed;
    use hub_core::prefs::{Mode, TextSize};

    use super::*;
    use crate::view::tests::{env, portable, release, APP};

    /// Opens `page` and clicks `clicks` one after the other.
    fn run(page: Page, clicks: &[&str]) -> Vec<Action> {
        run_with(page, Backups::default(), None, clicks)
    }

    /// The same with these backups.
    fn run_with(
        page: Page,
        backups: Backups,
        open: Option<OpenBackup>,
        clicks: &[&str],
    ) -> Vec<Action> {
        let mut card = AppCard::checking(&APP);
        card.installed = Some(portable(Some(41)));
        // This one is not installed yet.
        let mut other = AppCard::checking(&APP);
        other.installed = Some(Installed::NotInstalled);
        other.latest = Some(Ok(release(Some(42), None)));
        let cards = vec![card, other];
        let env = env();
        let space = Space {
            apps: vec![(APP.id, 250_000_000)],
            downloads: 1_500_000,
        };
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                let shown = Shown {
                    page,
                    prefs: Prefs::default(),
                    cards: &cards,
                    env: &env,
                    build: Some(12),
                    space: Some(&space),
                    busy: false,
                    job: None,
                    backups: Some(&backups),
                    open: open.as_ref(),
                };
                actions.extend(settings_ui(ui, shown));
            },
            Vec::new(),
        );
        // Long paths take several lines, and only what is seen can be clicked.
        harness.set_size(vec2(800.0, 3000.0));
        harness.run();
        for click in clicks {
            // A switch has the same name as the text beside it, which comes first.
            harness.get_all_by_label(click).last().unwrap().click();
            harness.run();
        }
        harness.state().clone()
    }

    #[test]
    fn every_setting_can_be_changed() {
        let old = Prefs::default();
        for (page, click, new) in [
            (
                Page::General,
                "Show available apps",
                Prefs {
                    available: false,
                    ..old
                },
            ),
            (
                Page::Updates,
                "Messages on the desktop",
                Prefs {
                    messages: false,
                    ..old
                },
            ),
            (
                Page::Appearance,
                "Like the system",
                Prefs {
                    mode: Mode::System,
                    ..old
                },
            ),
            (
                Page::Appearance,
                "Orange",
                Prefs {
                    accent: Accent::Orange,
                    ..old
                },
            ),
            (
                Page::Appearance,
                "Large",
                Prefs {
                    text: TextSize::Large,
                    ..old
                },
            ),
            (Page::Advanced, "Set back", old),
        ] {
            assert_eq!(run(page, &[click]), [Action::SetPrefs(new)], "{click}");
        }
    }

    #[test]
    fn the_time_between_two_looks_is_chosen_from_a_list() {
        let new = Prefs {
            check: CheckEvery::Day,
            ..Prefs::default()
        };
        let clicks = ["Every 6 hours…", "Once a day"];
        assert_eq!(run(Page::Updates, &clicks), [Action::SetPrefs(new)]);
    }

    #[test]
    fn sections_and_buttons_work() {
        for (page, click, action) in [
            (
                Page::General,
                "Storage",
                Action::OpenSettings(Page::Storage),
            ),
            (Page::General, "All versions", Action::ShowVersions(HUB.id)),
            (Page::Updates, APP.name, Action::ChangeAuto(APP.id)),
            (Page::Storage, "Delete", Action::DeleteDownloads),
            (Page::Advanced, "Copy", Action::CopyOverview),
            (
                Page::Advanced,
                "Copy measurements",
                Action::CopyMeasurements,
            ),
            (
                Page::Advanced,
                "Open measurements",
                Action::OpenMeasurements,
            ),
        ] {
            assert_eq!(run(page, &[click]), [action], "{click}");
        }
    }

    #[test]
    fn backups_are_made_shown_and_brought_back() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("demo");
        let env = crate::demo::prepare(&root).unwrap();
        let folder = root.join("Backups");
        let samples = root.join("Home").join("Samples");
        let gone = root.join("gone");
        let work = Some(root.join("work"));
        let computer = Computer::new(env, work, root.join("settings.json"))
            .with_user(crate::demo::user_dirs(&root), || 1_000_000_000);
        let none = Backups::look(&computer);
        // Without a folder "Back up now" does nothing.
        assert!(run_with(Page::Backup, none.clone(), None, &["Back up now"]).is_empty());
        let choose = run_with(Page::Backup, none, None, &["Choose…"]);
        assert_eq!(choose, [Action::ChooseBackupFolder]);
        let change = computer.store().change(|s| {
            s.set_backup_folder(folder.clone());
            s.add_backup_extra(samples.clone());
            s.add_backup_extra(gone.clone());
        });
        change.unwrap();
        let made = computer
            .back_up(None, &crate::job::Progress::default())
            .unwrap();
        assert_eq!(made.left_out, [gone.display().to_string()]);

        let look = || Backups::look(&computer);
        for (click, action) in [
            ("Back up now", Action::BackUp),
            ("Open", Action::OpenBackupFolder),
            ("Show…", Action::ShowBackup(made.file.clone())),
            ("Add…", Action::AddBackupFolder),
            // The last such button belongs to the folder that is gone.
            ("Leave out", Action::ForgetBackupFolder(gone.clone())),
        ] {
            assert_eq!(run_with(Page::Backup, look(), None, &[click]), [action]);
        }
        let open = |contents| OpenBackup {
            file: made.file.clone(),
            contents,
        };
        let contents = hub_core::backup::contents(&made.file).unwrap();
        assert!(contents.apps.contains(&APP.id));
        let last = contents.parts.last().unwrap().folder.clone();
        for (click, action) in [
            ("Bring all back", Action::BringBack(None)),
            ("Bring back", Action::BringBack(Some(last))),
            ("All backups", Action::CloseBackup),
            ("Install", Action::InstallFromBackup),
        ] {
            let open = Some(open(Ok(contents.clone())));
            assert_eq!(run_with(Page::Backup, look(), open, &[click]), [action]);
        }
        let damaged = Some(open(Err("damaged".to_owned())));
        assert!(run_with(Page::Backup, look(), damaged, &["damaged"]).is_empty());

        // A project keeps its name, also if the window has a text like it.
        let mut contents = contents;
        contents.parts.last_mut().unwrap().name = "Start".to_owned();
        crate::language::show_in(hub_core::prefs::Language::German);
        let open = Some(open(Ok(contents)));
        let clicks = ["Start", "Alle Sicherungen"];
        let closed = run_with(Page::Backup, look(), open, &clicks);
        assert_eq!(closed, [Action::CloseBackup]);
    }

    #[test]
    fn times_are_readable() {
        for (past, text) in [
            (3, "Just now"),
            (60, "1 minute ago"),
            (7_200, "2 hours ago"),
            (86_400 * 40, "40 days ago"),
        ] {
            assert_eq!(ago(1_000_000_000, 1_000_000_000 - past), text);
        }
        assert_eq!(ago(5, 9), "Just now", "the clock was set back");
    }

    #[test]
    fn sizes_are_readable() {
        for (bytes, text) in [
            (0, "0 KB"),
            (1_200, "2 KB"),
            (1_500_000, "1.5 MB"),
            (250_000_000, "250 MB"),
            (3_210_000_000, "3.2 GB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
    }
}
