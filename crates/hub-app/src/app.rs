//! The hub window: holds the cards, takes in background results and executes actions.

use std::sync::{mpsc, Arc};
use std::time::Duration;

use hub_core::catalog::{catalog, AppId, Platform};
use hub_core::install::Installed;
use hub_core::source::ReleaseSource;

use crate::computer::Computer;
use crate::job::{Installer, Progress, Stage};
use crate::view::{hub_ui, Action, AppCard, JobView, Jobs};
use crate::worker::{install, locate, refresh, start, FolderPicker, Msg, Reply};

/// Shown when the window is closed while files are being replaced.
const NOT_NOW: &str = "Creative Hub can be closed as soon as the installation is finished";

/// How often the progress bar moves.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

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
    services: Services,
    reply: Reply,
    rx: mpsc::Receiver<Msg>,
    job: Option<(AppId, Arc<Progress>)>,
    batch: Option<Batch>,
    notice: Option<String>,
    screenshot: Option<Screenshot>,
}

/// A running "Update all".
#[derive(Debug, Default)]
struct Batch {
    /// Apps still to be updated, in order.
    waiting: Vec<AppId>,
    updated: usize,
    failed: usize,
}

impl Batch {
    /// What the window says at the end.
    fn summary(&self) -> String {
        let updated = match self.updated {
            1 => "1 app updated".to_owned(),
            n => format!("{n} apps updated"),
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
        let (tx, rx) = mpsc::channel();
        let reply = Reply { tx, ctx };
        refresh(
            services.source.clone(),
            services.computer.clone(),
            reply.clone(),
        );
        HubApp {
            cards: catalog().iter().map(AppCard::checking).collect(),
            services,
            reply,
            rx,
            job: None,
            batch: None,
            notice: None,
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

    /// The card of `id`.
    fn card(&mut self, id: AppId) -> Option<&mut AppCard> {
        self.cards.iter_mut().find(|c| c.info.id == id)
    }

    /// Puts the background results that arrived into the cards.
    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            let id = match &msg {
                Msg::Local(id, _)
                | Msg::Latest(id, _)
                | Msg::JobDone(id, _)
                | Msg::Problem(id, _) => *id,
            };
            let Some(card) = self.card(id) else {
                continue;
            };
            match msg {
                Msg::Local(_, installed) => card.installed = Some(installed),
                Msg::Latest(_, latest) => card.latest = Some(latest),
                Msg::JobDone(_, result) => {
                    let updated = result.is_ok();
                    card.message = result.err().map(|e| e.to_string());
                    self.job_ended(updated);
                }
                Msg::Problem(_, text) => card.message = Some(text),
            }
        }
    }

    /// Makes room for the next job and starts it if "Update all" runs.
    fn job_ended(&mut self, updated: bool) {
        self.job = None;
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
        }
    }

    /// Updates every app that has an update, one after the other.
    fn update_all(&mut self) {
        if self.job.is_some() {
            return;
        }
        let env = &self.services.computer.env;
        let waiting: Vec<AppId> = self
            .cards
            .iter()
            .filter(|c| c.can_update(env))
            .map(|c| c.info.id)
            .collect();
        if waiting.is_empty() {
            return;
        }
        self.notice = None;
        self.batch = Some(Batch {
            waiting,
            ..Batch::default()
        });
        self.next_in_batch();
    }

    /// Stops the download of `id`, or takes it out of the waiting updates.
    fn cancel(&mut self, id: AppId) {
        match &self.job {
            Some((running, progress)) if *running == id => progress.cancel(),
            _ => {
                if let Some(batch) = &mut self.batch {
                    batch.waiting.retain(|w| *w != id);
                }
            }
        }
    }

    /// Does what the user asked for. The only place that acts on [`Action`]s.
    pub fn execute(&mut self, action: Action) {
        match action {
            Action::Refresh => self.refresh(),
            Action::Install(id) | Action::Update(id) => self.start_job(id),
            Action::Cancel(id) => self.cancel(id),
            Action::Start(id) => self.start_app(id),
            Action::Locate(id) => {
                let (services, reply) = (self.services.clone(), self.reply.clone());
                if let Some(card) = self.card(id) {
                    card.message = None;
                    locate(services.pick_folder, services.computer, card.info, reply);
                }
            }
            Action::OpenFolder(id) => self.open_folder(id),
            Action::UpdateAll => self.update_all(),
        }
    }

    /// Checks everything again, unless something is being installed.
    fn refresh(&mut self) {
        if self.job.is_some() {
            return;
        }
        for card in &mut self.cards {
            card.installed = None;
            card.latest = None;
            card.message = None;
        }
        self.notice = None;
        refresh(
            self.services.source.clone(),
            self.services.computer.clone(),
            self.reply.clone(),
        );
    }

