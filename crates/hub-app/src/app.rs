//! The hub window: holds the cards, takes in background results and executes actions.

use std::sync::{mpsc, Arc};

use hub_core::catalog::{catalog, AppId, Platform};
use hub_core::install::{Env, Installed};
use hub_core::source::ReleaseSource;

use crate::view::{hub_ui, Action, AppCard};
use crate::worker::{refresh, Msg};

/// What the window shows for actions that come with a later phase.
const NOT_YET: &str = "Coming in the next phase";

/// Frames to wait for all checks before a screenshot is taken anyway.
const SCREENSHOT_MAX_FRAMES: u32 = 600;

/// Called with the rendered window when a screenshot was asked for.
pub type ScreenshotDone = Box<dyn FnOnce(Arc<egui::ColorImage>) + Send>;

/// The launcher window's state.
pub struct HubApp {
    cards: Vec<AppCard>,
    rx: mpsc::Receiver<Msg>,
    env: Env,
    source: Arc<dyn ReleaseSource>,
    ctx: egui::Context,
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
    /// A window checking every catalog app with `source`, on the computer `env`.
    pub fn new(source: Arc<dyn ReleaseSource>, env: Env, ctx: egui::Context) -> Self {
        let rx = refresh(source.clone(), env.clone(), ctx.clone());
        HubApp {
            cards: catalog().iter().map(AppCard::checking).collect(),
            rx,
            env,
            source,
            ctx,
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

    /// Puts the background results that arrived into the cards.
    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            let id = match &msg {
                Msg::Local(id, _) | Msg::Latest(id, _) => *id,
            };
            let Some(card) = self.cards.iter_mut().find(|c| c.info.id == id) else {
                continue;
            };
            match msg {
                Msg::Local(_, installed) => card.installed = Some(installed),
                Msg::Latest(_, latest) => card.latest = Some(latest),
            }
        }
    }

    /// Does what the user asked for. The only place that acts on [`Action`]s.
    pub fn execute(&mut self, action: Action) {
        match action {
            Action::Refresh => {
                for card in &mut self.cards {
                    card.installed = None;
                    card.latest = None;
                }
                self.notice = None;
                self.rx = refresh(self.source.clone(), self.env.clone(), self.ctx.clone());
            }
            Action::OpenFolder(id) => self.open_folder(id),
            Action::Start(_) | Action::Install(_) | Action::Update(_) | Action::UpdateAll => {
                self.notice = Some(NOT_YET.to_owned());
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
        if let Some(notice) = &self.notice {
            egui::Panel::bottom("notice").show(ui, |ui| {
                ui.label(notice);
            });
        }
        let actions = egui::CentralPanel::default_margins()
            .show(ui, |ui| hub_ui(ui, &self.cards, &self.env))
            .inner;
        for action in actions {
            self.execute(action);
        }
        let ctx = ui.ctx().clone();
        self.maybe_screenshot(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use hub_core::release::Release;
    use hub_core::source::FetchError;

    use super::*;
    use crate::view::tests::{env, portable, release, APP};

    /// Never answers with anything but "no release yet".
    struct Nothing;

    impl ReleaseSource for Nothing {
        fn latest(&self, _repo: &str) -> Result<Release, FetchError> {
            Err(FetchError::NoRelease)
        }
    }

    fn app() -> HubApp {
        HubApp::new(Arc::new(Nothing), env(), egui::Context::default())
    }

    #[test]
    fn refresh_sets_every_card_back_to_checking() {
        let mut app = app();
        app.cards.push(AppCard {
            info: &APP,
            installed: Some(portable(Some(41))),
            latest: Some(Ok(release(Some(42), None))),
        });
        app.notice = Some(NOT_YET.to_owned());
        app.execute(Action::Refresh);
        assert!(app
            .cards
            .iter()
            .all(|c| c.installed.is_none() && c.latest.is_none()));
        assert_eq!(app.notice, None);
    }

    #[test]
    fn later_phase_actions_show_a_notice() {
        let mut app = app();
        app.execute(Action::Install(AppId::Musiton));
        assert_eq!(app.notice.as_deref(), Some(NOT_YET));
    }

    #[test]
    fn results_land_on_their_card() {
        let mut app = app();
        app.cards = vec![AppCard::checking(&APP)];
        let (tx, rx) = mpsc::channel();
        app.rx = rx;
        tx.send(Msg::Local(AppId::Musiton, Installed::NotInstalled))
            .unwrap();
        tx.send(Msg::Latest(AppId::Musiton, Err(FetchError::RateLimited)))
            .unwrap();
        tx.send(Msg::Latest(AppId::Ungine, Err(FetchError::NoRelease)))
            .unwrap();
        app.drain();
        assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
        assert_eq!(app.cards[0].latest, Some(Err(FetchError::RateLimited)));
    }
}
