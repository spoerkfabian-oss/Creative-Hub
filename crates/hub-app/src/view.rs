//! Drawing the app cards. Pure: returns what the user asked for, changes nothing.

use std::path::{Path, PathBuf};

use hub_core::catalog::{AppId, AppInfo};
use hub_core::install::{Env, InstallKind, Installed};
use hub_core::prefs::{Language, Layout, Prefs};
use hub_core::projects::Project;
use hub_core::release::{Asset, Release};
use hub_core::source::FetchError;
use hub_core::status::{compare, pick_asset, Status};
use hub_core::ungine;

use crate::icons;
use crate::job::{JobError, Stage};
use crate::language::{shown, tr};
use crate::look;
use crate::settings_view::{size_text, Page};
use crate::window_bar;

/// The button for what is needed less often.
const MORE: &str = "•••";

/// Height of the window's top row.
pub const TOP_ROW: f32 = 34.0;

/// Widths of the top row from which it has room for the guide's button, and for the hub's name
/// too, in this language.
fn wide(language: Language) -> (f32, f32) {
    match language {
        Language::English => (560.0, 560.0),
        Language::German => (480.0, 600.0),
    }
}

/// Width and height of an app's icon.
const ICON_SIZE: f32 = 44.0;

/// Smallest width of a tile, its height, and the space between tiles.
const TILE: egui::Vec2 = egui::vec2(214.0, 184.0);
const TILE_GAP: f32 = 6.0;

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Check all apps again.
    Refresh,
    /// Start the app.
    Start(AppId),
    /// Install the app.
    Install(AppId),
    /// Update the app.
    Update(AppId),
    /// Update the app and allow the hub to replace the files in its chosen folder.
    ConfirmUpdate(AppId),
    /// Ask whether to remove the app.
    Remove(AppId),
    /// Remove the app.
    ConfirmRemove(AppId),
    /// The answer to the card's question is no.
    Decline(AppId),
    /// Stop the download of the app, or take it out of the waiting updates.
    Cancel(AppId),
    /// Choose by hand the folder the app is installed in.
    Locate(AppId),
    /// Open the app's install folder.
    OpenFolder(AppId),
    /// Show the older builds of the app that can be installed.
    ShowOlder(AppId),
    /// Install this older build of the app.
    InstallOlder(AppId, u64),
    /// Show all versions of the app on GitHub.
    ShowVersions(AppId),
    /// Show the report of a problem with the app.
    ShowReport(AppId),
    /// Copy that report.
    CopyReport(AppId),
    /// Change whether the app is updated without a click.
    ChangeAuto(AppId),
    /// Let the user choose several apps to install.
    ChooseApps,
    /// Choose the app, or not any more.
    Choose(AppId),
    /// Install the chosen apps.
    InstallChosen,
    /// Choose no apps after all.
    StopChoosing,
    /// Update every app that has an update.
    UpdateAll,
    /// Show this section of the settings page.
    OpenSettings(Page),
    /// Show the projects of all apps.
    OpenProjects,
    /// Show this chapter of the guide.
    OpenGuide(usize),
    /// Go back to the apps.
    GoBack,
    /// Open this project in its app.
    OpenProject(Project),
    /// Pack this project into a zip file.
    PackProject(Project),
    /// Open everything in the collection with this name.
    OpenCollection(String),
    /// Make an empty collection with this name.
    NewCollection(String),
    /// Remove the collection with this name, not its projects.
    RemoveCollection(String),
    /// Put the project into the collection with this name, or take it out.
    ChangeCollection(String, Project),
    /// These are the user's choices now.
    SetPrefs(Prefs),
    /// Delete what is left of downloads.
    DeleteDownloads,
    /// Choose the folder for backups.
    ChooseBackupFolder,
    /// Show the folder with the backups.
    OpenBackupFolder,
    /// Choose one more folder to back up.
    AddBackupFolder,
    /// Back up this folder no longer.
    ForgetBackupFolder(PathBuf),
    /// Back up everything now.
    BackUp,
    /// Show what is in this backup.
    ShowBackup(PathBuf),
    /// Show the list of backups again.
    CloseBackup,
    /// Bring back the part with this folder of the backup that is shown (`None` = all).
    BringBack(Option<String>),
    /// Install the apps of the backup that is shown.
    InstallFromBackup,
    /// Copy the state of the hub and all apps.
    CopyOverview,
    /// Copy the summary of what Timesaver measured.
    CopyMeasurements,
    /// Open the folder with everything that Timesaver measured.
    OpenMeasurements,
    /// Start Ungine with its terrain window in front.
    OpenTerrain,
}

/// What the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The apps.
    Apps,
    /// The projects of all apps.
    Projects,
    /// This chapter of the guide, counted from 0.
    Guide(usize),
    /// This section of the settings page.
    Settings(Page),
}

/// What a card asks before anything happens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// Whether the files in the chosen folder may be replaced.
    Replace,
    /// Whether the app is to be removed.
    Remove,
    /// Which older build is to be installed.
    Older,
    /// Whether the report of a problem is to be copied.
    Report,
}

