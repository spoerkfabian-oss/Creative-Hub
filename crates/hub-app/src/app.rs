//! The hub window: holds the cards, takes in background results and executes actions.

mod backup;
mod install;
mod news;

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use hub_core::catalog::{app, catalog, AppId, Platform, HUB};
use hub_core::install::Installed;
use hub_core::measure;
use hub_core::prefs::Prefs;
use hub_core::projects::Project;
use hub_core::release::Release;
use hub_core::settings::Settings;
use hub_core::source::{FetchError, ReleaseSource};
use hub_core::ungine;
use trace_client::{frame_mark, zone};

use crate::computer::Computer;
use crate::guide::guide_ui;
use crate::job::{system_root, Installer, JobError, Progress, Stage};
use crate::language::{show_in, tr};
use crate::look;
use crate::projects_view::{projects_ui, Projects};
use crate::settings_view::{settings_ui, Backups, OpenBackup, Page, Shown, Space};
use crate::view::{
    header_ui, hub_has_news, hub_in_update_all, hub_ui, hub_update_ui, latest_text, Action,
    AppCard, JobView, Jobs, Place, Question,
};
use crate::window_bar;
use crate::worker::{
    self, back_up, bring_back, change_collections, check_releases, choose_backup_folder,
    choose_package_folder, count_space, forget_backup_folder, forget_waiting, install, list_builds,
    locate, look_closed, look_for_backups, look_for_projects, open_backup, pack_project,
    read_measurements, refresh, remove, restart_hub, save_auto, save_prefs, save_told, start,
    start_with_computer, tell, update_hub, write_overview, write_report, Decision, FolderPicker,
    Msg, Reply, Wanted, NOT_MEASURED,
};

/// Shown when the updated hub cannot go on with "Update all".
const NOT_ALL: &str = "The apps could not be updated yet: click \"Update all\" again later";

/// Shown when the window is closed while files are being replaced or removed.
const NOT_NOW: &str = "Creative Hub can be closed as soon as this is finished";

/// What the message about new builds asks for.
const OPEN_THE_HUB: &str = "Open Creative Hub to update";

/// Shown when a report was copied.
const COPIED: &str = "Copied: paste it into the chat with Claude";

/// How often the progress bar moves.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// How often the hub looks whether an app that it waits for is closed, in seconds.
const CLOSED_INTERVAL: f64 = 5.0;

/// Frames to wait for all checks before a screenshot is taken anyway.
const SCREENSHOT_MAX_FRAMES: u32 = 600;

/// Called with the rendered window when a screenshot was asked for.
pub type ScreenshotDone = Box<dyn FnOnce(Arc<egui::ColorImage>) + Send>;

/// What the window works with: the real things, or made-up ones in the demo and in tests.
#[derive(Clone)]
pub struct Services {
    /// Where newest releases come from.
    pub source: Arc<dyn ReleaseSource>,
    /// The computer.
    pub computer: Arc<Computer>,
    /// Installs and starts apps.
    pub installer: Arc<dyn Installer>,
    /// Asks the user for a folder.
    pub pick_folder: FolderPicker,
}

