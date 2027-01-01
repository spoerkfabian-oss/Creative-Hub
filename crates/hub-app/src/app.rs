//! The hub window: holds the cards, takes in background results and executes actions.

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
use crate::job::{Installer, JobError, Progress, Stage};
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

    /// Starts the updated hub and leaves the waiting updates to it. The job goes on: nothing
    /// else may start before the new hub does.
    fn restart(&mut self) {
        // Nobody can take them out here any more; they come back if the new hub does not start.
        let waiting = self.batch.as_mut().map(|b| std::mem::take(&mut b.waiting));
        self.left = waiting.unwrap_or_default();
        // Updates that wait until their app is closed would be lost with this hub.
        let pending = self.pending.iter();
        let pending = pending.filter(|p| !p.new && p.older.is_none());
        let all = pending.map(|p| p.id).chain(self.left.iter().copied());
        let (services, reply) = (self.services.clone(), self.reply.clone());
        restart_hub(services.installer, services.computer, all.collect(), reply);
    }

    /// Makes room for the next job and starts it if "Update all" runs.
    fn job_ended(&mut self, updated: bool) {
        let hub = self.job.take().is_some_and(|(id, _)| id == AppId::Hub);
        if let (true, Some(batch)) = (hub, &mut self.batch) {
            batch.waiting.append(&mut self.left);
        }
        self.notice = None;
        if let Some(batch) = &mut self.batch {
            if updated {
                batch.updated += 1;
            } else {
                batch.failed += 1;
            }
        }
        self.next_in_batch();
    }

    /// Starts the next waiting update; after the last one the window says how it went.
    fn next_in_batch(&mut self) {
        while let Some(batch) = &mut self.batch {
            if batch.waiting.is_empty() {
                self.notice = Some(batch.summary());
                self.batch = None;
                return;
            }
            let id = batch.waiting.remove(0);
            self.start_job(id);
            if self.job.is_some() {
                return;
            }
            // Its release is gone since the last check; the card says so.
            if let Some(batch) = &mut self.batch {
                batch.failed += 1;
            }
        }
    }

    /// Updates the hub and every app that has an update, one after the other. The hub comes
    /// first: it starts again and goes on with the others ([`HubApp::go_on_with_left`]).
    fn update_all(&mut self) {
        if self.job.is_some() {
            return;
        }
        self.left.clear();
        let env = &self.services.computer.env;
        let updates = self.cards.iter();
        // An app that waits already may wait for an older build.
        let updates = updates.filter(|c| c.closing.is_none() && c.in_update_all(env));
        let hub = self.hub_in_update_all().then_some(AppId::Hub);
        let waiting = hub.into_iter().chain(updates.map(|c| c.info.id)).collect();
        self.start_batch(waiting, false, false);
    }

    /// Whether "Update all" updates the hub too.
    fn hub_in_update_all(&self) -> bool {
        let computer = &self.services.computer;
        let own = self.own.as_ref().zip(computer.hub.as_ref());
        own.is_some_and(|(own, hub)| hub_in_update_all(own, hub.build, &computer.env))
    }

    /// Goes on with "Update all" after the hub's own update, once all answers are there.
    fn go_on_with_left(&mut self) {
        let busy = self.job.is_some() || self.batch.is_some() || self.closing;
        if self.left.is_empty() || busy || self.unanswered > 0 {
            return;
        }
        let left = std::mem::take(&mut self.left);
        let env = &self.services.computer.env;
        let cards = self.cards.iter().filter(|c| left.contains(&c.info.id));
        let unknown = cards.clone().any(|c| matches!(c.latest, Some(Err(_))));
        let updates = cards.filter(|c| c.closing.is_none() && c.in_update_all(env));
        let waiting = updates.map(|c| c.info.id).collect();
        self.start_batch(waiting, false, false);
        if unknown && self.batch.is_none() {
            self.notice = Some(NOT_ALL.to_owned());
        }
    }

    /// Installs the chosen apps, one after the other.
    fn install_chosen(&mut self) {
        if self.job.is_some() {
            return;
        }
        let chosen = self.chosen.take().unwrap_or_default();
        let env = &self.services.computer.env;
        let apps = self.cards.iter().filter(|c| c.can_install(env));
        let apps = apps.map(|c| c.info.id).filter(|id| chosen.contains(id));
        let waiting = apps.collect();
        self.start_batch(waiting, true, false);
    }

    /// Installs the newest releases of the apps `waiting`; `new`: they are not installed yet;
    /// `auto`: nobody clicked.
    fn start_batch(&mut self, waiting: Vec<AppId>, new: bool, auto: bool) {
        if waiting.is_empty() {
            return;
        }
        self.notice = None;
        self.batch = Some(Batch {
            waiting,
            new,
            auto,
            ..Batch::default()
        });
        self.next_in_batch();
    }

    /// Whether an automatic update of `id` runs or waits.
    fn updates_by_itself(&self, id: AppId) -> bool {
        let started = self.installing.iter().chain(&self.pending);
        let batch = self.batch.as_ref();
        started.into_iter().any(|p| p.id == id && p.auto)
            || batch.is_some_and(|b| b.auto && b.waiting.contains(&id))
    }

    /// Stops the download of `id`, or takes it out of the waiting updates.
    fn cancel(&mut self, id: AppId) {
        match &self.job {
            Some((running, progress)) if *running == id => progress.cancel(),
            _ => {
                if let Some(batch) = &mut self.batch {
                    batch.waiting.retain(|w| *w != id);
                }
                self.forget_pending(id);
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

    /// Makes `progress` the running job if nothing else runs. The job counts as the hub's own.
    fn start_backup(&mut self, progress: Progress) -> Option<Arc<Progress>> {
        if self.job.is_some() || self.batch.is_some() {
            return None;
        }
        self.notice = None;
        let progress = Arc::new(progress);
        self.job = Some((AppId::Hub, progress.clone()));
        Some(progress)
    }

    /// Packs `project` into a zip file in `folder`.
    fn pack_into(&mut self, project: Project, folder: PathBuf) {
        let Some(progress) = self.start_backup(Progress::default()) else {
            self.notice = Some("Please wait until the other work is finished".to_owned());
            return;
        };
        progress.set_saving(true);
        let computer = self.services.computer.clone();
        pack_project(computer, project, folder, progress, self.reply.clone());
    }

    /// Lets the user choose a folder for backups or one more to back up.
    fn choose_backup_folder(&mut self, wanted: Wanted) {
        let services = self.services.clone();
        choose_backup_folder(
            services.pick_folder,
            services.computer,
            wanted,
            self.reply.clone(),
        );
    }

    /// Brings back the part of the shown backup with this `folder`, or all parts.
    fn bring_back(&mut self, folder: Option<&str>) {
        let Some(OpenBackup {
            file,
            contents: Ok(contents),
        }) = self.open.clone()
        else {
            return;
        };
        let wanted = contents.parts.into_iter();
        let wanted = wanted.filter(|p| folder.is_none_or(|f| p.folder == f));
        let wanted: Vec<_> = wanted.collect();
        if let Some(progress) = self.start_backup(Progress::restoring()) {
            let (services, reply) = (self.services.clone(), self.reply.clone());
            let (installer, computer) = (services.installer, services.computer);
            bring_back(installer, computer, file, wanted, progress, reply);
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

    /// Checks everything again, unless something is being installed.
    fn refresh(&mut self) {
        if self.job.is_some() {
            return;
        }
        for card in self.cards.iter_mut().chain(&mut self.own) {
            card.installed = None;
            card.latest = None;
            card.message = None;
            card.asking = None;
        }
        self.notice = None;
        self.unanswered += self.services.computer.checked().count();
        refresh(
            self.services.source.clone(),
            self.services.computer.clone(),
            self.reply.clone(),
        );
    }

    /// Tells the user on the desktop about new builds, once all answers are there and unless
    /// the user has the window in front.
    fn tell_news(&mut self, ctx: &egui::Context) {
        if self.unanswered > 0 {
            return;
        }
        let env = &self.services.computer.env;
        let mut news = Vec::new();
        let mut builds = Vec::new();
        for card in self.cards.iter().chain(&self.own) {
            let id = card.info.id;
            let Some(build) = card.new_build(env) else {
                continue;
            };
            // What is updated without a click needs no message, unless that did not work.
            let by_itself =
                card.auto && card.in_update_all(env) && self.tried.get(&id) != Some(&build);
            let running = self.job.as_ref().is_some_and(|(job, _)| *job == id);
            let waiting = self.batch.as_ref().is_some_and(|b| b.waiting.contains(&id));
            if by_itself || running || waiting {
                continue;
            }
            if self.known.insert(id, build) != Some(build) {
                news.push(format!("{} build {build}", card.info.name));
                builds.push((id, build));
            }
        }
        if !builds.is_empty() {
            save_told(self.services.computer.clone(), builds);
        }
        let seen = |i: &egui::InputState| i.raw.focused && i.raw.viewport().minimized != Some(true);
        let in_front = !self.hidden && ctx.input(seen);
        if news.is_empty() || in_front || !self.prefs().messages {
            return;
        }
        let attention = egui::UserAttentionType::Informational;
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(attention));
        let title = format!("New: {}", news.join(", "));
        tell(
            self.services.installer.clone(),
            tr(&title),
            tr(OPEN_THE_HUB),
        );
    }

    /// When to ask for new releases again, in seconds since `opened` (`None` = never).
    fn next_check(&self) -> Option<f64> {
        Some(self.last_check + self.prefs().check.seconds()?)
    }

    /// Asks for new releases if the last time is long ago; `now`: seconds since `opened`.
    fn check_again(&mut self, now: f64) {
        if self.next_check().is_some_and(|next| now >= next) {
            self.last_check = now;
            self.unanswered += self.services.computer.checked().count();
            let services = &self.services;
            check_releases(
                services.source.clone(),
                &services.computer,
                self.reply.clone(),
            );
        }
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

    /// Starts the updates for which the user wants no click, each build once: whoever cancels
    /// one is not asked again and again.
    fn update_by_itself(&mut self) {
        if self.job.is_some() || self.batch.is_some() || self.closing || self.unanswered > 0 {
            return;
        }
        let env = &self.services.computer.env;
        let mut waiting = Vec::new();
        for card in self.cards.iter().filter(|c| c.auto && c.in_update_all(env)) {
            let (id, build) = (card.info.id, card.new_build(env));
            let free = card.asking.is_none() && card.closing.is_none();
            if let (Some(build), true) = (build, free) {
                if self.tried.insert(id, build) != Some(build) {
                    waiting.push(id);
                }
            }
        }
        self.start_batch(waiting, false, true);
    }

    /// Asks once for the builds between the installed and the newest one, to show what is new
    /// in them too.
    fn ask_for_missed(&mut self) {
        let env = &self.services.computer.env;
        for card in self.cards.iter().chain(&self.own) {
            let (Some(newest), Some(Installed::Installed { build, .. })) =
                (card.new_build(env), &card.installed)
            else {
                continue;
            };
            let id = card.info.id;
            let missed = build.is_some_and(|b| b + 1 < newest);
            if missed && self.listed.insert(id, newest) != Some(newest) {
                let source = self.services.source.clone();
                list_builds(source, card.info, self.reply.clone());
            }
        }
    }

    /// Looks now and then whether the apps that installs wait for are closed.
    fn look_for_closed(&mut self, now: f64) {
        if self.pending.is_empty() || self.job.is_some() {
            return;
        }
        if now >= self.next_look {
            self.next_look = now + CLOSED_INTERVAL;
            for card in &self.cards {
                if self.pending.iter().any(|p| p.id == card.info.id) {
                    let services = self.services.clone();
                    let (installer, computer) = (services.installer, services.computer);
                    look_closed(installer, computer, card.info, self.reply.clone());
                }
            }
        }
        let wait = Duration::from_secs_f64((self.next_look - now).max(0.0));
        self.reply.ctx.request_repaint_after(wait);
    }

    /// Goes on with the install of `id` that waited until the app was closed, if it still makes
    /// sense.
    fn go_on(&mut self, id: AppId) {
        let Some(at) = self.pending.iter().position(|p| p.id == id) else {
            return;
        };
        let (new, older) = (self.pending[at].new, self.pending[at].older.clone());
        let env = self.services.computer.env.clone();
        let Some(card) = self.card(id) else {
            return;
        };
        // Only the user answers the card's question, and without a release nothing is known.
        if card.asking.is_some() || !matches!(card.latest, Some(Ok(_))) {
            return;
        }
        let wanted = match (new, &older) {
            (true, _) => card.can_install(&env),
            (false, Some(_)) => card.can_go_back(),
            (false, None) => card.can_update(&env),
        };
        if !wanted {
            // Removed or updated in another way meanwhile.
            self.forget_pending(id);
            return;
        }
        match older {
            Some((release, skip)) => self.start_install(id, release, Some(skip)),
            None => self.start_job(id),
        }
    }

    /// Lets the install of `id` wait no longer.
    fn forget_pending(&mut self, id: AppId) {
        self.pending.retain(|p| p.id != id);
        if let Some(card) = self.card(id) {
            card.closing = None;
        }
    }

    /// Installs or updates `id` in the background, unless a job runs already. A folder the user
    /// had to be asked for counts as allowed only if the card asked.
    fn start_job(&mut self, id: AppId) {
        if let Some(Ok(release)) = self.card(id).and_then(|c| c.latest.clone()) {
            self.start_install(id, release, None);
        }
    }

    /// Installs the older `build` of `id`, and remembers that the newest one is not wanted.
    fn go_back(&mut self, id: AppId, build: u64) {
        let env = self.services.computer.env.clone();
        let Some(card) = self.card(id).filter(|c| c.can_go_back()) else {
            return;
        };
        let older = card.older_builds(&env);
        let chosen = older.into_iter().find(|r| r.version.build == Some(build));
        let newest = card.builds.iter().flatten().filter_map(|r| r.version.build);
        if let (Some(release), skip) = (chosen.cloned(), newest.max()) {
            self.start_install(id, release, skip);
        }
    }

    /// Installs `release` of `id` unless a job runs already; `skip`: the build the user does not
    /// want.
    fn start_install(&mut self, id: AppId, release: Release, skip: Option<u64>) {
        if self.job.is_some() {
            return;
        }
        // An automatic update that waited stays one.
        let auto = self.batch.as_ref().is_some_and(|b| b.auto)
            || self.pending.iter().any(|p| p.id == id && p.auto);
        self.forget_pending(id);
        if let (None, Some(build)) = (skip, release.version.build) {
            self.tried.insert(id, build);
        }
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let Some(card) = self.card(id) else {
            return;
        };
        card.message = None;
        let asked = std::mem::take(&mut card.asking);
        let agreed = card
            .folder_to_ask_for()
            .filter(|_| asked == Some(Question::Replace));
        let agreed = agreed.map(Path::to_path_buf);
        let info = card.info;
        let new = card.installed == Some(Installed::NotInstalled);
        let progress = Arc::new(Progress::default());
        self.job = Some((id, progress.clone()));
        let older = skip.map(|build| (release.clone(), build));
        self.installing = Some(Pending {
            id,
            new,
            older,
            auto,
        });
        let (installer, computer) = (services.installer, services.computer);
        if id == AppId::Hub {
            update_hub(installer, computer, release, progress, reply);
        } else {
            let decision = Decision { agreed, skip };
            install(
                installer, computer, info, release, progress, decision, reply,
            );
        }
    }

    /// Removes `id` in the background if its card asked for it, unless a job runs already.
    fn start_removal(&mut self, id: AppId) {
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let busy = self.job.is_some();
        let Some(card) = self.card(id).filter(|c| !busy && c.can_remove()) else {
            return;
        };
        if card.asking.take() != Some(Question::Remove) {
            return;
        }
        card.message = None;
        let info = card.info;
        self.forget_pending(id);
        self.job = Some((id, Arc::new(Progress::removal())));
        remove(services.installer, services.computer, info, reply);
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
            Platform::Windows => "explorer",
            Platform::Linux => "xdg-open",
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
mod tests {

    use hub_core::backup::{Contents, UserDirs};
    use hub_core::catalog::AppInfo;
    use hub_core::install::{Env, InstallKind};
    use hub_core::prefs::{CheckEvery, Mode};

    use super::*;
    use crate::computer::OwnCopy;
    use crate::job::JobError;
    use crate::view::tests::{env, portable, release, APP};

    /// Never answers with anything but "no release yet"; installs nothing.
    struct Nothing;

    impl ReleaseSource for Nothing {
        fn latest(&self, _repo: &str) -> Result<Release, FetchError> {
            Err(FetchError::NoRelease)
        }

        fn all(&self, _repo: &str) -> Result<Vec<Release>, FetchError> {
            Ok([42, 41, 40].map(|b| release(Some(b), None)).to_vec())
        }
    }

    impl Installer for Nothing {
        fn install(
            &self,
            _: &Computer,
            app: &'static AppInfo,
            _: &Release,
            progress: &Progress,
        ) -> Result<(), JobError> {
            progress.begin_install(false)?;
            if app.id == AppId::Hub {
                return Ok(());
            }
            Err(JobError::Running("Musiton.exe".to_owned()))
        }

        fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
            Ok(())
        }

        fn start(&self, program: &Path) -> std::io::Result<()> {
            if program.ends_with("creative-hub.exe") {
                return Ok(());
            }
            Err(std::io::Error::other("no"))
        }

        fn run_app(
            &self,
            program: &Path,
            _: &[OsString],
            _: Option<&Path>,
        ) -> std::io::Result<bool> {
            self.start(program).map(|()| false)
        }

        fn system_name(&self) -> String {
            "Test OS".to_owned()
        }

        fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
            true
        }

        fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn tell(&self, _: &str, _: &str) {}
    }

    /// Installs without a problem.
    struct Works;

    impl Installer for Works {
        fn install(
            &self,
            _: &Computer,
            _: &'static AppInfo,
            _: &Release,
            _: &Progress,
        ) -> Result<(), JobError> {
            Ok(())
        }

        fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
            Ok(())
        }

        fn start(&self, _: &Path) -> std::io::Result<()> {
            Ok(())
        }

        fn run_app(
            &self,
            program: &Path,
            _: &[OsString],
            _: Option<&Path>,
        ) -> std::io::Result<bool> {
            self.start(program).map(|()| false)
        }

        fn system_name(&self) -> String {
            "Test OS".to_owned()
        }

        fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
            true
        }

        fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn tell(&self, _: &str, _: &str) {}
    }

    /// Hands on what is told on the desktop.
    struct Teller(mpsc::Sender<String>);

    impl Installer for Teller {
        fn install(
            &self,
            _: &Computer,
            _: &'static AppInfo,
            _: &Release,
            _: &Progress,
        ) -> Result<(), JobError> {
            Err(JobError::Cancelled)
        }

        fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
            Ok(())
        }

        fn start(&self, _: &Path) -> std::io::Result<()> {
            Ok(())
        }

        fn run_app(
            &self,
            program: &Path,
            _: &[OsString],
            _: Option<&Path>,
        ) -> std::io::Result<bool> {
            self.start(program).map(|()| false)
        }

        fn system_name(&self) -> String {
            "Test OS".to_owned()
        }

        fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
            true
        }

        fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn tell(&self, title: &str, _: &str) {
            self.0.send(title.to_owned()).unwrap();
        }
    }

    /// A window with one card, Musiton, installed with build 41 while 42 is out.
    fn app(tmp: &tempfile::TempDir) -> HubApp {
        let settings = tmp.path().join("settings.json");
        let services = Services {
            source: Arc::new(Nothing),
            computer: Arc::new(Computer::new(env(), None, settings)),
            installer: Arc::new(Nothing),
            pick_folder: Arc::new(|_| None),
        };
        let mut app = HubApp::new(services, egui::Context::default());
        app.cards = vec![AppCard {
            info: &APP,
            installed: Some(portable(Some(41))),
            latest: Some(Ok(release(Some(42), None))),
            message: Some("old".to_owned()),
            asking: None,
            builds: None,
            skipped: None,
            closing: None,
            report: None,
            auto: false,
        }];
        // The results of the first check are not wanted here.
        let (tx, rx) = mpsc::channel();
        app.reply.tx = tx;
        app.rx = rx;
        app.unanswered = 0;
        app
    }

    /// Waits for the next result and takes it in.
    fn take_next(app: &mut HubApp) {
        let msg = app.rx.recv().unwrap();
        app.reply.tx.send(msg).unwrap();
        app.drain();
    }

    #[test]
    fn refresh_sets_every_card_back_to_checking() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.notice = Some("old".to_owned());
        app.execute(Action::Refresh);
        let card = &app.cards[0];
        assert!(card.installed.is_none() && card.latest.is_none());
        assert_eq!((&card.message, &app.notice), (&None, &None));
    }

    #[test]
    fn a_job_runs_alone_and_its_problem_lands_on_the_card() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.execute(Action::Update(AppId::Musiton));
        assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Musiton));
        assert_eq!(app.cards[0].message, None);
        // Neither a check nor a second job starts meanwhile.
        let progress = app.job.as_ref().unwrap().1.clone();
        app.execute(Action::Refresh);
        app.execute(Action::Install(AppId::Musiton));
        assert!(app.cards[0].latest.is_some());
        assert!(Arc::ptr_eq(&progress, &app.job.as_ref().unwrap().1));
        while app.job.is_some() {
            take_next(&mut app);
        }
        assert_eq!(app.cards[0].closing.as_deref(), Some("Musiton.exe"));
    }

    #[test]
    fn a_program_that_does_not_start_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.execute(Action::Start(AppId::Musiton));
        take_next(&mut app);
        let message = app.cards[0].message.as_deref();
        assert_eq!(message, Some("The app could not be started: no"));
    }

    #[test]
    fn a_chosen_folder_is_updated_only_after_the_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        let dir = tmp.path().join("own");
        let chosen = Installed::Installed {
            dir: dir.clone(),
            build: Some(41),
            kind: InstallKind::ChosenFolder,
        };
        app.cards[0].installed = Some(chosen);
        let computer = app.services.computer.clone();
        computer.store().change(|s| s.set_folder(id, dir)).unwrap();

        app.execute(Action::UpdateAll);
        app.execute(Action::Update(id));
        assert!(app.job.is_none() && app.cards[0].asking == Some(Question::Replace));
        app.execute(Action::Decline(id));
        assert_eq!(app.cards[0].asking, None);

        app.execute(Action::Update(id));
        app.execute(Action::ConfirmUpdate(id));
        assert_eq!(app.cards[0].asking, None);
        while app.job.is_some() {
            take_next(&mut app);
        }
        assert!(computer.store().settings().folder_agreed(id));
    }

    #[test]
    fn an_app_is_removed_only_after_the_answer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        let remove = [Action::Remove(id), Action::ConfirmRemove(id)];
        // A portable copy is not removed at all.
        remove.iter().for_each(|action| app.execute(action.clone()));
        assert!(app.job.is_none());
        app.cards[0].asking = None;
        app.cards[0].installed = Some(Installed::Installed {
            dir: tmp.path().to_path_buf(),
            build: Some(41),
            kind: InstallKind::Setup,
        });
        app.execute(Action::ConfirmRemove(id));
        assert!(app.job.is_none(), "nobody asked");
        remove.iter().for_each(|action| app.execute(action.clone()));
        assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Removing));
        // The window stays open, and nothing else starts. The answer waits until then.
        let answers = std::mem::replace(&mut app.rx, mpsc::channel().1);
        let commands = minimized_round(&mut app, true);
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        app.rx = answers;
        while app.job.is_some() {
            take_next(&mut app);
        }
        assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
        assert_eq!(app.cards[0].message, None);
    }

    /// Runs what waits for the background until no job runs.
    fn finish(app: &mut HubApp) {
        while app.job.is_some() {
            take_next(app);
        }
    }

    #[test]
    fn an_install_goes_on_when_the_app_is_closed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        for older in [false, true] {
            app.services.installer = Arc::new(Nothing);
            if older {
                app.execute(Action::ShowOlder(id));
                take_next(&mut app);
                app.execute(Action::InstallOlder(id, 40));
            } else {
                app.execute(Action::Update(id));
            }
            finish(&mut app);
            assert_eq!(app.cards[0].closing.as_deref(), Some("Musiton.exe"));
            assert_eq!(app.cards[0].message, None);
            app.cards[0].installed = Some(portable(Some(41)));

            app.services.installer = Arc::new(Works);
            app.reply.tx.send(Msg::Closed(id, false)).unwrap();
            app.drain();
            assert!(app.job.is_none(), "still open");
            // "Update all" does not take the place of what waits.
            app.execute(Action::UpdateAll);
            assert!(app.job.is_none());
            // Nor does an open question count as a yes.
            app.cards[0].asking = Some(Question::Replace);
            app.reply.tx.send(Msg::Closed(id, true)).unwrap();
            app.drain();
            assert!(app.job.is_none() && app.pending.len() == 1);
            app.cards[0].asking = None;
            app.reply.tx.send(Msg::Closed(id, true)).unwrap();
            app.drain();
            assert!(app.pending.is_empty() && app.cards[0].closing.is_none());
            finish(&mut app);
            // The job looked at the computer again, so it ran.
            assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
            assert_eq!(app.cards[0].message, None);
            assert_eq!(app.cards[0].skipped, older.then_some(42));
            app.cards[0].installed = Some(portable(Some(41)));
        }
    }

    #[test]
    fn a_waiting_install_can_be_cancelled() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        app.execute(Action::Update(id));
        finish(&mut app);
        assert_eq!(app.pending.len(), 1);
        // The look finds the app gone: there is nothing left to update.
        app.look_for_closed(app.next_look);
        while !app.pending.is_empty() {
            take_next(&mut app);
        }
        assert!(app.job.is_none() && app.cards[0].closing.is_none());

        app.cards[0].installed = Some(portable(Some(41)));
        app.execute(Action::Update(id));
        finish(&mut app);
        app.execute(Action::Cancel(id));
        assert!(app.pending.is_empty() && app.cards[0].closing.is_none());
        app.reply.tx.send(Msg::Closed(id, true)).unwrap();
        app.drain();
        assert!(app.job.is_none());
    }

    #[test]
    fn a_report_is_shown_and_copied() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        app.services.installer = Arc::new(Works);
        // It ends with an error; the card says so.
        app.execute(Action::Start(id));
        take_next(&mut app);
        let message = "Musiton ended with an error";
        assert_eq!(app.cards[0].message.as_deref(), Some(message));
        app.execute(Action::ShowReport(id));
        assert_eq!(app.cards[0].asking, Some(Question::Report));
        take_next(&mut app);
        let report = app.cards[0].report.clone().unwrap();
        assert!(report.contains(message) && report.contains("System: Test OS"));
        app.execute(Action::CopyReport(id));
        assert_eq!((app.cards[0].asking, &app.cards[0].report), (None, &None));
        assert!(app.notice.is_some());
    }

    #[test]
    fn a_build_is_installed_by_itself_only_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        app.unanswered = 0;
        app.update_by_itself();
        assert!(app.job.is_none(), "not chosen");
        app.execute(Action::ChangeAuto(id));
        app.update_by_itself();
        assert!(app.job.is_some());
        finish(&mut app);
        app.cards[0].installed = Some(portable(Some(41)));
        app.execute(Action::Cancel(id));
        app.update_by_itself();
        assert!(app.job.is_none(), "the user cancelled it");
        app.cards[0].latest = Some(Ok(release(Some(43), None)));
        app.update_by_itself();
        assert!(app.job.is_some(), "a newer build");
        finish(&mut app);
        while !app.services.computer.store().settings().auto(id) {
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_removed_app_does_not_come_back_by_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.cards[0].auto = true;
        // Nothing is installed on this computer any more, although the card still says so.
        let next = app.next_check().unwrap();
        app.check_again(next);
        let source = crate::view::tests::release(Some(43), None);
        let id = AppId::Musiton;
        while app.unanswered > 0 {
            take_next(&mut app);
        }
        assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
        app.cards[0].latest = Some(Ok(source));
        app.update_by_itself();
        assert!(app.job.is_none() && !app.tried.contains_key(&id));
    }

    #[test]
    fn a_cancelled_update_does_not_start_by_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        app.execute(Action::Update(id));
        finish(&mut app);
        app.cards[0].installed = Some(portable(Some(41)));
        app.execute(Action::ChangeAuto(id));
        assert_eq!(
            app.pending.len(),
            1,
            "the user's own update goes on waiting"
        );
        app.execute(Action::Cancel(id));
        app.update_by_itself();
        assert!(app.job.is_none() && app.pending.is_empty());
    }

    #[test]
    fn switching_automatic_updates_off_stops_the_waiting_one() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        app.execute(Action::ChangeAuto(id));
        app.tell_news(&egui::Context::default());
        assert!(app.known.is_empty(), "it will be updated without a click");
        app.update_by_itself();
        finish(&mut app);
        assert!(app.pending[0].auto);
        app.cards[0].installed = Some(portable(Some(41)));
        app.tell_news(&egui::Context::default());
        assert_eq!(app.known.get(&id), Some(&42), "it did not work: told");
        app.execute(Action::ChangeAuto(id));
        assert!(app.pending.is_empty() && app.cards[0].closing.is_none());
    }

    #[test]
    fn a_refused_install_is_not_started_again_after_a_restart() {
        /// The user refuses the password.
        struct Refused;
        impl Installer for Refused {
            fn install(
                &self,
                _: &Computer,
                _: &'static AppInfo,
                _: &Release,
                progress: &Progress,
            ) -> Result<(), JobError> {
                progress.begin_install(true)?;
                Err(JobError::Other("refused".to_owned()))
            }
            fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
                Ok(())
            }
            fn start(&self, _: &Path) -> std::io::Result<()> {
                Ok(())
            }
            fn run_app(&self, _: &Path, _: &[OsString], _: Option<&Path>) -> std::io::Result<bool> {
                Ok(true)
            }
            fn system_name(&self) -> String {
                String::new()
            }
            fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
                true
            }
            fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
                Ok(())
            }

            fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
                Ok(())
            }

            fn tell(&self, _: &str, _: &str) {}
        }
        let tmp = tempfile::tempdir().unwrap();
        let mut first = app(&tmp);
        first.services.installer = Arc::new(Refused);
        first.execute(Action::Update(AppId::Musiton));
        finish(&mut first);
        let again = app(&tmp);
        assert_eq!(again.tried.get(&AppId::Musiton), Some(&42));
    }

    #[test]
    fn missed_builds_are_asked_for_once() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.ask_for_missed();
        assert!(app.listed.is_empty(), "41 to 42 misses nothing");
        app.cards[0].installed = Some(portable(Some(39)));
        app.ask_for_missed();
        take_next(&mut app);
        assert_eq!(app.cards[0].builds.as_ref().map(Vec::len), Some(3));
        let newest = || Msg::Latest(AppId::Musiton, Ok(release(Some(42), None)));
        app.reply.tx.send(newest()).unwrap();
        app.drain();
        assert_eq!(app.listed.len(), 1, "they are known");
        // After a failed answer only the next check asks again.
        app.cards[0].builds = None;
        app.ask_for_missed();
        assert!(app.rx.try_recv().is_err());
        app.reply.tx.send(newest()).unwrap();
        app.drain();
        assert!(app.listed.is_empty());
    }

    #[test]
    fn the_chosen_apps_are_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        app.services.installer = Arc::new(Works);
        app.cards[0].installed = Some(Installed::NotInstalled);
        app.execute(Action::ChooseApps);
        assert_eq!(app.chosen.as_deref(), Some(&[id][..]));
        app.execute(Action::Choose(id));
        assert_eq!(app.chosen.as_deref(), Some(&[][..]));
        app.execute(Action::Choose(id));
        app.execute(Action::InstallChosen);
        assert!(app.chosen.is_none() && app.job.is_some());
        finish(&mut app);
        assert_eq!(app.notice.as_deref(), Some("1 app installed"));
    }

    #[test]
    fn after_going_back_the_newest_build_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let id = AppId::Musiton;
        app.services.installer = Arc::new(Works);
        app.execute(Action::InstallOlder(id, 40));
        assert!(app.job.is_none(), "the builds are not known yet");
        app.execute(Action::ShowOlder(id));
        take_next(&mut app);
        app.execute(Action::InstallOlder(id, 42));
        assert!(app.job.is_none(), "not an older one");
        app.execute(Action::InstallOlder(id, 40));
        while app.job.is_some() {
            take_next(&mut app);
        }
        assert_eq!(app.cards[0].skipped, Some(42));
        app.cards[0].installed = Some(portable(Some(40)));
        app.execute(Action::UpdateAll);
        assert!(app.job.is_none());
        // It is remembered, and a click on the card's own button still updates.
        let settings = tmp.path().join("settings.json");
        let store = hub_core::settings::Store::load(settings);
        assert_eq!(store.settings().skipped(id), Some(42));
        app.execute(Action::Update(id));
        assert!(app.job.is_some());
    }

    #[test]
    fn only_an_open_list_without_builds_can_fail() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let mut fail = |asking, builds: Option<Vec<Release>>| {
            app.cards[0].asking = asking;
            app.cards[0].builds = builds;
            app.cards[0].message = None;
            let msg = Msg::Builds(AppId::Musiton, Err(FetchError::RateLimited));
            app.reply.tx.send(msg).unwrap();
            app.drain();
            (app.cards[0].asking, app.cards[0].message.is_some())
        };
        let older = Some(Question::Older);
        assert_eq!(fail(older, None), (None, true));
        assert_eq!(fail(older, Some(Vec::new())), (older, false));
        assert_eq!(fail(None, None), (None, false));
    }

    #[test]
    fn the_chosen_look_is_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        assert_eq!(app.reply.ctx.theme(), egui::Theme::Dark);
        let light = Prefs {
            mode: Mode::Light,
            ..Prefs::default()
        };
        app.execute(Action::SetPrefs(light));
        assert_eq!(app.reply.ctx.theme(), egui::Theme::Light);
        while app.services.computer.store().settings().prefs() != light {
            std::thread::yield_now();
        }

        let again = HubApp::new(app.services, egui::Context::default());
        assert_eq!(again.reply.ctx.theme(), egui::Theme::Light);
    }

    #[test]
    fn the_settings_page_opens_counts_and_copies() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.execute(Action::OpenSettings(Page::Storage));
        assert_eq!(app.place, Place::Settings(Page::Storage));
        take_next(&mut app);
        assert_eq!(app.space.as_ref().map(|s| s.downloads), Some(0));
        app.execute(Action::DeleteDownloads);
        assert!(app.space.is_none());
        take_next(&mut app);
        assert!(app.space.is_some());
        app.execute(Action::CopyOverview);
        take_next(&mut app);
        assert_eq!(app.notice.as_deref(), Some(COPIED));
        app.execute(Action::GoBack);
        assert_eq!(app.place, Place::Apps);
    }

    /// Hands on what is started, and with what.
    struct Starts(mpsc::Sender<(PathBuf, Vec<OsString>)>);

    impl Installer for Starts {
        fn install(
            &self,
            _: &Computer,
            _: &'static AppInfo,
            _: &Release,
            _: &Progress,
        ) -> Result<(), JobError> {
            Ok(())
        }

        fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
            Ok(())
        }

        fn start(&self, _: &Path) -> std::io::Result<()> {
            Ok(())
        }

        fn run_app(
            &self,
            program: &Path,
            args: &[OsString],
            _: Option<&Path>,
        ) -> std::io::Result<bool> {
            self.0.send((program.to_owned(), args.to_vec())).unwrap();
            Ok(true)
        }

        fn system_name(&self) -> String {
            "Test OS".to_owned()
        }

        fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
            true
        }

        fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn measure(&self, program: &Path, on: bool) -> std::io::Result<()> {
            let args = vec![on.to_string().into()];
            self.0.send((program.to_owned(), args)).unwrap();
            Ok(())
        }

        fn tell(&self, _: &str, _: &str) {}
    }

    #[test]
    fn ungine_starts_with_its_terrain_window() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, started) = mpsc::channel();
        let mut app = app(&tmp);
        app.services.installer = Arc::new(Starts(tx));
        app.cards = vec![AppCard {
            installed: Some(portable(Some(77))),
            ..AppCard::checking(hub_core::catalog::app(AppId::Ungine).unwrap())
        }];
        app.execute(Action::OpenTerrain);
        let (program, args) = started.recv().unwrap();
        assert!(program.ends_with("UngineEditor.exe"), "{program:?}");
        assert_eq!(args, ["--window", "terrain"]);
    }

    #[test]
    fn timesaver_measures_as_long_as_the_user_wants_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Timesaver");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("Timesaver.exe"), "").unwrap();
        std::fs::write(dir.join("build.txt"), measure::SINCE.to_string()).unwrap();
        let env = Env {
            local_app_data: Some(tmp.path().to_owned()),
            ..env()
        };
        let mut dirs = UserDirs::none(Platform::Windows);
        dirs.state = Some(tmp.path().to_owned());
        let settings = tmp.path().join("settings.json");
        let computer = Computer::new(env, None, settings).with_user(dirs, || 0);
        let (tx, started) = mpsc::channel();
        let mut app = app(&tmp);
        app.services.computer = Arc::new(computer);
        app.services.installer = Arc::new(Starts(tx));
        let timesaver = hub_core::catalog::app(AppId::Timesaver).unwrap();
        app.cards = vec![AppCard::checking(timesaver)];
        let expect = |app: &mut HubApp, on: Option<&str>| {
            app.keep_measuring();
            match on {
                Some(on) => {
                    let (program, args) = started.recv().unwrap();
                    assert_eq!(
                        (program, args),
                        (dir.join("Timesaver.exe"), vec![on.into()])
                    );
                }
                None => assert!(started.try_recv().is_err()),
            }
        };
        let on = Prefs {
            measure: true,
            ..Prefs::default()
        };
        app.set_prefs(on);
        assert!(!app.measuring, "nobody knows yet whether it is installed");
        app.cards[0].installed = Some(app.services.computer.detect(timesaver));
        // Not without a window: that hub starts with the computer.
        app.hidden = true;
        expect(&mut app, None);
        app.hidden = false;
        expect(&mut app, Some("true"));
        // Again with each app the user starts: the measuring may have been ended meanwhile.
        for _ in 0..2 {
            assert!(app.start_app(AppId::Timesaver, Vec::new()));
            // The app itself and the measuring, in any order.
            let both = [(); 2].map(|()| started.recv().unwrap().1);
            assert!(both.contains(&vec!["true".into()]), "{both:?}");
        }
        expect(&mut app, None);
        // The install ends the measuring; afterwards it goes on.
        // Not while the next app is installed: that holds the lock of the working folder.
        for id in [AppId::Timesaver, AppId::Musiton] {
            app.job = Some((id, Arc::new(Progress::default())));
            expect(&mut app, None);
            assert!(!app.measuring);
        }
        app.job = None;
        expect(&mut app, Some("true"));
        app.set_prefs(Prefs {
            measure: false,
            ..on
        });
        expect(&mut app, Some("false"));
        assert!(!app.measuring);
        // Timesaver's own window sees the choice, too.
        let off = tmp.path().join("TimesaverRecordings/collect.off");
        assert!(off.exists());
        app.set_prefs(on);
        expect(&mut app, Some("true"));
        while off.exists() {
            std::thread::yield_now();
        }

        // Nothing to copy yet; then what was measured is copied.
        for (text, notice) in [(None, NOT_MEASURED), (Some("fast"), COPIED)] {
            if let Some(text) = text {
                let folder = tmp.path().join("TimesaverRecordings");
                std::fs::write(folder.join("summary.md"), text).unwrap();
            }
            app.notice = None;
            app.execute(Action::CopyMeasurements);
            while app.notice.is_none() {
                app.drain();
                std::thread::yield_now();
            }
            assert_eq!(app.notice.as_deref(), Some(notice));
        }
    }

    #[test]
    fn without_a_window_news_are_told_once_for_all() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, told) = mpsc::channel();
        let new = |tx: &mpsc::Sender<String>| {
            let mut app = app(&tmp).without_window();
            app.services.installer = Arc::new(Teller(tx.clone()));
            app
        };
        let mut first = new(&tx);
        first.step_without_window();
        assert_eq!(told.recv().unwrap(), "New: Musiton build 42");
        assert_eq!(first.news_text(), "New: Musiton build 42");
        // Saved by a thread of its own.
        let computer = first.services.computer.clone();
        while computer.store().settings().told(AppId::Musiton).is_none() {
            std::thread::yield_now();
        }
        let mut second = new(&tx);
        assert_eq!(second.known.get(&AppId::Musiton), Some(&42));
        second.step_without_window();
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn the_background_ends_only_after_the_install() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp).without_window();
        assert!(app.finish());
        app.closing = false;
        let progress = Arc::new(Progress::default());
        progress.begin_install(false).unwrap();
        app.job = Some((AppId::Musiton, progress));
        assert!(!app.finish());
        app.reply
            .tx
            .send(Msg::JobDone(AppId::Musiton, Ok(())))
            .unwrap();
        app.step_without_window();
        assert!(app.finish());
        assert!(app.job.is_none(), "nothing new was started");
    }

    #[test]
    fn a_download_stopped_by_closing_is_tried_again() {
        let progress = Progress::default();
        progress.leave();
        assert!(progress.check().is_err() && progress.leaving());
    }

    #[test]
    fn the_background_follows_only_if_wanted() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.own = Some(AppCard::checking(&HUB));
        let after = app.after_window();
        assert!(!after());
        app.set_prefs(Prefs {
            background: true,
            ..Prefs::default()
        });
        assert!(after());
        app.reply.tx.send(Msg::HubUpdated).unwrap();
        app.drain();
        assert!(!after(), "the new hub has a window");
    }

    #[test]
    fn a_hub_built_by_hand_does_not_start_with_the_computer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.set_prefs(Prefs {
            autostart: true,
            ..Prefs::default()
        });
        take_next(&mut app);
        assert!(!app.prefs().autostart);
        assert!(app.notice.is_some());
    }

    #[test]
    fn a_collection_opens_its_projects() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let root = tmp.path().join("demo");
        let demo = crate::demo::prepare(&root).unwrap();
        let computer = Computer::new(demo, None, root.join("settings.json"))
            .with_user(crate::demo::user_dirs(&root), || 1_000_000_000);
        app.services.computer = Arc::new(computer);
        let (tx, started) = mpsc::channel();
        app.services.installer = Arc::new(Starts(tx));
        app.execute(Action::OpenProjects);
        take_next(&mut app);
        let recent = app.projects.clone().unwrap().recent;
        assert_eq!(recent.len(), 2);
        let of = |id| recent.iter().find(|u| u.project.app == id).unwrap();
        let song = of(AppId::Musiton).project.clone();
        let game = of(AppId::Ungine).project.clone();

        app.execute(Action::NewCollection("Maze".to_owned()));
        take_next(&mut app);
        for project in [&song, &game] {
            app.execute(Action::ChangeCollection("Maze".to_owned(), project.clone()));
            take_next(&mut app);
        }
        app.execute(Action::OpenCollection("Maze".to_owned()));
        let (program, args) = started.recv().unwrap();
        assert!(program.ends_with(APP.exe_windows));
        assert_eq!(args, song.args());
        // There is no card for Ungine here.
        assert_eq!(app.notice.as_deref(), Some("Please install first: Ungine"));

        // What is gone is not opened.
        std::fs::remove_file(&song.path).unwrap();
        app.execute(Action::OpenProjects);
        take_next(&mut app);
        assert_eq!(
            app.projects.as_ref().unwrap().gone,
            std::slice::from_ref(&song)
        );
        app.execute(Action::OpenCollection("Maze".to_owned()));
        assert!(started.try_recv().is_err());
        app.execute(Action::RemoveCollection("Maze".to_owned()));
        take_next(&mut app);
        assert!(app.projects.unwrap().collections.is_empty());
    }

    #[test]
    fn the_apps_of_a_backup_are_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.services.installer = Arc::new(Works);
        app.cards[0].installed = Some(Installed::NotInstalled);
        app.execute(Action::InstallFromBackup);
        assert!(app.job.is_none(), "no backup is shown");
        let contents = Contents {
            apps: vec![AppId::Musiton, AppId::Ungine],
            ..Contents::default()
        };
        app.open = Some(OpenBackup {
            file: "x.zip".into(),
            contents: Ok(contents),
        });
        app.place = Place::Settings(Page::Backup);
        app.execute(Action::InstallFromBackup);
        assert_eq!(app.place, Place::Apps);
        assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Musiton));
        finish(&mut app);
        assert_eq!(app.notice.as_deref(), Some("1 app installed"));
    }

    #[test]
    fn everything_is_backed_up_and_brought_back() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let root = tmp.path().join("demo");
        let demo = crate::demo::prepare(&root).unwrap();
        let work = Some(root.join("work"));
        let computer = Computer::new(demo, work, root.join("settings.json"))
            .with_user(crate::demo::user_dirs(&root), || 1_000_000_000);
        app.services.computer = Arc::new(computer);
        let picked = root.clone();
        let pick = move |wanted| Some(crate::demo::picked_folder(&picked, wanted));
        app.services.pick_folder = Arc::new(pick);
        app.execute(Action::OpenSettings(Page::Backup));
        take_next(&mut app);
        for action in [Action::ChooseBackupFolder, Action::AddBackupFolder] {
            app.execute(action);
            take_next(&mut app);
        }
        let backups = app.backups.clone().unwrap();
        assert!(backups.folder.is_some() && backups.extra.len() == 1);

        app.execute(Action::BackUp);
        assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Saving));
        app.execute(Action::Update(AppId::Musiton));
        assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Hub), "alone");
        finish(&mut app);
        assert!(app
            .backup_result
            .as_ref()
            .unwrap()
            .starts_with("Backed up: "));
        let file = app.backups.as_ref().unwrap().found[0].file.clone();

        let song = root.join("Home/Music/First song/First song.musiton");
        std::fs::remove_file(&song).unwrap();
        app.execute(Action::ShowBackup(file));
        take_next(&mut app);
        app.execute(Action::BringBack(None));
        assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Restoring));
        finish(&mut app);
        assert!(song.is_file());
        let notice = app.backup_result.clone().unwrap();
        assert!(!notice.contains("Not brought back"), "{notice}");
        app.execute(Action::CloseBackup);
        assert!(app.open.is_none());
    }

    #[test]
    fn a_project_is_packed_into_the_chosen_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let song = tmp.path().join("songs/First.musiton");
        std::fs::create_dir(tmp.path().join("songs")).unwrap();
        std::fs::write(&song, "song").unwrap();
        let target = tmp.path().join("usb");
        std::fs::create_dir(&target).unwrap();
        let picked = target.clone();
        app.services.pick_folder = Arc::new(move |_| Some(picked.clone()));
        let project = Project {
            app: AppId::Musiton,
            path: song,
        };
        app.execute(Action::PackProject(project.clone()));
        take_next(&mut app);
        assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Saving));
        app.pack_into(project.clone(), target.clone());
        assert!(app.notice.is_some(), "one after the other");
        finish(&mut app);
        let result = app.backup_result.clone().unwrap();
        assert!(result.starts_with("Packed: "), "{result}");
        assert_eq!(std::fs::read_dir(&target).unwrap().count(), 1);

        std::fs::remove_file(&project.path).unwrap();
        app.pack_into(project, target);
        finish(&mut app);
        let result = app.backup_result.clone().unwrap();
        assert!(result.starts_with("The project was not packed: "));
    }

    #[test]
    fn an_app_is_backed_up_before_its_update() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let root = tmp.path().join("demo");
        let demo = crate::demo::prepare(&root).unwrap();
        let work = Some(root.join("work"));
        let computer = Computer::new(demo, work, root.join("settings.json"))
            .with_user(crate::demo::user_dirs(&root), || 1_000_000_000);
        let folder = root.join("Backups");
        let change = computer.store().change(|s| {
            s.set_backup_folder(folder.clone());
            s.set_prefs(Prefs {
                save_first: true,
                ..Prefs::default()
            });
        });
        change.unwrap();
        app.services.computer = Arc::new(computer);
        app.services.installer = Arc::new(Works);
        app.execute(Action::Update(AppId::Musiton));
        finish(&mut app);
        assert_eq!(app.cards[0].message, None);
        let found = hub_core::backup::list(&folder);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].app, Some(AppId::Musiton));
        let contents = hub_core::backup::contents(&found[0].file).unwrap();
        assert_eq!(contents.apps, [AppId::Musiton]);
        // The next one lacks the song: the card says so.
        std::fs::remove_file(&found[0].file).unwrap();
        std::fs::remove_dir_all(root.join("Home/Music")).unwrap();
        app.execute(Action::Update(AppId::Musiton));
        while app.cards[0].message.is_none() {
            take_next(&mut app);
        }
        let message = app.cards[0].message.clone().unwrap();
        assert!(message.contains("without: ") && message.contains("First song"));
        // The folder cannot be written to: a backup with this name is there already.
        app.execute(Action::Update(AppId::Musiton));
        finish(&mut app);
        let message = app.cards[0].message.clone().unwrap();
        assert!(message.starts_with("Nothing was updated"), "{message}");
    }

    #[test]
    fn another_folder_takes_the_question_away() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.cards[0].asking = Some(Question::Remove);
        for (installed, asking) in [(portable(Some(41)), true), (portable(Some(40)), false)] {
            let msg = Msg::Local(AppId::Musiton, installed);
            app.reply.tx.send(msg).unwrap();
            app.drain();
            assert_eq!(app.cards[0].asking.is_some(), asking);
        }
    }

    #[test]
    fn new_releases_are_asked_for_as_often_as_chosen() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let six = 6.0 * 3600.0;
        assert_eq!(app.next_check(), Some(six));
        app.check_again(six - 1.0);
        assert_eq!(app.last_check, 0.0);
        app.check_again(six + 5.0);
        assert_eq!(app.next_check(), Some(2.0 * six + 5.0));
        app.execute(Action::SetPrefs(Prefs {
            check: CheckEvery::Start,
            ..Prefs::default()
        }));
        assert_eq!(app.next_check(), None);
        // The card stays as it is until the answer arrives.
        assert!(app.cards[0].installed.is_some() && app.cards[0].latest.is_some());
        while app.cards[0].latest != Some(Err(FetchError::NoRelease)) {
            take_next(&mut app);
        }
    }

    #[test]
    fn new_builds_are_told_once_and_only_in_the_background() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let (tx, told) = mpsc::channel();
        app.services.installer = Arc::new(Teller(tx));
        let ctx = app.reply.ctx.clone();
        // Not before every app has answered.
        app.unanswered = 1;
        assert!(minimized_round(&mut app, false).is_empty());
        let answer = |app: &mut HubApp, build| {
            let latest = Ok(release(Some(build), None));
            let msg = Msg::Latest(AppId::Musiton, latest);
            app.reply.tx.send(msg).unwrap();
        };
        answer(&mut app, 42);
        assert_eq!(minimized_round(&mut app, false).len(), 1);
        assert_eq!(told.recv().unwrap(), "New: Musiton build 42");
        assert!(minimized_round(&mut app, false).is_empty());
        // What came while the window was in front is not told later.
        answer(&mut app, 43);
        let _ = ctx.run_logic(&egui::RawInput::default(), |ctx| app.step(ctx));
        assert!(minimized_round(&mut app, false).is_empty());
        answer(&mut app, 44);
        minimized_round(&mut app, false);
        assert_eq!(told.recv().unwrap(), "New: Musiton build 44");
    }

    #[test]
    fn a_check_without_connection_keeps_the_known_release() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        let known = app.cards[0].latest.clone();
        for error in [
            FetchError::RateLimited,
            FetchError::Offline("dns".to_owned()),
        ] {
            let msg = Msg::Latest(AppId::Musiton, Err(error));
            app.reply.tx.send(msg).unwrap();
            app.drain();
            assert_eq!(app.cards[0].latest, known);
        }
    }

    /// Three apps with an update, and one that is up to date.
    fn app_with_updates(tmp: &tempfile::TempDir) -> HubApp {
        let mut app = app(tmp);
        let card = app.cards[0].clone();
        let with_id = |id| {
            // Leaked: tests only.
            let info: &'static AppInfo = Box::leak(Box::new(AppInfo { id, ..APP }));
            AppCard {
                info,
                ..card.clone()
            }
        };
        app.cards = [AppId::Ungine, AppId::Musiton, AppId::Ambiton]
            .map(with_id)
            .to_vec();
        app.cards.push(AppCard {
            latest: Some(Ok(release(Some(41), None))),
            ..with_id(AppId::Soundify)
        });
        // The workers' own answers go nowhere: the test decides how a job ends.
        app.reply.tx = mpsc::channel().0;
        app
    }

    /// The app being updated now, and the ones that wait.
    fn order(app: &HubApp) -> (Option<AppId>, &[AppId]) {
        (app.job.as_ref().map(|j| j.0), app.jobs().waiting)
    }

    /// Ends the running job with `result`, as its worker would.
    fn end_job(app: &mut HubApp, result: Result<(), JobError>) {
        let id = app.job.as_ref().unwrap().0;
        let (tx, rx) = mpsc::channel();
        app.rx = rx;
        tx.send(Msg::JobDone(id, result)).unwrap();
        app.drain();
    }

    /// One round of a minimized window; the commands it sends.
    fn minimized_round(app: &mut HubApp, close: bool) -> Vec<egui::ViewportCommand> {
        let mut input = egui::RawInput::default();
        let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        window.minimized = Some(true);
        if close {
            window.events.push(egui::ViewportEvent::Close);
        }
        let ctx = app.reply.ctx.clone();
        let mut output = ctx.run_logic(&input, |ctx| app.step(ctx));
        output
            .viewport_commands
            .remove(&egui::ViewportId::ROOT)
            .unwrap_or_default()
    }

    /// [`app`] in the hub `program` of build 41 while 42 is out.
    fn app_with_hub(tmp: &tempfile::TempDir, program: &str) -> HubApp {
        let mut app = app(tmp);
        let hub = OwnCopy {
            program: tmp.path().join(program),
            build: 41,
        };
        let settings = tmp.path().join("settings.json");
        let computer = Computer::new(env(), None, settings).with_hub(Some(hub));
        app.services.computer = Arc::new(computer);
        let mut new = release(Some(42), None);
        for asset in &mut new.assets {
            asset.name = "CreativeHub-portable.zip".to_owned();
        }
        app.own = Some(AppCard {
            info: &HUB,
            installed: Some(portable(Some(41))),
            latest: Some(Ok(new)),
            message: None,
            asking: None,
            builds: None,
            skipped: None,
            closing: None,
            report: None,
            auto: false,
        });
        app
    }

    #[test]
    fn the_window_closes_after_the_hub_was_updated() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_hub(&tmp, "creative-hub.exe");
        app.execute(Action::Update(AppId::Hub));
        // No app is installed meanwhile.
        app.execute(Action::Update(AppId::Musiton));
        assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Hub));
        let msg = app.rx.recv().unwrap();
        assert!(matches!(msg, Msg::HubInstalled));
        app.reply.tx.send(msg).unwrap();
        app.drain();
        let msg = app.rx.recv().unwrap();
        assert!(matches!(msg, Msg::HubUpdated));
        app.reply.tx.send(msg).unwrap();
        // The closing window is not held open.
        let commands = minimized_round(&mut app, true);
        assert!(app.job.is_none());
        assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(commands.contains(&egui::ViewportCommand::Close));
        app.execute(Action::Update(AppId::Musiton));
        assert!(app.job.is_none(), "nothing starts in a closing window");
    }

    #[test]
    fn a_hub_that_does_not_start_again_says_so() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_hub(&tmp, "broken.exe");
        app.execute(Action::Update(AppId::Hub));
        while app.job.is_some() {
            take_next(&mut app);
        }
        let message = app.own.unwrap().message.unwrap();
        assert!(message.contains("could not start again"), "{message}");
    }

    #[test]
    fn update_all_starts_with_the_hub_and_the_new_one_goes_on() {
        let tmp = tempfile::tempdir().unwrap();
        let mut old = app_with_hub(&tmp, "creative-hub.exe");
        old.execute(Action::UpdateAll);
        assert_eq!(order(&old), (Some(AppId::Hub), &[AppId::Musiton][..]));
        // The files were replaced; the new hub has started.
        take_next(&mut old);
        take_next(&mut old);
        assert!(old.closing);
        let settings = tmp.path().join("settings.json");
        let saved = || hub_core::settings::Store::load(settings.clone());
        assert!(saved().settings().waiting(AppId::Musiton));

        let services = Services {
            computer: Arc::new(Computer::new(env(), None, settings.clone())),
            ..old.services.clone()
        };
        let mut new = HubApp::new(services, egui::Context::default());
        assert_eq!(new.left, [AppId::Musiton]);
        new.cards = app(&tmp).cards;
        new.go_on_with_left();
        assert!(new.job.is_none(), "not before all answers are there");
        new.unanswered = 0;
        let known = new.cards[0].latest.replace(Err(FetchError::RateLimited));
        new.go_on_with_left();
        assert_eq!(new.notice.as_deref(), Some(NOT_ALL));
        new.cards[0].latest = known;
        new.left = vec![AppId::Musiton];
        new.go_on_with_left();
        assert_eq!(order(&new), (Some(AppId::Musiton), &[][..]));
        assert!(new.left.is_empty(), "only once");
    }

    #[test]
    fn update_all_goes_on_with_the_apps_if_the_hub_cannot_be_updated() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_hub(&tmp, "creative-hub.exe");
        app.reply.tx = mpsc::channel().0;
        app.execute(Action::UpdateAll);
        // Its files were replaced, but it does not start.
        app.restart();
        assert_eq!(order(&app), (Some(AppId::Hub), &[][..]), "too late");
        end_job(&mut app, Err(JobError::Other("no".to_owned())));
        assert_eq!(order(&app), (Some(AppId::Musiton), &[][..]));
    }

    #[test]
    fn an_update_that_waits_for_its_app_is_left_to_the_new_hub() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_hub(&tmp, "creative-hub.exe");
        app.pending.push(Pending {
            id: AppId::Musiton,
            new: false,
            older: None,
            auto: false,
        });
        app.execute(Action::Update(AppId::Hub));
        take_next(&mut app);
        take_next(&mut app);
        let store = app.services.computer.store();
        assert!(store.settings().waiting(AppId::Musiton));
    }

    #[test]
    fn an_app_taken_out_is_not_left_to_the_new_hub() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_hub(&tmp, "creative-hub.exe");
        app.execute(Action::UpdateAll);
        app.execute(Action::Cancel(AppId::Musiton));
        take_next(&mut app);
        take_next(&mut app);
        assert!(app.closing);
        let store = app.services.computer.store();
        assert!(!store.settings().waiting(AppId::Musiton));
    }

    #[test]
    fn update_all_goes_on_while_minimized() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_updates(&tmp);
        app.execute(Action::UpdateAll);
        let (tx, rx) = mpsc::channel();
        app.rx = rx;
        tx.send(Msg::JobDone(AppId::Ungine, Ok(()))).unwrap();
        minimized_round(&mut app, false);
        let next = (Some(AppId::Musiton), &[AppId::Ambiton][..]);
        assert_eq!(order(&app), next);
    }

    #[test]
    fn a_minimized_window_stays_open_while_installing() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_updates(&tmp);
        let progress = Arc::new(Progress::default());
        app.job = Some((AppId::Musiton, progress.clone()));
        progress.begin_install(false).unwrap();
        let commands = minimized_round(&mut app, true);
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        // A download just stops, and the window closes.
        let progress = Arc::new(Progress::default());
        app.job = Some((AppId::Musiton, progress.clone()));
        let commands = minimized_round(&mut app, true);
        assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(progress.check().is_err());
    }

    #[test]
    fn update_all_goes_on_after_a_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_updates(&tmp);
        let (ungine, musiton, ambiton) = (AppId::Ungine, AppId::Musiton, AppId::Ambiton);
        app.execute(Action::UpdateAll);
        assert_eq!(order(&app), (Some(ungine), &[musiton, ambiton][..]));
        // A second click changes nothing.
        app.execute(Action::UpdateAll);
        assert_eq!(order(&app), (Some(ungine), &[musiton, ambiton][..]));
        end_job(&mut app, Ok(()));
        assert_eq!(order(&app), (Some(musiton), &[ambiton][..]));
        end_job(&mut app, Err(JobError::Running("x".to_owned())));
        assert_eq!(order(&app), (Some(ambiton), &[][..]));
        assert!(app.cards[1].closing.is_some());
        end_job(&mut app, Ok(()));
        assert_eq!(order(&app), (None, &[][..]));
        let notice = app.notice.as_deref();
        assert_eq!(notice, Some("2 apps updated, 1 not (see the cards)"));
    }

    #[test]
    fn a_release_that_vanished_counts_as_not_updated() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_updates(&tmp);
        app.execute(Action::UpdateAll);
        app.cards[1].latest = Some(Err(FetchError::NoRelease));
        end_job(&mut app, Ok(()));
        assert_eq!(order(&app), (Some(AppId::Ambiton), &[][..]));
        end_job(&mut app, Ok(()));
        let notice = app.notice.as_deref();
        assert_eq!(notice, Some("2 apps updated, 1 not (see the cards)"));
    }

    #[test]
    fn a_waiting_update_can_be_taken_out() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_updates(&tmp);
        app.execute(Action::UpdateAll);
        app.execute(Action::Cancel(AppId::Musiton));
        assert_eq!(order(&app), (Some(AppId::Ungine), &[AppId::Ambiton][..]));
        // The running one is not affected.
        assert!(app.job.as_ref().unwrap().1.check().is_ok());
        end_job(&mut app, Ok(()));
        assert_eq!(order(&app), (Some(AppId::Ambiton), &[][..]));
    }

    #[test]
    fn update_all_without_updates_does_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app_with_updates(&tmp);
        app.cards.drain(..3);
        app.execute(Action::UpdateAll);
        assert!(app.job.is_none() && app.batch.is_none() && app.notice.is_none());
    }

    #[test]
    fn results_land_on_their_card() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.cards[0].latest = None;
        for msg in [
            Msg::Local(AppId::Musiton, Installed::NotInstalled),
            Msg::Latest(AppId::Musiton, Err(FetchError::RateLimited)),
            Msg::Latest(AppId::Ungine, Err(FetchError::NoRelease)),
        ] {
            app.reply.tx.send(msg).unwrap();
        }
        app.drain();
        assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
        assert_eq!(app.cards[0].latest, Some(Err(FetchError::RateLimited)));
    }
}