/// One card's data.
#[derive(Debug, Clone)]
pub struct AppCard {
    /// The app.
    pub info: &'static AppInfo,
    /// Local status (`None` = still looking).
    pub installed: Option<Installed>,
    /// Newest release (`None` = still checking).
    pub latest: Option<Result<Release, FetchError>>,
    /// What went wrong last (or "Cancelled").
    pub message: Option<String>,
    /// What the card asks right now.
    pub asking: Option<Question>,
    /// All builds that are still offered, newest first (`None` = not asked for yet).
    pub builds: Option<Vec<Release>>,
    /// The build the user does not want, because they went back to an older one.
    pub skipped: Option<u64>,
    /// The program that has to be closed before the hub can install; it waits for that.
    pub closing: Option<String>,
    /// The report of a problem (`None` = still being put together).
    pub report: Option<String>,
    /// The app is updated without a click.
    pub auto: bool,
}

/// The running install, update or removal; there is at most one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobView {
    /// Which app.
    pub id: AppId,
    /// What it is doing.
    pub stage: Stage,
    /// Bytes that have arrived, and all bytes (0 = unknown).
    pub bytes: (u64, u64),
    /// The system asks the user for permission.
    pub prompt: bool,
}

impl AppCard {
    /// A card that is still looking and checking.
    pub fn checking(info: &'static AppInfo) -> Self {
        AppCard {
            info,
            installed: None,
            latest: None,
            message: None,
            asking: None,
            builds: None,
            skipped: None,
            closing: None,
            report: None,
            auto: false,
        }
    }

    /// Whether the user can go back to an older build: where updates need no question.
    pub fn can_go_back(&self) -> bool {
        let managed = match &self.installed {
            Some(Installed::Installed { kind, .. }) => {
                !matches!(kind, InstallKind::Unmanaged | InstallKind::ChosenFolder)
            }
            _ => false,
        };
        managed && self.info.verified
    }

    /// The builds that are older than the installed one and fit this computer. While the
    /// installed build is unknown, those older than the newest.
    pub fn older_builds(&self, env: &Env) -> Vec<&Release> {
        let Some(installed) = &self.installed else {
            return Vec::new();
        };
        let known = match installed {
            Installed::Installed { build, .. } => *build,
            Installed::NotInstalled => None,
        };
        let newest = || self.release().and_then(|r| r.version.build);
        let limit = known.or_else(newest);
        let all = self.builds.iter().flatten();
        all.filter(|r| r.version.build < limit)
            .filter(|r| pick_asset(self.info, installed, env, r).is_some())
            .collect()
    }

    /// Whether the hub can remove the app: only what a setup or a package manager installed.
    /// A folder without an uninstaller may hold the user's own files.
    pub fn can_remove(&self) -> bool {
        matches!(
            self.installed,
            Some(Installed::Installed {
                kind: InstallKind::Setup | InstallKind::LinuxPackage(_),
                ..
            })
        )
    }

    /// The newest release, once it is known.
    fn release(&self) -> Option<&Release> {
        self.latest.as_ref().and_then(|r| r.as_ref().ok())
    }

    /// The release file that fits this install and computer; only of apps whose facts were
    /// checked.
    fn fitting_asset(&self, env: &Env) -> Option<&Asset> {
        pick_asset(self.info, self.installed.as_ref()?, env, self.release()?)
            .filter(|_| self.info.verified)
    }

    /// Whether the newest release replaces the installed one: a newer build, or an installed
    /// build that is unknown. A release without a build number (`v<semver>` only) never does.
    fn wants_update(&self) -> bool {
        matches!(
            self.status(),
            Some(Status::UpdateAvailable | Status::BuildUnknown)
        )
    }

    /// The installed build, if it is known.
    fn build(&self) -> Option<u64> {
        match self.installed {
            Some(Installed::Installed { build, .. }) => build,
            _ => None,
        }
    }

    /// The comparison of installed and newest build, once both are known (`None` while
    /// checking, when not installed, or when the newest release has no build number).
    pub(crate) fn status(&self) -> Option<Status> {
        let installed = self.installed.as_ref()?;
        let build = self.release()?.version.build?;
        match compare(installed, Some(build)) {
            Status::NotInstalled | Status::NewestUnknown => None,
            status => Some(status),
        }
    }

    /// Whether the card offers "Download & install".
    pub fn can_install(&self, env: &Env) -> bool {
        self.installed == Some(Installed::NotInstalled) && self.fitting_asset(env).is_some()
    }

    /// The releases an update brings, newest first: also those the user missed, once they are
    /// known.
    pub fn changes(&self) -> Vec<&Release> {
        let Some(newest) = self.release() else {
            return Vec::new();
        };
        let installed = match &self.installed {
            Some(Installed::Installed { build, .. }) => *build,
            _ => None,
        };
        let missed = self.builds.iter().flatten().filter(|r| {
            installed.is_some()
                && r.version.build > installed
                && r.version.build < newest.version.build
        });
        std::iter::once(newest).chain(missed).collect()
    }

    /// The size of what an install or update would download.
    fn download_size(&self, env: &Env) -> Option<String> {
        let offered = self.can_install(env) || self.can_update(env);
        let asset = self.fitting_asset(env).filter(|_| offered)?;
        Some(format!("Download: {}", size_text(asset.size?)))
    }