/// The launcher window's state.
pub struct HubApp {
    cards: Vec<AppCard>,
    /// The hub itself, if it can update itself.
    own: Option<AppCard>,
    services: Services,
    reply: Reply,
    rx: mpsc::Receiver<Msg>,
    job: Option<(AppId, Arc<Progress>)>,
    batch: Option<Batch>,
    /// Apps that the hub before its own update left to this one: "Update all" goes on with them.
    left: Vec<AppId>,
    /// What the running job installs.
    installing: Option<Pending>,
    /// Installs that wait until their apps are closed.
    pending: Vec<Pending>,
    /// When to look for closed apps again, in seconds since `opened`.
    next_look: f64,
    /// The apps chosen so far, while the user chooses several to install.
    chosen: Option<Vec<AppId>>,
    /// The newest builds for which the missed ones were asked for.
    listed: HashMap<AppId, u64>,
    /// Newest builds whose install was started already: none is started again without a click.
    tried: HashMap<AppId, u64>,
    /// The updated hub has started; this one only closes.
    closing: bool,
    /// There is no window: the user sees nothing but messages on the desktop.
    hidden: bool,
    /// What comes after the window; shared with the main program.
    after: Arc<AtomicBool>,
    notice: Option<String>,
    /// When the window opened. egui's own clock stands still while it is minimized.
    opened: Instant,
    /// When new releases were asked for last, in seconds since `opened`.
    last_check: f64,
    /// Answers of the running checks that are still to come.
    unanswered: usize,
    /// New builds the user knows of: seen in the window or told on the desktop.
    known: HashMap<AppId, u64>,
    /// Timesaver was asked to measure without a window.
    measuring: bool,
    /// The user's choices; shared with the thread that saves them.
    prefs: Arc<Mutex<Prefs>>,
    /// What the window shows.
    place: Place,
    /// The projects of all apps, once they are looked up.
    projects: Option<Projects>,
    /// How much space things take, once it is counted.
    space: Option<Space>,
    /// The backups, once they are looked up.
    backups: Option<Backups>,
    /// The backup whose parts are shown.
    open: Option<OpenBackup>,
    /// How the last backup went; stays until the user does something, unlike `notice`.
    backup_result: Option<String>,
    screenshot: Option<Screenshot>,
}

/// An install that waits until the app is closed.
struct Pending {
    id: AppId,
    /// The app was not installed yet.
    new: bool,
    /// The chosen older release and the build not wanted any more (`None` = the newest).
    older: Option<(Release, u64)>,
    /// Nobody clicked: it was started by [`HubApp::update_by_itself`].
    auto: bool,
}

/// Several installs or updates, one after the other.
#[derive(Debug, Default)]
struct Batch {
    /// The apps are new on this computer.
    new: bool,
    /// Nobody clicked: these are automatic updates.
    auto: bool,
    /// Apps still to be updated, in order.
    waiting: Vec<AppId>,
    updated: usize,
    failed: usize,
}

impl Batch {
    /// What the window says at the end.
    fn summary(&self) -> String {
        let done = if self.new { "installed" } else { "updated" };
        let updated = match self.updated {
            1 => format!("1 app {done}"),
            n => format!("{n} apps {done}"),
        };
        match self.failed {
            0 => updated,
            n => format!("{updated}, {n} not (see the cards)"),
        }
    }
}

/// A screenshot still to be taken.
struct Screenshot {
    /// Frames drawn since the window opened.
    waited: u32,
    /// Frames drawn since every check answered.
    settled: u32,
    done: ScreenshotDone,
}

impl HubApp {
    /// A window that starts checking every catalog app.
    pub fn new(services: Services, ctx: egui::Context) -> Self {
        let prefs = services.computer.store().settings().prefs();
        look::apply(&ctx, &prefs);
        let (tx, rx) = mpsc::channel();
        let reply = Reply { tx, ctx };
        refresh(
            services.source.clone(),
            services.computer.clone(),
            reply.clone(),
        );
        let mut cards: Vec<_> = catalog().iter().map(AppCard::checking).collect();
        for card in &mut cards {
            let store = services.computer.store();
            card.skipped = store.settings().skipped(card.info.id);
            card.auto = store.settings().auto(card.info.id);
        }
        let tried = cards.iter().filter_map(|card| {
            let store = services.computer.store();
            let build = store.settings().stopped(card.info.id)?;
            Some((card.info.id, build))
        });
        let tried = tried.collect();
        let left: Vec<_> = {
            let store = services.computer.store();
            let apps = catalog().iter().map(|a| a.id);
            apps.filter(|id| store.settings().waiting(*id)).collect()
        };
        if !left.is_empty() {
            forget_waiting(services.computer.clone());
        }
        let unanswered = services.computer.checked().count();
        let known = {
            let store = services.computer.store();
            let all = services.computer.checked();
            let told = all.filter_map(|app| Some((app.id, store.settings().told(app.id)?)));
            told.collect()
        };
        HubApp {
            cards,
            own: services
                .computer
                .hub
                .as_ref()
                .map(|_| AppCard::checking(&HUB)),
            services,
            reply,
            rx,
            job: None,
            batch: None,
            left,
            installing: None,
            pending: Vec::new(),
            next_look: 0.0,
            chosen: None,
            listed: HashMap::new(),
            tried,
            closing: false,
            hidden: false,
            after: Arc::new(AtomicBool::new(true)),
            notice: None,
            opened: Instant::now(),
            last_check: 0.0,
            unanswered,
            known,
            measuring: false,
            prefs: Arc::new(Mutex::new(prefs)),
            place: Place::Apps,
            projects: None,
            space: None,
            backups: None,
            open: None,
            backup_result: None,
            screenshot: None,
        }
    }

