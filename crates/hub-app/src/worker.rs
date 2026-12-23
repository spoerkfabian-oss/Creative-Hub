//! Background work: checks, installs, starting apps and choosing folders, off the UI thread.
//! Every result goes back over a channel, and `ctx` is asked to repaint.

use std::path::{Path, PathBuf};
use std::sync::{mpsc::Sender, Arc};

use hub_core::catalog::{catalog, AppId, AppInfo};
use hub_core::install::Installed;
use hub_core::release::Release;
use hub_core::source::{FetchError, ReleaseSource};

use crate::computer::Computer;
use crate::job::{Installer, JobError, Progress};

/// A result from the background.
#[derive(Debug)]
pub enum Msg {
    /// The local status of an app.
    Local(AppId, Installed),
    /// The newest release of an app.
    Latest(AppId, Result<Release, FetchError>),
    /// An install or update ended.
    JobDone(AppId, Result<(), JobError>),
    /// Something else did not work; shown on the app's card.
    Problem(AppId, String),
}

/// Asks the user for a folder (`None` = cancelled).
pub type FolderPicker = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;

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
        for app in catalog() {
            let (source, computer, reply) = (source.clone(), computer.clone(), reply.clone());
            std::thread::spawn(move || {
                reply.send(Msg::Local(app.id, computer.detect(app)));
                reply.send(Msg::Latest(app.id, source.latest(app.repo)));
            });
        }
    });
}

/// Installs or updates `app`.
pub fn install(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    release: Release,
    progress: Arc<Progress>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let result = installer.install(&computer, app, &release, &progress);
        reply.send(Msg::Local(app.id, computer.detect(app)));
        reply.send(Msg::JobDone(app.id, result));
    });
}

/// Starts the program file `program` of the app `id`.
pub fn start(installer: Arc<dyn Installer>, id: AppId, program: PathBuf, reply: Reply) {
    std::thread::spawn(move || {
        if let Err(e) = installer.start(&program) {
            reply.send(Msg::Problem(
                id,
                format!("The app could not be started: {e}"),
            ));
        }
    });
}

/// Lets the user choose the folder `app` is installed in, and remembers it.
pub fn locate(pick: FolderPicker, computer: Arc<Computer>, app: &'static AppInfo, reply: Reply) {
    std::thread::spawn(move || {
        let Some(picked) = pick() else {
            return;
        };
        let program = app.program(computer.env.platform);
        let Some(dir) = install_folder(&picked, program) else {
            let text = format!("{program} is not in the chosen folder");
            reply.send(Msg::Problem(app.id, text));
            return;
        };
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

    use hub_core::catalog::app;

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
    fn a_located_folder_is_remembered() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("My Ungine");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/UngineEditor.exe"), "").unwrap();
        let ungine = app(AppId::Ungine).unwrap();
        // The install folder itself, or the program's folder inside it.
        for picked in [root.clone(), root.join("bin")] {
            let computer = computer(tmp.path());
            let pick: FolderPicker = Arc::new(move || Some(picked.clone()));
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
        let pick: FolderPicker = Arc::new(move || Some(empty.clone()));
        let msgs = messages(|reply| locate(pick, computer.clone(), ungine, reply));
        assert!(matches!(&msgs[..], [Msg::Problem(AppId::Ungine, _)]));
        assert_eq!(computer.store().settings().folder(AppId::Ungine), None);
        let cancelled: FolderPicker = Arc::new(|| None);
        assert!(messages(|reply| locate(cancelled, computer, ungine, reply)).is_empty());
    }
}