    /// Whether the card offers "Update".
    pub fn can_update(&self, env: &Env) -> bool {
        self.wants_update() && self.fitting_asset(env).is_some()
    }

    /// The newest build if it is surely newer than the installed one and can be installed, and
    /// the user has not gone back from it.
    pub fn new_build(&self, env: &Env) -> Option<u64> {
        let newer = self.status() == Some(Status::UpdateAvailable) && self.can_update(env);
        let wanted = |build: &u64| self.skipped.is_none_or(|skipped| *build > skipped);
        self.release()?
            .version
            .build
            .filter(|_| newer)
            .filter(wanted)
    }

    /// The chosen folder whose files the hub may replace only after asking (`None` = no need
    /// to ask).
    pub fn folder_to_ask_for(&self) -> Option<&Path> {
        match &self.installed {
            Some(Installed::Installed {
                kind: InstallKind::ChosenFolder,
                dir,
                ..
            }) => Some(dir),
            _ => None,
        }
    }

    /// Whether "Update all" updates this app: only to a build that is surely newer, and never
    /// where the user has to be asked first.
    pub fn in_update_all(&self, env: &Env) -> bool {
        self.new_build(env).is_some() && self.folder_to_ask_for().is_none()
    }
}

/// What is being installed, and what comes after it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Jobs<'a> {
    /// The running job.
    pub running: Option<JobView>,
    /// Apps that are updated after it.
    pub waiting: &'a [AppId],
    /// The apps chosen so far, while the user chooses several to install.
    pub chosen: Option<&'a [AppId]>,
}

/// What "Update all" does if the hub is among the updates.
const HUB_FIRST: &str =
    "Creative Hub comes first: it closes, starts again and goes on with the apps";

/// Draws the window's top row; returns the actions the user triggered this frame.
/// `system_frame`: the system draws the title bar and its buttons; `place`: what the window shows;
/// `hub_too`: "Update all" starts with the hub itself.
pub fn header_ui(
    ui: &mut egui::Ui,
    cards: &[AppCard],
    env: &Env,
    jobs: Jobs<'_>,
    system_frame: bool,
    place: Place,
    hub_too: bool,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let mut row = ui.max_rect();
    row.set_height(TOP_ROW);
    ui.advance_cursor_after_rect(row);
    if !system_frame {
        row = window_bar::top_row(ui, row);
    }
    let row = egui::UiBuilder::new()
        .max_rect(row.shrink2(egui::vec2(8.0, 0.0)))
        .layout(egui::Layout::left_to_right(egui::Align::Center));
    ui.scope_builder(row, |ui| {
        // Not selectable: dragging the title moves the window.
        let title = match place {
            Place::Apps => "Creative Hub",
            Place::Projects => "Projects",
            Place::Guide(_) => "Guide",
            Place::Settings(_) => "Settings",
        };
        let (guide, name) = wide(shown());
        let width = ui.available_width();
        // On the left: a double-click must not hit "Update all", which appears on the right.
        if place != Place::Apps && look::main_button(ui, true, "Back").clicked() {
            actions.push(Action::GoBack);
        }
        // Beside all buttons there is no room for the name in a narrow window.
        if width >= name || place != Place::Apps {
            let title = egui::RichText::new(tr(title)).heading();
            ui.add(egui::Label::new(title).selectable(false));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if place != Place::Apps {
                return;
            }
            if cards.iter().any(|c| c.in_update_all(env)) {
                let mut button = look::main_button(ui, jobs.running.is_none(), "Update all");
                if hub_too {
                    button = button.on_hover_text(tr(HUB_FIRST));
                }
                if button.clicked() {
                    actions.push(Action::UpdateAll);
                }
            }
            // A second check while the first still runs would only cost GitHub requests.
            let busy = jobs.running.is_some() || cards.iter().any(|c| c.latest.is_none());
            if ui
                .add_enabled(!busy, egui::Button::new(tr("Refresh")))
                .clicked()
            {
                actions.push(Action::Refresh);
            }
            if ui.button(tr("Settings")).clicked() {
                actions.push(Action::OpenSettings(Page::General));
            }
            if ui.button(tr("Projects")).clicked() {
                actions.push(Action::OpenProjects);
            }
            // The settings page leads there too.
            if width >= guide && ui.button(tr("Guide")).clicked() {
                actions.push(Action::OpenGuide(0));
            }
        });
    });
    actions
}

