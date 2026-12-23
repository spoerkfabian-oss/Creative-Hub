//! The hub window: holds the cards, takes in background results and executes actions.

use std::sync::{mpsc, Arc};
use std::time::Duration;

use hub_core::catalog::{catalog, AppId, Platform};
use hub_core::install::Installed;
use hub_core::source::ReleaseSource;

use crate::computer::Computer;
use crate::job::{Installer, Progress, Stage};
use crate::view::{hub_ui, Action, AppCard, JobView};
use crate::worker::{install, locate, refresh, start, FolderPicker, Msg, Reply};

/// What the window shows for actions that come with a later phase.
const NOT_YET: &str = "Coming in the next phase";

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
    notice: Option<String>,
    screenshot: Option<Screenshot>,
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
            if matches!(msg, Msg::JobDone(..)) {
                self.job = None;
                self.notice = None;
            }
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
                Msg::JobDone(_, result) => card.message = result.err().map(|e| e.to_string()),
                Msg::Problem(_, text) => card.message = Some(text),
            }
        }
    }

    /// Does what the user asked for. The only place that acts on [`Action`]s.
    pub fn execute(&mut self, action: Action) {
        match action {
            Action::Refresh => self.refresh(),
            Action::Install(id) | Action::Update(id) => self.start_job(id),
            Action::Cancel => {
                if let Some((_, progress)) = &self.job {
                    progress.cancel();
                }
            }
            Action::Start(id) => self.start_app(id),
            Action::Locate(id) => {
                let (services, reply) = (self.services.clone(), self.reply.clone());
                if let Some(card) = self.card(id) {
                    card.message = None;
                    locate(services.pick_folder, services.computer, card.info, reply);
                }
            }
            Action::OpenFolder(id) => self.open_folder(id),
            Action::UpdateAll => self.notice = Some(NOT_YET.to_owned()),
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
                hub_ui(
                    ui,
                    &self.cards,
                    &self.services.computer.env,
                    self.job_view(),
                )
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
        app.notice = Some(NOT_YET.to_owned());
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

    #[test]
    fn update_all_shows_a_notice() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = app(&tmp);
        app.execute(Action::UpdateAll);
        assert_eq!(app.notice.as_deref(), Some(NOT_YET));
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
