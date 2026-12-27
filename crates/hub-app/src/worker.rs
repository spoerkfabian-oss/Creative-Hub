//! Background work: checks, installs, starting apps and choosing folders, off the UI thread.
//! Every result goes back over a channel, and `ctx` is asked to repaint.

use std::path::{Path, PathBuf};
use std::sync::{mpsc::Sender, Arc, Mutex, PoisonError};

use hub_core::catalog::{AppId, AppInfo, HUB};
use hub_core::install::Installed;
use hub_core::prefs::Prefs;
use hub_core::release::Release;
use hub_core::report::{overview, report, Facts};
use hub_core::source::{FetchError, ReleaseSource};

use crate::computer::Computer;
use crate::job::{Installer, JobError, Progress, Stage};
use crate::settings_view::Space;

/// A result from the background.
#[derive(Debug)]
pub enum Msg {
    /// The local status of an app.
    Local(AppId, Installed),
    /// The newest release of an app.
    Latest(AppId, Result<Release, FetchError>),
    /// All builds of an app that are still offered.
    Builds(AppId, Result<Vec<Release>, FetchError>),
    /// An install, update or removal ended.
    JobDone(AppId, Result<(), JobError>),
    /// Whether an app whose update waits for that is closed now.
    Closed(AppId, bool),
    /// The report of a problem with an app.
    Report(AppId, String),
    /// How much space things take.
    Space(Space),
    /// The state of the hub and all apps, ready to copy.
    Overview(String),
    /// The hub was updated and starts again: this window has to close.
    HubUpdated,
    /// Something else did not work; shown on the app's card.
    Problem(AppId, String),
}

/// Asks the user for the folder of an app (`None` = cancelled).
pub type FolderPicker = Arc<dyn Fn(&AppInfo) -> Option<PathBuf> + Send + Sync>;

/// Where results go.
#[derive(Debug, Clone)]
pub struct Reply {
    /// The channel to the window.
    pub tx: Sender<Msg>,
    /// The window, to wake it up.
    pub ctx: egui::Context,
}

impl Reply {
    /// Sends `msg` to the window.
    fn send(&self, msg: Msg) {
        // A closed window drops the receiver; the results are then simply not needed.
        let _ = self.tx.send(msg);
        self.ctx.request_repaint();
    }
}

/// Starts checking every app.
pub fn refresh(source: Arc<dyn ReleaseSource>, computer: Arc<Computer>, reply: Reply) {
    std::thread::spawn(move || {
        computer.recover();
        for app in computer.checked() {
            let (source, computer, reply) = (source.clone(), computer.clone(), reply.clone());
            std::thread::spawn(move || {
                reply.send(Msg::Local(app.id, computer.detect(app)));
                reply.send(Msg::Latest(app.id, source.latest(app.repo)));
            });
        }
    });
}

/// Asks only for the newest releases, while the cards stay as they are.
pub fn check_releases(source: Arc<dyn ReleaseSource>, computer: &Computer, reply: Reply) {
    for app in computer.checked() {
        let (source, reply) = (source.clone(), reply.clone());
        std::thread::spawn(move || {
            reply.send(Msg::Latest(app.id, source.latest(app.repo)));
        });
    }
}

/// Asks for all builds of `app`.
pub fn list_builds(source: Arc<dyn ReleaseSource>, app: &'static AppInfo, reply: Reply) {
    std::thread::spawn(move || reply.send(Msg::Builds(app.id, source.all(app.repo))));
}

/// What the user decided along with an install, to be remembered.
#[derive(Debug, Default)]
pub struct Decision {
    /// The chosen folder whose files the user has just allowed the hub to replace.
    pub agreed: Option<PathBuf>,
    /// The newer build which the user does not want.
    pub skip: Option<u64>,
}

/// Installs or updates `app`.
pub fn install(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    release: Release,
    progress: Arc<Progress>,
    decision: Decision,
    reply: Reply,
) {
    std::thread::spawn(move || {
        if let Some(dir) = decision.agreed {
            // Not saved means only that the user is asked again next time.
            let _ = computer.store().change(|s| s.agree_to_folder(app.id, &dir));
        }
        let result = installer.install(&computer, app, &release, &progress);
        if let (Ok(()), Some(build)) = (&result, decision.skip) {
            // Not saved means only that "Update all" installs that build after the next start.
            let _ = computer.store().change(|s| s.skip(app.id, build));
        }
        // A failed download is worth another try after the next start; asking for the password
        // again is not.
        let stopped = matches!(result, Err(JobError::Cancelled))
            || (result.is_err() && progress.stage() == Stage::Installing);
        if let (true, None, Some(build)) = (stopped, decision.skip, release.version.build) {
            // Not saved means only that an automatic update tries it again after the next start.
            let _ = computer.store().change(|s| s.stop(app.id, build));
        }
        reply.send(Msg::Local(app.id, computer.detect(app)));
        reply.send(Msg::JobDone(app.id, result));
    });
}