/// Draws all cards, the installed apps first; returns the actions the user triggered this frame.
/// `prefs`: how, and whether also the apps that are not installed.
pub fn hub_ui(
    ui: &mut egui::Ui,
    cards: &[AppCard],
    env: &Env,
    jobs: Jobs<'_>,
    prefs: Prefs,
) -> Vec<Action> {
    let mut actions = Vec::new();
    let search = search_ui(ui);
    let chosen = jobs.chosen.unwrap_or_default();
    // What is ticked stays in sight: the button installs all of it.
    let found = |c: &&AppCard| matches(c.info, &search) || chosen.contains(&c.info.id);
    let cards: Vec<_> = cards.iter().filter(found).collect();
    if cards.is_empty() {
        ui.weak(tr("No app found"));
    }
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        let known = |c: &&AppCard, installed: bool| {
            let found = c.installed.as_ref();
            found.is_some_and(|i| (*i != Installed::NotInstalled) == installed)
        };
        let of = |wanted: &dyn Fn(&&AppCard) -> bool| -> Vec<&AppCard> {
            cards.iter().copied().filter(|c| wanted(c)).collect()
        };
        let looking = of(&|c| c.installed.is_none());
        let installed = of(&|c| known(c, true));
        // Without any app the window would be empty; a search looks through all of them.
        let hidden = !prefs.available && !installed.is_empty() && search.is_empty();
        let available = of(&|c| !hidden && known(c, false));
        for (heading, cards) in [
            ("", looking),
            ("Installed", installed),
            ("Available", available),
        ] {
            if cards.is_empty() {
                continue;
            }
            if !heading.is_empty() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.weak(tr(heading));
                    if heading == "Available" {
                        let count = cards.iter().filter(|c| c.can_install(env)).count();
                        choice_ui(ui, count, jobs, &mut actions);
                    }
                });
                ui.add_space(4.0);
            }
            match prefs.layout {
                Layout::List => list_ui(ui, &cards, env, jobs, &mut actions),
                Layout::Tiles => tiles_ui(ui, &cards, env, jobs, &mut actions),
            }
            ui.add_space(6.0);
        }
    });
    actions
}

/// The field that searches the apps (Ctrl+F; Escape empties it); returns what is searched for.
fn search_ui(ui: &mut egui::Ui) -> String {
    let id = egui::Id::unique("search of the apps");
    let mut text: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let field = egui::TextEdit::singleline(&mut text)
        .hint_text(tr("Search apps"))
        .char_limit(60)
        .desired_width(220.0);
    let field = ui.add(field);
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        field.request_focus();
    }
    // Escape also takes the cursor out of the field.
    if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        text.clear();
    }
    ui.data_mut(|d| d.insert_temp(id, text.clone()));
    text.trim().to_lowercase()
}

/// Whether the name or the description of the app contains `search` (in small letters).
fn matches(info: &AppInfo, search: &str) -> bool {
    [info.name, &tr(info.description)]
        .iter()
        .any(|text| text.to_lowercase().contains(search))
}

/// The buttons for installing several of the `count` apps that can be installed.
fn choice_ui(ui: &mut egui::Ui, count: usize, jobs: Jobs<'_>, actions: &mut Vec<Action>) {
    let busy = jobs.running.is_some();
    match jobs.chosen {
        Some(chosen) => {
            let text = match chosen.len() {
                1 => "Install 1 app".to_owned(),
                n => format!("Install {n} apps"),
            };
            if look::main_button(ui, !busy && !chosen.is_empty(), &text).clicked() {
                actions.push(Action::InstallChosen);
            }
            if ui.button(tr("Cancel")).clicked() {
                actions.push(Action::StopChoosing);
            }
        }
        None if count > 1 => {
            let button = egui::Button::new(tr("Install several…"));
            if ui.add_enabled(!busy, button).clicked() {
                actions.push(Action::ChooseApps);
            }
        }
        None => {}
    }
}

/// The installed build of the hub if it is newer than the running `build`.
fn waits_for_restart(own: &AppCard, build: u64) -> Option<u64> {
    match own.installed {
        Some(Installed::Installed { build: Some(b), .. }) if b > build => Some(b),
        _ => None,
    }
}

/// Whether "Update all" updates the hub too; `build`: the running one. The program that still runs
/// from the last update must end before the next one.
pub fn hub_in_update_all(own: &AppCard, build: u64, env: &Env) -> bool {
    waits_for_restart(own, build).is_none() && own.in_update_all(env)
}

/// Whether the window shows something about the hub's own update; `build`: the running one.
pub fn hub_has_news(own: &AppCard, build: u64, jobs: Jobs<'_>) -> bool {
    own.message.is_some()
        || waits_for_restart(own, build).is_some()
        || own.status() == Some(Status::UpdateAvailable)
        || jobs.running.is_some_and(|job| {
            // Backups of everything are shown on their own page.
            let backup = matches!(job.stage, Stage::Saving | Stage::Restoring);
            job.id == own.info.id && !backup
        })
}