    /// Takes one screenshot once every check has answered, and hands it to `done`.
    pub fn with_screenshot(mut self, done: ScreenshotDone) -> Self {
        self.screenshot = Some(Screenshot {
            waited: 0,
            settled: 0,
            done,
        });
        self
    }

    /// The same hub, but nobody sees its window.
    pub fn without_window(mut self) -> Self {
        self.hidden = true;
        show_in(self.prefs().language);
        self
    }

    /// Whether the hub may go on in the background once the window is closed; ask the result then.
    pub fn after_window(&self) -> impl Fn() -> bool {
        let (after, prefs) = (self.after.clone(), self.prefs.clone());
        move || {
            let prefs = *prefs.lock().unwrap_or_else(PoisonError::into_inner);
            prefs.background && after.load(Ordering::SeqCst)
        }
    }

    /// What has to go on without a window.
    pub fn step_without_window(&mut self) {
        let ctx = self.reply.ctx.clone();
        self.step(&ctx);
    }

    /// Starts nothing any more and stops downloads; `true` once nothing runs.
    pub fn finish(&mut self) -> bool {
        self.closing = true;
        self.batch = None;
        self.left.clear();
        self.pending.clear();
        if let Some((_, progress)) = &self.job {
            progress.leave();
        }
        self.job.is_none()
    }

    /// The new builds in one line.
    pub fn news_text(&self) -> String {
        let env = &self.services.computer.env;
        let all = self.cards.iter().chain(&self.own);
        let new = all.filter_map(|c| Some(format!("{} build {}", c.info.name, c.new_build(env)?)));
        let new: Vec<_> = new.collect();
        match new.is_empty() {
            true => "Creative Hub".to_owned(),
            false => tr(&format!("New: {}", new.join(", "))),
        }
    }

    /// The card of `id`; the hub has one too, drawn as a line at the top.
    fn card(&mut self, id: AppId) -> Option<&mut AppCard> {
        self.cards
            .iter_mut()
            .chain(&mut self.own)
            .find(|c| c.info.id == id)
    }