/// Removes `app`.
pub fn remove(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let result = installer.remove(&computer, app);
        reply.send(Msg::Local(app.id, computer.detect(app)));
        reply.send(Msg::JobDone(app.id, result));
    });
}

/// Updates the hub itself and starts it again.
pub fn update_hub(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    release: Release,
    progress: Arc<Progress>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let result = installer.install(&computer, &HUB, &release, &progress);
        let result = result.and_then(|()| {
            let program = computer.hub.as_ref().map(|h| h.program.as_path());
            installer
                .start(program.unwrap_or(Path::new("")))
                .map_err(|e| {
                    JobError::Other(format!(
                    "The update is installed, but Creative Hub could not start again by itself: \
                     {e}"
                ))
                })
        });
        match result {
            Ok(()) => reply.send(Msg::HubUpdated),
            Err(e) => {
                reply.send(Msg::Local(HUB.id, computer.detect(&HUB)));
                reply.send(Msg::JobDone(HUB.id, Err(e)));
            }
        }
    });
}

/// Looks whether `app` is closed.
pub fn look_closed(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    reply: Reply,
) {
    std::thread::spawn(move || {
        // The app may have been removed or updated in another way while it was waited for.
        reply.send(Msg::Local(app.id, computer.detect(app)));
        reply.send(Msg::Closed(app.id, installer.closed(&computer, app)));
    });
}

/// Shows a message on the desktop.
pub fn tell(installer: Arc<dyn Installer>, title: String, text: &'static str) {
    std::thread::spawn(move || installer.tell(&title, text));
}

/// Remembers the user's choices on the settings page.
pub fn save_prefs(computer: Arc<Computer>, prefs: Arc<Mutex<Prefs>>) {
    std::thread::spawn(move || {
        let mut store = computer.store();
        // Read once the settings are ours, so the last of quick clicks counts.
        let prefs = *prefs.lock().unwrap_or_else(PoisonError::into_inner);
        // Not saved means only that the hub starts with the former choices.
        let _ = store.change(|s| s.set_prefs(prefs));
    });
}

/// Counts how much space the apps and the hub's own files take; `delete`: deletes the hub's own
/// files first.
pub fn count_space(computer: Arc<Computer>, delete: bool, reply: Reply) {
    std::thread::spawn(move || {
        if delete {
            computer.delete_downloads();
        }
        reply.send(Msg::Space(computer.space()));
    });
}

/// Puts together the state of the hub and all apps.
pub fn write_overview(
    installer: Arc<dyn Installer>,
    hub: Option<u64>,
    apps: Vec<(&'static AppInfo, Option<Installed>, String)>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let text = overview(hub, &installer.system_name(), &apps);
        reply.send(Msg::Overview(text));
    });
}

/// Remembers that the user changed whether `id` is updated automatically.
pub fn save_auto(computer: Arc<Computer>, id: AppId) {
    std::thread::spawn(move || {
        // Not saved means only that the hub starts with the former choice.
        let _ = computer.store().change(|s| s.change_auto(id));
    });
}

/// Starts the program file `program` of `app` and reports if it ends with an error.
pub fn start(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    program: PathBuf,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let output = computer.output_file(app.id);
        let problem = match installer.run_app(&program, output.as_deref()) {
            Ok(true) => return,
            Ok(false) => format!("{} ended with an error", app.name),
            Err(e) => format!("The app could not be started: {e}"),
        };
        reply.send(Msg::Problem(app.id, problem));
    });
}

/// Puts together the report of a problem with `app`; `newest` and `message`: what its card says.
pub fn write_report(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    newest: Option<String>,
    message: Option<String>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let output = computer.output_file(app.id);
        let output = output.and_then(|file| end_of(&file).ok());
        let home = std::env::home_dir();
        let text = report(&Facts {
            app,
            installed: &computer.detect(app),
            newest: newest.as_deref(),
            hub: computer.hub.as_ref().map(|h| h.build),
            system: &installer.system_name(),
            message: message.as_deref(),
            output: &output.unwrap_or_default(),
            home: home.as_deref().and_then(Path::to_str),
        });
        reply.send(Msg::Report(app.id, text));
    });
}