/// The line about a newer build of the hub itself; `build`: the running one.
pub fn hub_update_ui(
    ui: &mut egui::Ui,
    own: &AppCard,
    build: u64,
    env: &Env,
    jobs: Jobs<'_>,
) -> Vec<Action> {
    let mut actions = Vec::new();
    if let Some(ready) = waits_for_restart(own, build) {
        ui.label(tr(&format!(
            "Creative Hub build {ready} is installed: close this window and start it again"
        )));
    }
    // The program that still runs from the last update must end before the next one.
    let outdated =
        own.status() == Some(Status::UpdateAvailable) && waits_for_restart(own, build).is_none();
    ui.horizontal(|ui| {
        let newest = own.release().and_then(|r| r.version.build);
        if let (Some(newest), true) = (newest, outdated) {
            ui.label(tr(&format!(
                "Creative Hub build {newest} is out (you have build {build})"
            )));
        }
        match jobs.running {
            // A backup of everything is shown on its own page.
            Some(JobView {
                stage: Stage::Saving | Stage::Restoring,
                ..
            }) => {}
            Some(job) if job.id == own.info.id => job_ui(ui, job, &mut actions),
            running if outdated => {
                if !own.can_update(env) {
                    ui.weak(tr("Installed by hand – update it yourself"));
                } else if look::main_button(ui, running.is_none(), "Update the hub")
                    .on_hover_text(tr("Creative Hub closes and starts again"))
                    .clicked()
                {
                    actions.push(Action::Update(own.info.id));
                }
            }
            _ => {}
        }
    });
    if outdated {
        news_ui(ui, own);
    }
    if let Some(message) = &own.message {
        ui.colored_label(ui.visuals().warn_fg_color, tr(message));
    }
    actions
}

/// Narrowest column of cards.
const COLUMN: f32 = 500.0;

/// The `cards` below each other, in a wide window in several columns.
fn list_ui(
    ui: &mut egui::Ui,
    cards: &[&AppCard],
    env: &Env,
    jobs: Jobs<'_>,
    actions: &mut Vec<Action>,
) {
    let fitting = (ui.available_width() / COLUMN).floor().max(1.0) as usize;
    let columns = fitting.min(cards.len());
    // The same gap beside the cards as between them.
    ui.spacing_mut().item_spacing.x = ui.spacing().item_spacing.y;
    ui.columns(columns, |uis| {
        for (i, card) in cards.iter().enumerate() {
            card_ui(&mut uis[i % columns], card, env, jobs, actions);
        }
    });
}

/// The `cards` side by side, as many as fit. One that has more to say (a question, a problem)
/// takes the whole width: below the tiles of its row, or in its place if it begins the row.
fn tiles_ui(
    ui: &mut egui::Ui,
    cards: &[&AppCard],
    env: &Env,
    jobs: Jobs<'_>,
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing = egui::Vec2::splat(TILE_GAP);
    let width = ui.available_width();
    let columns = ((width + TILE_GAP) / (TILE.x + TILE_GAP)).floor().max(1.0);
    let size = egui::vec2((width + TILE_GAP) / columns - TILE_GAP, TILE.y);
    let (mut row, mut large) = (Vec::new(), Vec::new());
    for (i, card) in cards.iter().enumerate() {
        if card.message.is_some() || card.closing.is_some() || card.asking.is_some() {
            large.push(card);
        } else {
            row.push(card);
        }
        let last = i + 1 == cards.len();
        if !last && !row.is_empty() && row.len() < columns as usize {
            continue;
        }
        if !row.is_empty() {
            ui.horizontal_top(|ui| {
                for card in row.drain(..) {
                    tile_ui(ui, card, env, jobs, size, actions);
                }
            });
        }
        for card in large.drain(..) {
            card_ui(ui, card, env, jobs, actions);
        }
    }
}

/// One app as a tile of this `size`.
fn tile_ui(
    ui: &mut egui::Ui,
    card: &AppCard,
    env: &Env,
    jobs: Jobs<'_>,
    size: egui::Vec2,
    actions: &mut Vec<Action>,
) {
    let id = card.info.id;
    let spacing = ui.global_style().spacing.item_spacing;
    let busy = jobs.running.is_some();
    let waiting = jobs.waiting.contains(&id);
    let own_job = jobs.running.filter(|job| job.id == id);
    let free = own_job.is_none() && !waiting;
    let frame = look::area(ui.style());
    let inside = size - frame.total_margin().sum();
    frame.show(ui, |ui| {
        ui.set_min_size(inside);
        ui.set_max_width(inside.x);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = spacing;
            ui.horizontal_top(|ui| {
                icon_ui(ui, id);
                let right = egui::Layout::right_to_left(egui::Align::Min);
                ui.with_layout(right, |ui| {
                    if free && card.installed.is_some() {
                        more_ui(ui, card, busy, actions);
                    }
                });
            });
            ui.label(look::title(ui, card.info.name));
            // What does not fit is shown under the mouse.
            let line =
                |ui: &mut egui::Ui, text: egui::RichText| ui.add(egui::Label::new(text).truncate());
            line(ui, egui::RichText::new(tr(card.info.description)).weak());
            line(ui, tr(&installed_text(card.installed.as_ref())).into());
            if let Some(job) = own_job {
                job_ui(ui, job, actions);
                return;
            }
            let newest = latest_text(card.latest.as_ref());
            let news = line(
                ui,
                match card.status() {
                    Some(status @ (Status::UpToDate | Status::Ahead)) => {
                        tr(status_text(status)).into()
                    }
                    _ => tr(&newest).into(),
                },
            );
            if card.can_update(env) || card.can_install(env) {
                news.on_hover_ui(|ui| {
                    if card.can_update(env) {
                        news_ui(ui, card);
                    }
                    if let Some(size) = card.download_size(env) {
                        ui.label(tr(&size));
                    }
                    ui.weak(tr(card.info.hint.unwrap_or_default()));
                });
            }
            ui.horizontal_wrapped(|ui| match jobs.chosen {
                _ if waiting => {
                    ui.label(tr("Waiting…"));
                    if ui.button(tr("Cancel")).clicked() {
                        actions.push(Action::Cancel(id));
                    }
                }
                Some(chosen) if card.can_install(env) => choose_ui(ui, id, chosen, actions),
                _ => main_buttons_ui(ui, card, env, busy, true, actions),
            });
        });
    });
}