    /// Puts the background results that arrived into the cards.
    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            if matches!(msg, Msg::Latest(..)) {
                self.unanswered = self.unanswered.saturating_sub(1);
            }
            let msg = match msg {
                Msg::Space(space) => {
                    self.space = Some(space);
                    continue;
                }
                Msg::Copy(text) => {
                    self.reply.ctx.copy_text(text);
                    self.notice = Some(COPIED.to_owned());
                    continue;
                }
                Msg::Backups(backups) => {
                    self.backups = Some(backups);
                    continue;
                }
                Msg::Projects(projects) => {
                    self.projects = Some(projects);
                    continue;
                }
                Msg::Parts(file, contents) => {
                    self.open = Some(OpenBackup { file, contents });
                    continue;
                }
                Msg::PackInto(project, folder) => {
                    self.pack_into(project, folder);
                    continue;
                }
                Msg::BackupDone(text) => {
                    self.job = None;
                    self.backup_result = Some(text);
                    continue;
                }
                Msg::NoAutostart(on, text) => {
                    let mut prefs = self.prefs.lock().unwrap_or_else(PoisonError::into_inner);
                    prefs.autostart = !on;
                    drop(prefs);
                    save_prefs(self.services.computer.clone(), self.prefs.clone());
                    let text = format!("Starting with the computer could not be changed: {text}");
                    self.notice = Some(text);
                    continue;
                }
                Msg::Notice(text) => {
                    self.notice = Some(text);
                    continue;
                }
                Msg::HubInstalled => {
                    self.restart();
                    continue;
                }
                msg => msg,
            };
            let id = match &msg {
                Msg::Local(id, _)
                | Msg::Latest(id, _)
                | Msg::Builds(id, _)
                | Msg::JobDone(id, _)
                | Msg::Closed(id, _)
                | Msg::Report(id, _)
                | Msg::Problem(id, _) => *id,
                _ => AppId::Hub,
            };
            let skipped = match &msg {
                Msg::JobDone(..) => self.services.computer.store().settings().skipped(id),
                _ => None,
            };
            let installing = match &msg {
                Msg::JobDone(..) => self.installing.take(),
                _ => None,
            };
            let Some(card) = self.card(id) else {
                continue;
            };
            match msg {
                Msg::Local(_, installed) => {
                    // A question on the card was about the folder found before.
                    if card.installed.as_ref() != Some(&installed) {
                        card.asking = None;
                    }
                    card.installed = Some(installed);
                }
                // The hourly check got no usable answer: what is known already still holds.
                Msg::Latest(_, Err(e))
                    if e != FetchError::NoRelease && matches!(card.latest, Some(Ok(_))) => {}
                Msg::Latest(_, latest) => {
                    card.latest = Some(latest);
                    // The missed builds could not be listed the last time: ask again.
                    let newest = card.changes().first().and_then(|r| r.version.build);
                    let listed = card.builds.iter().flatten().map(|r| r.version.build);
                    if !listed.into_iter().any(|b| b == newest) {
                        self.listed.remove(&id);
                    }
                }
                Msg::Builds(_, Ok(builds)) => card.builds = Some(builds),
                // The list was closed meanwhile, or a later question got its answer.
                Msg::Builds(_, Err(_))
                    if card.asking != Some(Question::Older) || card.builds.is_some() => {}
                Msg::Builds(_, Err(e)) => {
                    card.asking = None;
                    card.message = Some(format!("The older builds could not be listed: {e}"));
                }
                Msg::JobDone(_, result) => {
                    card.skipped = skipped.filter(|_| result.is_ok()).or(card.skipped);
                    let updated = result.is_ok();
                    match (result, installing) {
                        (Err(JobError::Running(program)), Some(pending)) => {
                            card.closing = Some(program);
                            self.pending.push(pending);
                        }
                        (result, _) => card.message = result.err().map(|e| e.to_string()),
                    }
                    self.job_ended(updated);
                }
                Msg::Report(_, text) => card.report = Some(text),
                Msg::Closed(_, closed) => {
                    if closed && self.job.is_none() {
                        self.go_on(id);
                    }
                }
                Msg::HubUpdated => {
                    // Without a job nothing holds the window open.
                    self.job = None;
                    self.closing = true;
                    // The new hub has a window already.
                    self.after.store(false, Ordering::SeqCst);
                    let close = egui::ViewportCommand::Close;
                    self.reply.ctx.send_viewport_cmd(close);
                }
                Msg::Problem(_, text) => card.message = Some(text),
                _ => {}
            }
        }
    }

    /// Does what the user asked for. The only place that acts on [`Action`]s.
    pub fn execute(&mut self, action: Action) {
        if self.closing {
            return;
        }
        self.backup_result = None;
        match action {
            Action::Refresh => self.refresh(),
            Action::Install(id) => self.start_job(id),
            Action::Update(id) => match self.card(id) {
                Some(card) if card.folder_to_ask_for().is_some() => {
                    card.asking = Some(Question::Replace);
                }
                _ => self.start_job(id),
            },
            Action::ConfirmUpdate(id) => self.start_job(id),
            Action::Decline(id) => {
                if let Some(card) = self.card(id) {
                    card.asking = None;
                }
            }
            Action::Remove(id) => {
                if let Some(card) = self.card(id) {
                    card.asking = Some(Question::Remove);
                }
            }
            Action::ConfirmRemove(id) => self.start_removal(id),
            Action::Cancel(id) => self.cancel(id),
            Action::Start(id) => {
                self.start_app(id, Vec::new());
            }
            Action::OpenTerrain => {
                let args = ungine::TERRAIN.map(OsString::from).to_vec();
                self.start_app(AppId::Ungine, args);
            }
            // A job must find the app where it was when it began.
            Action::Locate(_) if self.job.is_some() => {}
            Action::Locate(id) => {
                let (services, reply) = (self.services.clone(), self.reply.clone());
                // The waiting install was meant for the folder known so far.
                self.forget_pending(id);
                if let Some(card) = self.card(id) {
                    card.message = None;
                    locate(services.pick_folder, services.computer, card.info, reply);
                }
            }
            Action::OpenFolder(id) => self.open_folder(id),
            Action::ShowOlder(id) => {
                let (source, reply) = (self.services.source.clone(), self.reply.clone());
                if let Some(card) = self.card(id).filter(|c| c.can_go_back()) {
                    card.asking = Some(Question::Older);
                    card.builds = None;
                    card.message = None;
                    list_builds(source, card.info, reply);
                }
            }
            Action::InstallOlder(id, build) => self.go_back(id, build),
            Action::ShowVersions(id) => {
                let apps = catalog().iter().chain([&HUB]);
                if let Some(repo) = apps.into_iter().find(|a| a.id == id).map(|a| a.repo) {
                    self.open(format!("https://github.com/{repo}/releases"));
                }
            }
            Action::UpdateAll => self.update_all(),
            Action::ShowReport(id) => self.show_report(id),
            Action::CopyReport(id) => {
                let report = self.card(id).and_then(|card| {
                    card.asking = None;
                    card.report.take()
                });
                if let Some(text) = report {
                    self.reply.ctx.copy_text(text);
                    self.notice = Some(COPIED.to_owned());
                }
            }
            Action::ChangeAuto(id) => {
                if self.updates_by_itself(id) {
                    self.cancel(id);
                }
                if let Some(card) = self.card(id) {
                    card.auto = !card.auto;
                    save_auto(self.services.computer.clone(), id);
                }
            }
            Action::ChooseApps => {
                let env = &self.services.computer.env;
                let apps = self.cards.iter().filter(|c| c.can_install(env));
                self.chosen = Some(apps.map(|c| c.info.id).collect());
            }
            Action::Choose(id) => {
                if let Some(chosen) = &mut self.chosen {
                    let before = chosen.len();
                    chosen.retain(|c| *c != id);
                    if chosen.len() == before {
                        chosen.push(id);
                    }
                }
            }
            Action::InstallChosen => self.install_chosen(),
            Action::StopChoosing => self.chosen = None,
            Action::OpenSettings(page) => {
                let new = self.place != Place::Settings(page);
                if new && matches!(page, Page::Storage | Page::Overview) {
                    self.space = None;
                    count_space(self.services.computer.clone(), false, self.reply.clone());
                }
                if new && matches!(page, Page::Backup | Page::Overview) {
                    self.open = None;
                    look_for_backups(self.services.computer.clone(), self.reply.clone());
                }
                self.place = Place::Settings(page);
            }
            Action::OpenProjects => {
                look_for_projects(self.services.computer.clone(), self.reply.clone());
                self.place = Place::Projects;
            }
            Action::OpenGuide(chapter) => self.place = Place::Guide(chapter),
            Action::GoBack => self.place = Place::Apps,
            Action::OpenProject(project) => self.open_projects(&[project]),
            Action::OpenCollection(name) => {
                let Some(projects) = &self.projects else {
                    return;
                };
                let found = projects.collections.iter().find(|c| c.name == name);
                let mut wanted = found.map_or_else(Vec::new, |c| c.projects.clone());
                wanted.retain(|p| !projects.gone.contains(p));
                self.open_projects(&wanted);
            }
            Action::PackProject(project) => {
                let pick = self.services.pick_folder.clone();
                choose_package_folder(pick, project, self.reply.clone());
            }
            Action::NewCollection(name) => {
                self.change_collections(move |s| s.add_collection(&name));
            }
            Action::RemoveCollection(name) => {
                self.change_collections(move |s| s.remove_collection(&name));
            }
            Action::ChangeCollection(name, project) => {
                self.change_collections(move |s| s.change_collection(&name, project));
            }
            Action::InstallFromBackup => {
                if let Some(Ok(contents)) = self.open.as_ref().map(|o| &o.contents) {
                    self.chosen = Some(contents.apps.clone());
                    // The cards show how it goes.
                    self.place = Place::Apps;
                    self.install_chosen();
                }
            }
            Action::SetPrefs(prefs) => self.set_prefs(prefs),
            Action::DeleteDownloads if self.job.is_some() => {}
            Action::DeleteDownloads => {
                self.space = None;
                count_space(self.services.computer.clone(), true, self.reply.clone());
            }
            Action::ChooseBackupFolder => self.choose_backup_folder(Wanted::Backups),
            Action::AddBackupFolder => self.choose_backup_folder(Wanted::Extra),
            Action::ForgetBackupFolder(folder) => {
                let computer = self.services.computer.clone();
                forget_backup_folder(computer, folder, self.reply.clone());
            }
            Action::OpenBackupFolder => {
                if let Some(folder) = self.backups.as_ref().and_then(|b| b.folder.clone()) {
                    self.open(folder);
                }
            }
            Action::BackUp => {
                if let Some(progress) = self.start_backup(Progress::default()) {
                    progress.set_saving(true);
                    let computer = self.services.computer.clone();
                    back_up(computer, progress, self.reply.clone());
                }
            }
            Action::ShowBackup(file) => open_backup(file, self.reply.clone()),
            Action::CloseBackup => self.open = None,
            Action::BringBack(folder) => self.bring_back(folder.as_deref()),
            Action::OpenMeasurements => {
                let file = measure::summary(&self.services.computer.dirs);
                match file.as_deref().and_then(Path::parent) {
                    Some(folder) if folder.is_dir() => self.open(folder),
                    _ => self.notice = Some(NOT_MEASURED.to_owned()),
                }
            }
            Action::CopyMeasurements => {
                let computer = self.services.computer.clone();
                read_measurements(computer, self.reply.clone());
            }
            Action::CopyOverview => {
                let apps = self.cards.iter().map(|card| {
                    let newest = latest_text(card.latest.as_ref());
                    let newest = newest.trim_start_matches("Newest: ").to_owned();
                    (card.info, card.installed.clone(), newest)
                });
                let hub = self.services.computer.hub.as_ref().map(|h| h.build);
                let installer = self.services.installer.clone();
                write_overview(installer, hub, apps.collect(), self.reply.clone());
            }
        }
    }

    /// The user's choices.
    fn prefs(&self) -> Prefs {
        *self.prefs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Follows the user's new choices and remembers them.
    fn set_prefs(&mut self, prefs: Prefs) {
        let before = std::mem::replace(
            &mut *self.prefs.lock().unwrap_or_else(PoisonError::into_inner),
            prefs,
        );
        look::change(&self.reply.ctx, &prefs);
        if before.system_frame != prefs.system_frame {
            let command = egui::ViewportCommand::Decorations(prefs.system_frame);
            self.reply.ctx.send_viewport_cmd(command);
        }
        if before.autostart != prefs.autostart {
            let services = self.services.clone();
            let program = services.computer.hub.as_ref().map(|h| h.program.clone());
            let reply = self.reply.clone();
            start_with_computer(services.installer, program, prefs.autostart, reply);
        }
        if before.measure != prefs.measure {
            let services = self.services.clone();
            let (prefs, reply) = (self.prefs.clone(), self.reply.clone());
            worker::allow_measuring(services.installer, services.computer, prefs, reply);
        }
        save_prefs(self.services.computer.clone(), self.prefs.clone());
    }

    /// Shows the report of a problem with `id` once it is put together.
    fn show_report(&mut self, id: AppId) {
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let Some(card) = self.card(id) else {
            return;
        };
        card.asking = Some(Question::Report);
        card.report = None;
        let newest = card.changes().first().map(|r| r.version.label());
        let (installer, computer) = (services.installer, services.computer);
        let message = card.message.clone();
        write_report(installer, computer, card.info, newest, message, reply);
    }

    /// Opens `projects` in their apps, and says which apps are missing.
    fn open_projects(&mut self, projects: &[Project]) {
        self.notice = None;
        let mut missing = Vec::new();
        for project in projects {
            let name = app(project.app).map_or("", |a| a.name);
            if !self.start_app(project.app, project.args()) && !missing.contains(&name) {
                missing.push(name);
            }
        }
        if !missing.is_empty() {
            let text = format!("Please install first: {}", missing.join(", "));
            self.notice = Some(text);
        }
    }

    /// Changes the user's collections of projects.
    fn change_collections(&self, change: impl FnOnce(&mut Settings) + Send + 'static) {
        change_collections(self.services.computer.clone(), change, self.reply.clone());
    }

    /// Starts the app `id` with `args`; `false` if it is not installed.
    fn start_app(&mut self, id: AppId, args: Vec<OsString>) -> bool {
        let platform = self.services.computer.env.platform;
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let Some(card) = self.card(id) else {
            return false;
        };
        if let Some(Installed::Installed { dir, .. }) = &card.installed {
            let program = dir.join(card.info.program(platform));
            let info = card.info;
            card.message = None;
            let (installer, computer) = (services.installer, services.computer);
            // Asked again each time: a second one ends at once.
            self.measuring = false;
            self.keep_measuring();
            start(installer, computer, info, program, args, reply);
            return true;
        }
        false
    }

    /// What the cards show about running and waiting installs.
    fn jobs(&self) -> Jobs<'_> {
        Jobs {
            running: self.job_view(),
            waiting: self.batch.as_ref().map_or(&[], |b| &b.waiting),
            chosen: self.chosen.as_deref(),
        }
    }

    /// The running job as the cards show it.
    fn job_view(&self) -> Option<JobView> {
        self.job.as_ref().map(|(id, progress)| JobView {
            id: *id,
            stage: progress.stage(),
            bytes: progress.bytes(),
            prompt: progress.prompt(),
        })
    }

    /// What has to go on even while the window is minimized: taking in results, which starts
    /// the next waiting update, looking for new builds, and guarding against closing.
    fn step(&mut self, ctx: &egui::Context) {
        show_in(self.prefs().language);
        let now = self.opened.elapsed().as_secs_f64();
        self.check_again(now);
        if let Some(next) = self.next_check() {
            ctx.request_repaint_after(Duration::from_secs_f64((next - now).max(0.0)));
        }
        self.drain();
        self.ask_for_missed();
        self.look_for_closed(now);
        self.tell_news(ctx);
        self.go_on_with_left();
        self.update_by_itself();
        self.keep_measuring();
        self.guard_close(ctx);
    }

    /// Lets Timesaver measure while the hub has a window, if the user wants that; the hub without
    /// one starts with the computer, and the measuring must not (owner). It starts again after an
    /// update of Timesaver: the install ends it, and nothing may start it before all installs are
    /// over.
    fn keep_measuring(&mut self) {
        const ID: AppId = AppId::Timesaver;
        let busy = self.closing
            || self.job.is_some()
            || !self.pending.is_empty()
            || !self.left.is_empty()
            || self.batch.as_ref().is_some_and(|b| !b.waiting.is_empty());
        let platform = self.services.computer.env.platform;
        let card = self.cards.iter().find(|c| c.info.id == ID);
        let installed = card.and_then(|c| c.installed.as_ref());
        let able = installed.is_some_and(|i| measure::program(i, platform).is_some());
        let wanted = !self.hidden && self.prefs().measure && able && !busy;
        if wanted && !self.measuring {
            let services = self.services.clone();
            worker::measure(services.installer, services.computer, self.reply.clone());
        }
        self.measuring = wanted;
    }

    /// Keeps the window open while files are being replaced; a download just stops.
    fn guard_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        // Whoever closes the window does not want further updates to start.
        self.left.clear();
        if let Some(batch) = &mut self.batch {
            batch.waiting.clear();
        }
        if let Some((_, progress)) = &self.job {
            progress.leave();
            if !matches!(progress.stage(), Stage::Downloading | Stage::Saving) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.notice = Some(NOT_NOW.to_owned());
            }
        }
    }

    /// Opens the install folder of `id` in the file manager.
    fn open_folder(&mut self, id: AppId) {
        let dir = self
            .cards
            .iter()
            .find(|c| c.info.id == id)
            .and_then(|c| match &c.installed {
                Some(Installed::Installed { dir, .. }) => Some(dir.clone()),
                _ => None,
            });
        if let Some(dir) = dir {
            self.open(&dir);
        }
    }

    /// Opens a folder in the file manager, or a web page in the browser.
    fn open(&mut self, what: impl AsRef<std::ffi::OsStr>) {
        let opener = match Platform::current() {
            // Only Windows' own: a file of that name may lie beside a hub in "Downloads".
            Platform::Windows => system_root().join("explorer.exe"),
            Platform::Linux => "xdg-open".into(),
        };
        match std::process::Command::new(opener).arg(what).spawn() {
            // Waited for off the UI thread, so no finished process is left behind.
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.notice = Some(format!("It could not be opened: {e}")),
        }
    }

    /// Asks for the screenshot once all checks answered (or waiting took too long).
    fn maybe_screenshot(&mut self, ctx: &egui::Context) {
        let ready = self
            .cards
            .iter()
            .chain(&self.own)
            .all(|c| c.installed.is_some() && c.latest.is_some());
        let Some(shot) = &mut self.screenshot else {
            return;
        };
        shot.waited += 1;
        shot.settled = if ready { shot.settled + 1 } else { 0 };
        // A few frames after the last result, so the layout has settled.
        if shot.settled > 2 || shot.waited > SCREENSHOT_MAX_FRAMES {
            if let Some(shot) = self.screenshot.take() {
                ctx.request_screenshot(shot.done);
            }
        }
        ctx.request_repaint();
    }
}