    /// Installs or updates `id` in the background, unless a job runs already.
    fn start_job(&mut self, id: AppId) {
        if self.job.is_some() {
            return;
        }
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let Some(card) = self.card(id) else {
            return;
        };
        let Some(Ok(release)) = card.latest.clone() else {
            return;
        };
        card.message = None;
        let info = card.info;
        let progress = Arc::new(Progress::default());
        self.job = Some((id, progress.clone()));
        let (installer, computer) = (services.installer, services.computer);
        install(installer, computer, info, release, progress, reply);
    }

    /// Starts the installed app `id`.
    fn start_app(&mut self, id: AppId) {
        let platform = self.services.computer.env.platform;
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let Some(card) = self.card(id) else {
            return;
        };
        if let Some(Installed::Installed { dir, .. }) = &card.installed {
            let program = dir.join(card.info.program(platform));
            card.message = None;
            start(services.installer, id, program, reply);
        }
    }

    /// The apps that wait for their update.
    fn waiting(&self) -> &[AppId] {
        self.batch.as_ref().map_or(&[], |b| &b.waiting)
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

    /// Keeps the window open while files are being replaced; a download just stops.
    fn guard_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        // Whoever closes the window does not want further updates to start.
        if let Some(batch) = &mut self.batch {
            batch.waiting.clear();
        }
        if let Some((_, progress)) = &self.job {
            progress.cancel();
            if progress.stage() == Stage::Installing {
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
        let Some(dir) = dir else {
            return;
        };
        let opener = match Platform::current() {
            Platform::Windows => "explorer",
            Platform::Linux => "xdg-open",
        };
        match std::process::Command::new(opener).arg(&dir).spawn() {
            // Waited for off the UI thread, so no finished process is left behind.
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(e) => self.notice = Some(format!("The folder could not be opened: {e}")),
        }
    }

    /// Asks for the screenshot once all checks answered (or waiting took too long).
    fn maybe_screenshot(&mut self, ctx: &egui::Context) {
        let ready = self
            .cards
            .iter()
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
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drain();
        let ctx = ui.ctx().clone();
        self.guard_close(&ctx);
        if self.job.is_some() {
            ctx.request_repaint_after(PROGRESS_INTERVAL);
        }
        if let Some(notice) = &self.notice {
            egui::Panel::bottom("notice").show(ui, |ui| {
                ui.label(notice);
            });
        }
        let actions = egui::CentralPanel::default_margins()
            .show(ui, |ui| {
                let jobs = Jobs {
                    running: self.job_view(),
                    waiting: self.waiting(),
                };
                hub_ui(ui, &self.cards, &self.services.computer.env, jobs)
            })
            .inner;
        for action in actions {
            self.execute(action);
        }
        self.maybe_screenshot(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use hub_core::catalog::AppInfo;
    use hub_core::release::Release;
    use hub_core::source::FetchError;

    use super::*;
    use crate::job::JobError;
    use crate::view::tests::{env, portable, release, APP};

    /// Never answers with anything but "no release yet"; installs nothing.
    struct Nothing;

    impl ReleaseSource for Nothing {
        fn latest(&self, _repo: &str) -> Result<Release, FetchError> {
            Err(FetchError::NoRelease)
        }
    }

    impl Installer for Nothing {
        fn install(
            &self,
            _: &Computer,
            _: &'static AppInfo,
            _: &Release,
            progress: &Progress,
        ) -> Result<(), JobError> {
            progress.begin_install(false)?;
            Err(JobError::Running("Musiton.exe".to_owned()))
        }

        fn start(&self, _: &Path) -> std::io::Result<()> {
            Err(std::io::Error::other("no"))
        }
    }

    /// A window with one card, Musiton, installed with build 41 while 42 is out.
    fn app(tmp: &tempfile::TempDir) -> HubApp {
        let settings = tmp.path().join("settings.json");
        let services = Services {
            source: Arc::new(Nothing),
            computer: Arc::new(Computer::new(env(), None, settings)),
            installer: Arc::new(Nothing),
            pick_folder: Arc::new(|| None),
        };
        let mut app = HubApp::new(services, egui::Context::default());
        app.cards = vec![AppCard {
            info: &APP,
            installed: Some(portable(Some(41))),
            latest: Some(Ok(release(Some(42), None))),
            message: Some("old".to_owned()),
        }];
        // The results of the first check are not wanted here.
        let (tx, rx) = mpsc::channel();
        app.reply.tx = tx;
        app.rx = rx;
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
        let message = app.cards[0].message.as_deref();
        assert_eq!(
            message,
            Some("Please close Musiton.exe first, then try again")
        );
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
        (app.job.as_ref().map(|j| j.0), app.waiting())
    }

    /// Ends the running job with `result`, as its worker would.
    fn end_job(app: &mut HubApp, result: Result<(), JobError>) {
        let id = app.job.as_ref().unwrap().0;
        let (tx, rx) = mpsc::channel();
        app.rx = rx;
        tx.send(Msg::JobDone(id, result)).unwrap();
        app.drain();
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
        assert!(app.cards[1].message.is_some());
        end_job(&mut app, Ok(()));
        assert_eq!(order(&app), (None, &[][..]));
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