/// The icon of an app.
fn icon_ui(ui: &mut egui::Ui, id: AppId) {
    let size = egui::Vec2::splat(ICON_SIZE);
    match icons::icon(ui.ctx(), id) {
        Some(icon) => ui.image((icon.id(), size)),
        None => ui.allocate_response(size, egui::Sense::hover()),
    };
}

/// The tick for installing several apps.
fn choose_ui(ui: &mut egui::Ui, id: AppId, chosen: &[AppId], actions: &mut Vec<Action>) {
    let mut ticked = chosen.contains(&id);
    if ui.checkbox(&mut ticked, tr("Install")).changed() {
        actions.push(Action::Choose(id));
    }
}

/// The line with the builds, the state and the size of the download.
fn facts_ui(ui: &mut egui::Ui, card: &AppCard, env: &Env) {
    let status = card.status();
    let mut facts: Vec<egui::RichText> = match (status, card.build()) {
        // Both numbers would be the same.
        (Some(Status::UpToDate), Some(build)) => vec![tr(&format!("Build {build}")).into()],
        _ => vec![
            tr(&installed_text(card.installed.as_ref())).into(),
            tr(&latest_text(card.latest.as_ref())).into(),
        ],
    };
    facts.extend(status.map(|status| tr(status_text(status)).into()));
    if let Some(size) = card.download_size(env) {
        facts.push(egui::RichText::new(tr(&size)).weak());
    }
    // A folder chosen by hand is only updated with a click.
    if card.auto && card.can_go_back() {
        facts.push(egui::RichText::new(tr("Updates by itself")).weak());
    }
    ui.horizontal_wrapped(|ui| {
        // What a separator takes, with the space on both sides of it.
        let between = 6.0 + 2.0 * ui.spacing().item_spacing.x;
        for (i, fact) in facts.into_iter().enumerate() {
            let extend = Some(egui::TextWrapMode::Extend);
            let text = egui::WidgetText::from(fact);
            let text = text.into_galley(ui, extend, f32::INFINITY, egui::TextStyle::Body);
            // A fact goes to the next line as a whole, without a separator at the end of this one.
            if i > 0 && between + text.size().x > ui.available_size_before_wrap().x {
                ui.end_row();
            } else if i > 0 {
                ui.separator();
            }
            ui.label(text);
        }
    });
}

/// One app's card: its icon, and beside it everything else.
fn card_ui(
    ui: &mut egui::Ui,
    card: &AppCard,
    env: &Env,
    jobs: Jobs<'_>,
    actions: &mut Vec<Action>,
) {
    let spacing = ui.global_style().spacing.item_spacing;
    look::area(ui.style()).show(ui, |ui| {
        ui.spacing_mut().item_spacing = spacing;
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            icon_ui(ui, card.info.id);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = spacing;
                card_text_ui(ui, card, env, jobs, actions);
            });
        });
    });
}

/// What stands beside the icon of a card.
fn card_text_ui(
    ui: &mut egui::Ui,
    card: &AppCard,
    env: &Env,
    jobs: Jobs<'_>,
    actions: &mut Vec<Action>,
) {
    let id = card.info.id;
    let own_job = jobs.running.filter(|job| job.id == id);
    let waiting = jobs.waiting.contains(&id);
    let free = own_job.is_none() && !waiting;
    let busy = jobs.running.is_some();
    let question = card.asking.filter(|_| free);
    let remove = question == Some(Question::Remove) && card.can_remove();
    let older = question == Some(Question::Older) && card.can_go_back();
    let report = question == Some(Question::Report);
    let replace = question == Some(Question::Replace) && card.can_update(env);
    let replace = card.folder_to_ask_for().filter(|_| replace);
    ui.horizontal(|ui| {
        ui.label(look::title(ui, card.info.name));
        if free && !remove && !older && !report && replace.is_none() {
            let right = egui::Layout::right_to_left(egui::Align::Center);
            ui.with_layout(right, |ui| match jobs.chosen {
                Some(chosen) if card.can_install(env) => choose_ui(ui, id, chosen, actions),
                _ if card.installed.is_some() => {
                    more_ui(ui, card, busy, actions);
                    main_buttons_ui(ui, card, env, busy, false, actions);
                }
                _ => {}
            });
        }
    });
    ui.weak(tr(card.info.description));
    facts_ui(ui, card, env);
    if remove {
        ui.label(tr(&format!(
            "Remove {} from this computer? Your own files stay.",
            card.info.name
        )));
        let yes = ("Yes, remove it", Action::ConfirmRemove(id));
        ui.horizontal(|ui| question_ui(ui, id, busy, yes, "Keep it", actions));
        return;
    }
    if report {
        report_ui(ui, card, actions);
        return;
    }
    if older {
        older_ui(ui, card, env, busy, actions);
        return;
    }
    if let Some(dir) = replace {
        ui.label(tr(&format!(
            "You chose this folder yourself: {}. The update replaces the program files in \
                 it. Do not update a program you built yourself.",
            dir.display()
        )));
        let yes = ("Replace the files", Action::ConfirmUpdate(id));
        ui.horizontal(|ui| question_ui(ui, id, busy, yes, "Do not update", actions));
        return;
    }
    if let Some(job) = own_job {
        ui.horizontal(|ui| job_ui(ui, job, actions));
    } else if waiting {
        ui.horizontal(|ui| {
            ui.label(tr("Waiting for its turn…"));
            if ui.button(tr("Cancel")).clicked() {
                actions.push(Action::Cancel(id));
            }
        });
    }
    if let (Some(program), true) = (&card.closing, free) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr(&format!(
                "Goes on as soon as you close {program}; keep Creative Hub open"
            )));
            if ui.button(tr("Cancel")).clicked() {
                actions.push(Action::Cancel(id));
            }
        });
    }
    if card.can_update(env) {
        news_ui(ui, card);
    }
    let offered = card.can_install(env) || card.can_update(env);
    if let (Some(hint), true) = (card.info.hint, offered) {
        ui.weak(tr(hint));
    }
    if let Some(message) = &card.message {
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(ui.visuals().warn_fg_color, tr(message));
            // Nothing to report about what the user stopped.
            if *message != JobError::Cancelled.to_string() && ui.button(tr("Report…")).clicked() {
                actions.push(Action::ShowReport(id));
            }
        });
    }
}