impl eframe::App for HubApp {
    /// Called before every `ui`, and alone while the window is minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        zone!("Results");
        self.step(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // It ends the frame before this one.
        frame_mark!();
        zone!("Window");
        show_in(self.prefs().language);
        let ctx = ui.ctx().clone();
        if self.job.is_some() {
            ctx.request_repaint_after(PROGRESS_INTERVAL);
        }
        if self.notice.is_some() || self.backup_result.is_some() {
            egui::Panel::bottom("notice").show(ui, |ui| {
                for text in self.backup_result.iter().chain(&self.notice) {
                    ui.label(tr(text));
                }
            });
        }
        let prefs = self.prefs();
        let mut actions = egui::Panel::top("header")
            .frame(look::background(ui.style()).inner_margin(0))
            .show_separator_line(false)
            .show(ui, |ui| {
                let jobs = self.jobs();
                let env = &self.services.computer.env;
                let frame = prefs.system_frame;
                header_ui(
                    ui,
                    &self.cards,
                    env,
                    jobs,
                    frame,
                    self.place,
                    self.hub_in_update_all(),
                )
            })
            .inner;
        if let (Some(own), Some(hub)) = (&self.own, &self.services.computer.hub) {
            let jobs = self.jobs();
            if hub_has_news(own, hub.build, jobs) {
                let env = &self.services.computer.env;
                let more = egui::Panel::top("hub update")
                    .show(ui, |ui| hub_update_ui(ui, own, hub.build, env, jobs))
                    .inner;
                actions.extend(more);
            }
        }
        let more = egui::CentralPanel::default()
            .frame(look::background(ui.style()))
            .show(ui, |ui| {
                let jobs = self.jobs();
                let computer = &self.services.computer;
                match self.place {
                    Place::Settings(page) => settings_ui(
                        ui,
                        Shown {
                            page,
                            prefs,
                            cards: &self.cards,
                            env: &computer.env,
                            build: computer.hub.as_ref().map(|h| h.build),
                            space: self.space.as_ref(),
                            busy: jobs.running.is_some(),
                            job: jobs.running,
                            backups: self.backups.as_ref(),
                            open: self.open.as_ref(),
                        },
                    ),
                    Place::Projects => projects_ui(ui, self.projects.as_ref(), jobs.running),
                    Place::Guide(chapter) => guide_ui(ui, chapter),
                    Place::Apps => hub_ui(ui, &self.cards, &computer.env, jobs, prefs),
                }
            })
            .inner;
        actions.extend(more);
        for action in actions {
            self.execute(action);
        }
        if !self.prefs().system_frame {
            window_bar::frame(ui);
        }
        self.maybe_screenshot(&ctx);
    }
}

#[cfg(test)]
mod tests;