/// The end of a file that may be long.
pub fn end_of(file: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    const MOST: u64 = 16_000;
    let mut file = std::fs::File::open(file)?;
    let start = file.metadata()?.len().saturating_sub(MOST);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(MOST).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Lets the user choose the folder `app` is installed in, and remembers it.
pub fn locate(pick: FolderPicker, computer: Arc<Computer>, app: &'static AppInfo, reply: Reply) {
    std::thread::spawn(move || {
        let Some(picked) = pick(app) else {
            return;
        };
        let program = app.program(computer.env.platform);
        let Some(dir) = install_folder(&picked, program) else {
            let text = format!("{program} is not in the chosen folder");
            reply.send(Msg::Problem(app.id, text));
            return;
        };
        // The folder chosen before is not looked at any more: finish what is left there.
        computer.recover();
        let saved = computer.store().change(|s| s.set_folder(app.id, dir));
        reply.send(Msg::Local(app.id, computer.detect(app)));
        if let Err(e) = saved {
            let text = format!("The folder could not be remembered: {e}");
            reply.send(Msg::Problem(app.id, text));
        }
    });
}

/// The install folder the user meant with `picked`: it, or the folder above it if the user
/// chose the folder the program itself is in (`bin`).
fn install_folder(picked: &Path, program: &str) -> Option<PathBuf> {
    let levels = program.split('/').count();
    picked
        .ancestors()
        .take(levels)
        .find(|dir| dir.join(program).is_file())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use std::sync::{mpsc, Mutex};

    use hub_core::catalog::{app, catalog};

    use super::*;
    use crate::view::tests::{env, release};

    /// Answers every repository with the same release and notes which were asked.
    #[derive(Default)]
    struct Recorder {
        asked: Mutex<Vec<String>>,
    }

    impl ReleaseSource for Recorder {
        fn latest(&self, repo: &str) -> Result<Release, FetchError> {
            if let Ok(mut asked) = self.asked.lock() {
                asked.push(repo.to_owned());
            }
            Ok(release(Some(7), None))
        }

        fn all(&self, repo: &str) -> Result<Vec<Release>, FetchError> {
            self.latest(repo).map(|r| vec![r])
        }
    }

    fn computer(dir: &Path) -> Arc<Computer> {
        let file = dir.join("settings.json");
        Arc::new(Computer::new(env(), Some(dir.join("work")), file))
    }

    /// Runs `work` and collects its messages. Every sender is gone once the threads finish,
    /// so this ends without a timeout.
    fn messages(work: impl FnOnce(Reply)) -> Vec<Msg> {
        let (tx, rx) = mpsc::channel();
        let ctx = egui::Context::default();
        work(Reply { tx, ctx });
        rx.iter().collect()
    }

    #[test]
    fn every_app_reports_local_then_latest() {
        let tmp = tempfile::tempdir().unwrap();
        let source = Arc::new(Recorder::default());
        let msgs = messages(|reply| refresh(source.clone(), computer(tmp.path()), reply));
        assert_eq!(msgs.len(), 2 * catalog().len());
        for app in catalog() {
            let local = msgs
                .iter()
                .position(|m| matches!(m, Msg::Local(id, _) if *id == app.id));
            let latest = msgs
                .iter()
                .position(|m| matches!(m, Msg::Latest(id, Ok(_)) if *id == app.id));
            assert!(local.is_some() && local < latest, "{:?}", app.id);
        }
        let mut asked = source.asked.lock().unwrap().clone();
        asked.sort();
        let mut repos: Vec<String> = catalog().iter().map(|a| a.repo.to_owned()).collect();
        repos.sort();
        assert_eq!(asked, repos);
    }

    #[test]
    fn a_release_check_leaves_the_local_status_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let source = Arc::new(Recorder::default());
        let msgs = messages(|reply| check_releases(source, &computer(tmp.path()), reply));
        assert_eq!(msgs.len(), catalog().len());
        assert!(msgs.iter().all(|m| matches!(m, Msg::Latest(_, Ok(_)))));
    }

    #[test]
    fn a_located_folder_is_remembered() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("My Ungine");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/UngineEditor.exe"), "").unwrap();
        let ungine = app(AppId::Ungine).unwrap();
        // The install folder itself, or the program's folder inside it.
        for picked in [root.clone(), root.join("bin")] {
            let computer = computer(tmp.path());
            let pick: FolderPicker = Arc::new(move |_| Some(picked.clone()));
            let msgs = messages(|reply| locate(pick, computer.clone(), ungine, reply));
            assert!(matches!(
                &msgs[..],
                [Msg::Local(AppId::Ungine, Installed::Installed { dir, .. })] if *dir == root
            ));
            std::fs::remove_file(tmp.path().join("settings.json")).unwrap();
        }
    }

    #[test]
    fn a_folder_without_the_program_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let ungine = app(AppId::Ungine).unwrap();
        let computer = computer(tmp.path());
        let empty = tmp.path().to_path_buf();
        let pick: FolderPicker = Arc::new(move |_| Some(empty.clone()));
        let msgs = messages(|reply| locate(pick, computer.clone(), ungine, reply));
        assert!(matches!(&msgs[..], [Msg::Problem(AppId::Ungine, _)]));
        assert_eq!(computer.store().settings().folder(AppId::Ungine), None);
        let cancelled: FolderPicker = Arc::new(|_| None);
        assert!(messages(|reply| locate(cancelled, computer, ungine, reply)).is_empty());
    }
}