/// The report of a problem, to be read before it is copied.
fn report_ui(ui: &mut egui::Ui, card: &AppCard, actions: &mut Vec<Action>) {
    let id = card.info.id;
    match &card.report {
        Some(text) => {
            ui.label(tr("Copy this and paste it into the chat with Claude:"));
            egui::ScrollArea::vertical()
                .id_salt("report")
                .max_height(180.0)
                .show(ui, |ui| ui.weak(text));
        }
        None => {
            ui.spinner();
        }
    }
    ui.horizontal(|ui| {
        if look::main_button(ui, card.report.is_some(), "Copy").clicked() {
            actions.push(Action::CopyReport(id));
        }
        if ui.button(tr("Close")).clicked() {
            actions.push(Action::Decline(id));
        }
    });
}

/// The older builds to choose from; `busy`: another app is being installed.
fn older_ui(ui: &mut egui::Ui, card: &AppCard, env: &Env, busy: bool, actions: &mut Vec<Action>) {
    let id = card.info.id;
    let older = card.older_builds(env);
    if card.builds.is_none() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(tr("Looking for older builds…"));
        });
    } else if older.is_empty() {
        ui.label(tr("No older build is offered"));
    } else {
        ui.label(tr(
            "Go back to which build? \"Update all\" then waits for the next new one.",
        ));
    }
    for release in older {
        let Some(build) = release.version.build else {
            continue;
        };
        ui.horizontal_wrapped(|ui| {
            let button = egui::Button::new(tr(&format!("Install build {build}")));
            if ui.add_enabled(!busy, button).clicked() {
                actions.push(Action::InstallOlder(id, build));
            }
            ui.weak(release.notes.lines().next().unwrap_or_default());
        });
    }
    if ui.button(tr("Close")).clicked() {
        actions.push(Action::Decline(id));
    }
}

/// What is new in the newest release and in those the user missed, if they say so.
fn news_ui(ui: &mut egui::Ui, card: &AppCard) {
    for release in card.changes().iter().filter(|r| !r.notes.is_empty()) {
        ui.label(tr(&format!("New in {}:", release.version.label())));
        ui.weak(&release.notes);
    }
}

/// The answers to a card's question: `yes` with what it does, and `no`; `busy`: another app is
/// being installed.
fn question_ui(
    ui: &mut egui::Ui,
    id: AppId,
    busy: bool,
    yes: (&str, Action),
    no: &str,
    actions: &mut Vec<Action>,
) {
    if ui
        .add_enabled(!busy, egui::Button::new(tr(yes.0)))
        .clicked()
    {
        actions.push(yes.1);
    }
    if ui.button(tr(no)).clicked() {
        actions.push(Action::Decline(id));
    }
}

/// The progress of this card's install or update.
pub fn job_ui(ui: &mut egui::Ui, job: JobView, actions: &mut Vec<Action>) {
    match job.stage {
        Stage::Downloading | Stage::Saving => {
            let (done, total) = job.bytes;
            let part = if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            };
            let text = match job.stage {
                Stage::Saving => format!("Backing up… {:.0} %", part * 100.0),
                _ => format!("Downloading… {} MB", done / 1_000_000),
            };
            ui.add(
                egui::ProgressBar::new(part)
                    .text(tr(&text))
                    .desired_width(ui.available_width().min(300.0))
                    .corner_radius(0)
                    .fill(look::progress(ui)),
            );
            if ui.button(tr("Cancel")).clicked() {
                actions.push(Action::Cancel(job.id));
            }
        }
        Stage::Installing => {
            ui.spinner();
            ui.label(tr(if job.prompt {
                "Installing… the system may ask for your permission"
            } else {
                "Installing…"
            }));
        }
        Stage::Removing => {
            ui.spinner();
            ui.label(tr("Removing… the system may ask for your permission"));
        }
        Stage::Restoring => {
            ui.spinner();
            ui.label(tr("Bringing back…"));
        }
    }
}

/// The button that opens a card's menu.
fn more_ui(ui: &mut egui::Ui, card: &AppCard, busy: bool, actions: &mut Vec<Action>) {
    ui.menu_button(MORE, |ui| menu_ui(ui, card, busy, actions))
        .response
        .on_hover_text(tr("More"));
}

/// The buttons of a card without a job beside the menu; `busy`: another app is being installed;
/// `short`: there is little room.
fn main_buttons_ui(
    ui: &mut egui::Ui,
    card: &AppCard,
    env: &Env,
    busy: bool,
    short: bool,
    actions: &mut Vec<Action>,
) {
    let id = card.info.id;
    let Some(installed) = &card.installed else {
        return;
    };
    let newest = card.release().and_then(|r| r.version.build);
    let update = match newest {
        Some(build) if !short => format!("Update to build {build}"),
        _ => "Update".to_owned(),
    };
    let main = match installed {
        Installed::Installed { .. } => {
            if ui.button(tr("Start")).clicked() {
                actions.push(Action::Start(id));
            }
            card.can_update(env)
                .then_some((update.as_str(), Action::Update(id)))
        }
        Installed::NotInstalled => card
            .fitting_asset(env)
            .map(|_| ("Download & install", Action::Install(id))),
    };
    if let Some((text, action)) = main {
        if look::main_button(ui, !busy, text).clicked() {
            actions.push(action);
        }
        return;
    }
    match installed {
        Installed::Installed { kind, .. } if card.wants_update() => {
            ui.weak(tr(if *kind == InstallKind::Unmanaged {
                "Installed by hand – update it yourself"
            } else {
                "No download for this system"
            }));
        }
        Installed::NotInstalled if card.release().is_some() => {
            ui.weak(tr("No download for this system"));
        }
        _ => {}
    }
}

/// What is needed less often; `busy`: an app is being installed.
fn menu_ui(ui: &mut egui::Ui, card: &AppCard, busy: bool, actions: &mut Vec<Action>) {
    let id = card.info.id;
    let installed = matches!(card.installed, Some(Installed::Installed { .. }));
    let measures = installed && id == AppId::Timesaver;
    let terrain = id == AppId::Ungine && card.installed.as_ref().is_some_and(ungine::has_terrain);
    let entries = [
        (
            measures,
            true,
            "Copy measurements",
            Action::CopyMeasurements,
        ),
        (
            measures,
            true,
            "Open measurements",
            Action::OpenMeasurements,
        ),
        (terrain, true, "Open terrain", Action::OpenTerrain),
        (installed, true, "Open folder", Action::OpenFolder(id)),
        (true, !busy, "Locate…", Action::Locate(id)),
        (
            card.can_go_back(),
            !busy,
            "Older builds…",
            Action::ShowOlder(id),
        ),
        (
            // Whoever switched it on can always switch it off again.
            card.auto || card.can_go_back(),
            true,
            if card.auto {
                "Do not update automatically"
            } else {
                "Update automatically"
            },
            Action::ChangeAuto(id),
        ),
        (true, true, "All versions", Action::ShowVersions(id)),
        (true, true, "Report a problem…", Action::ShowReport(id)),
        (card.can_remove(), !busy, "Remove…", Action::Remove(id)),
    ];
    for (shown, enabled, text, action) in entries {
        if shown
            && ui
                .add_enabled(enabled, egui::Button::new(tr(text)))
                .clicked()
        {
            actions.push(action);
        }
    }
}

/// The local status line.
fn installed_text(installed: Option<&Installed>) -> String {
    match installed {
        None => "Looking…".to_owned(),
        Some(Installed::NotInstalled) => "Not installed".to_owned(),
        Some(Installed::Installed {
            build: Some(build), ..
        }) => format!("Installed: build {build}"),
        Some(Installed::Installed { build: None, .. }) => "Installed (build unknown)".to_owned(),
    }
}

/// The comparison line.
fn status_text(status: Status) -> &'static str {
    match status {
        Status::UpToDate => "Up to date",
        Status::UpdateAvailable => "Update available",
        Status::Ahead => "Newer than the release",
        Status::BuildUnknown => "Build unknown",
        Status::NotInstalled | Status::NewestUnknown => "",
    }
}

/// The newest release line.
pub fn latest_text(latest: Option<&Result<Release, FetchError>>) -> String {
    match latest {
        None => "Checking…".to_owned(),
        Some(Ok(release)) => format!("Newest: {}", release.version.label()),
        Some(Err(FetchError::Offline(_))) => "No connection".to_owned(),
        Some(Err(FetchError::NoRelease)) => "No release yet".to_owned(),
        Some(Err(FetchError::RateLimited)) => "GitHub asks to wait a while".to_owned(),
        Some(Err(FetchError::BadAnswer(_))) => "Release information could not be read".to_owned(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
