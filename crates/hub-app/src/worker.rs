//! Background work: checks, installs, starting apps and choosing folders, off the UI thread.
//! Every result goes back over a channel, and `ctx` is asked to repaint.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{mpsc::Sender, Arc, Mutex, PoisonError};

use hub_core::backup::{self, contents, restore, BackupError, Contents, Kind, Part};
use hub_core::catalog::{app as app_info, AppId, AppInfo, HUB};
use hub_core::install::Installed;
use hub_core::measure;
use hub_core::prefs::Prefs;
use hub_core::projects::Project;
use hub_core::release::Release;
use hub_core::report::{overview, report, Facts};
use hub_core::settings::Settings;
use hub_core::source::{FetchError, ReleaseSource};
use trace_client::zone;

use crate::activity;
use crate::computer::{Computer, AT_WORK};
use crate::job::{Installer, JobError, Progress, Stage};
use crate::projects_view::Projects;
use crate::settings_view::{part_name, size_text, Backups, Space};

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
    /// Starting with the computer could not be switched on (or off), and why.
    NoAutostart(bool, String),
    /// What the window says at its lower edge.
    Notice(String),
    /// A text the user wants to copy.
    Copy(String),
    /// What there is to back up, and the backups made so far.
    Backups(Backups),
    /// What is in the backup with this file, or why it cannot be read.
    Parts(PathBuf, Result<Contents, String>),
    /// The projects of all apps.
    Projects(Projects),
    /// The user chose this folder for the zip file of the project.
    PackInto(Project, PathBuf),
    /// Backing up, packing or bringing back ended; what the window says about it.
    BackupDone(String),
    /// The files of the hub were replaced: it can start again.
    HubInstalled,
    /// The updated hub has started: this window has to close.
    HubUpdated,
    /// Something else did not work; shown on the app's card.
    Problem(AppId, String),
}

/// What a folder is asked for.
#[derive(Debug, Clone, Copy)]
pub enum Wanted {
    /// Where this app is installed.
    App(&'static AppInfo),
    /// Where backups go.
    Backups,
    /// A folder that is backed up too.
    Extra,
    /// Where the zip file of a project goes.
    Package,
}

/// Asks the user for a folder (`None` = cancelled).
pub type FolderPicker = Arc<dyn Fn(Wanted) -> Option<PathBuf> + Send + Sync>;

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

/// Checks every app again, while the cards stay as they are. Looks at the computer first: an app
/// that was removed meanwhile must not come back as an automatic update.
pub fn check_releases(source: Arc<dyn ReleaseSource>, computer: &Arc<Computer>, reply: Reply) {
    for app in computer.checked() {
        let (source, computer, reply) = (source.clone(), computer.clone(), reply.clone());
        std::thread::spawn(move || {
            reply.send(Msg::Local(app.id, computer.detect(app)));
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
        activity::show_thread(&format!("Install {}", app.name));
        if let Some(dir) = decision.agreed {
            // Not saved means only that the user is asked again next time.
            let _ = computer.store().change(|s| s.agree_to_folder(app.id, &dir));
        }
        let mut left_out = Vec::new();
        let result = save_first(&*installer, &computer, app, &progress).and_then(|names| {
            left_out = names;
            installer.install(&computer, app, &release, &progress)
        });
        if let (Ok(()), Some(build)) = (&result, decision.skip) {
            // Not saved means only that "Update all" installs that build after the next start.
            let _ = computer.store().change(|s| s.skip(app.id, build));
        }
        // A failed download is worth another try after the next start; asking for the password
        // again is not.
        let stopped = (matches!(result, Err(JobError::Cancelled)) && !progress.leaving())
            || (result.is_err() && progress.stage() == Stage::Installing);
        if let (true, None, Some(build)) = (stopped, decision.skip, release.version.build) {
            // Not saved means only that an automatic update tries it again after the next start.
            let _ = computer.store().change(|s| s.stop(app.id, build));
        }
        reply.send(Msg::Local(app.id, computer.detect(app)));
        let ended = result.is_ok();
        reply.send(Msg::JobDone(app.id, result));
        if ended && !left_out.is_empty() {
            let names = some_names(&left_out);
            let text = format!("The backup before this update is without: {names}");
            reply.send(Msg::Problem(app.id, text));
        }
    });
}

/// Backs up `app` before its update, if the user wants that; what is not in it. An app that still runs is not
/// updated yet, so it is not backed up yet either.
fn save_first(
    installer: &dyn Installer,
    computer: &Computer,
    app: &AppInfo,
    progress: &Progress,
) -> Result<Vec<String>, JobError> {
    let wanted = {
        let store = computer.store();
        let settings = store.settings();
        settings.prefs().save_first && settings.backup_folder().is_some()
    };
    let installed = || computer.detect(app) != Installed::NotInstalled;
    if !wanted || !installed() || !installer.closed(computer, app) {
        return Ok(Vec::new());
    }
    progress.set_saving(true);
    let result = {
        zone!("Back up");
        computer.back_up(Some(app.id), progress)
    };
    progress.set_saving(false);
    match result {
        Ok(made) => Ok(made.left_out),
        Err(BackupError::Nothing) => Ok(Vec::new()),
        Err(BackupError::Cancelled) => Err(JobError::Cancelled),
        Err(e) => Err(JobError::Other(format!(
            "Nothing was updated, because the backup before it failed: {e}"
        ))),
    }
}

/// Most names in a message about a backup.
const NAMES: usize = 4;

/// `names` in one line; only the first few.
fn some_names(names: &[String]) -> String {
    let first = names[..names.len().min(NAMES)].join(", ");
    match names.len().saturating_sub(NAMES) {
        0 => first,
        more => format!("{first} and {more} more"),
    }
}

/// Looks what there is to back up, and which backups there are.
pub fn look_for_backups(computer: Arc<Computer>, reply: Reply) {
    std::thread::spawn(move || reply.send(Msg::Backups(Backups::look(&computer))));
}

/// Lets the user choose a folder for backups, or one more to back up, and remembers it.
pub fn choose_backup_folder(
    pick: FolderPicker,
    computer: Arc<Computer>,
    wanted: Wanted,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let Some(folder) = pick(wanted) else {
            return;
        };
        let saved = computer.store().change(|s| match wanted {
            Wanted::Extra => s.add_backup_extra(folder),
            _ => s.set_backup_folder(folder),
        });
        reply.send(Msg::Backups(Backups::look(&computer)));
        if let Err(e) = saved {
            reply.send(Msg::Notice(format!("The folder could not be saved: {e}")));
        }
    });
}

/// Backs up `folder` no longer.
pub fn forget_backup_folder(computer: Arc<Computer>, folder: PathBuf, reply: Reply) {
    std::thread::spawn(move || {
        // Not saved means only that it is backed up again after the next start.
        let _ = computer.store().change(|s| s.remove_backup_extra(&folder));
        reply.send(Msg::Backups(Backups::look(&computer)));
    });
}

/// Backs up everything.
pub fn back_up(computer: Arc<Computer>, progress: Arc<Progress>, reply: Reply) {
    std::thread::spawn(move || {
        let text = match computer.back_up(None, &progress) {
            Ok(made) if made.left_out.is_empty() => {
                format!("Backed up: {}", size_text(made.size))
            }
            Ok(made) => format!(
                "Backed up: {}. Not in it, because it is gone, a link or cannot be read: {}",
                size_text(made.size),
                some_names(&made.left_out)
            ),
            Err(BackupError::Cancelled) => "The backup was cancelled".to_owned(),
            Err(e) => format!("Nothing was backed up: {e}"),
        };
        reply.send(Msg::Backups(Backups::look(&computer)));
        reply.send(Msg::BackupDone(text));
    });
}

/// Lets the user choose the folder for the zip file of `project`.
pub fn choose_package_folder(pick: FolderPicker, project: Project, reply: Reply) {
    std::thread::spawn(move || {
        if let Some(folder) = pick(Wanted::Package) {
            reply.send(Msg::PackInto(project, folder));
        }
    });
}

/// Writes `project` into a zip file in `folder`.
pub fn pack_project(
    computer: Arc<Computer>,
    project: Project,
    folder: PathBuf,
    progress: Arc<Progress>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let watch = |done, all| {
            progress.set(done, all);
            progress.check().is_ok()
        };
        let home = computer.dirs.home.as_deref();
        let text = match backup::pack(&project, home, &folder, (computer.now)(), &watch) {
            Ok(made) => {
                let done = format!("Packed: {}, {}", made.file.display(), size_text(made.size));
                if made.left_out.is_empty() {
                    done
                } else {
                    let names = some_names(&made.left_out);
                    format!("{done}\nNot in it, because it is a link or cannot be read: {names}")
                }
            }
            Err(BackupError::Cancelled) => "Packing was cancelled".to_owned(),
            Err(e) => format!("The project was not packed: {e}"),
        };
        reply.send(Msg::BackupDone(text));
    });
}

/// Looks what is in the backup `file`.
pub fn open_backup(file: PathBuf, reply: Reply) {
    std::thread::spawn(move || {
        let parts = contents(&file).map_err(|e| e.to_string());
        reply.send(Msg::Parts(file, parts));
    });
}

/// Brings `parts` of the backup `file` back.
pub fn bring_back(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    file: PathBuf,
    parts: Vec<Part>,
    progress: Arc<Progress>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let watch = |done, all| {
            progress.set(done, all);
            true
        };
        // Two hubs would unpack into the same folder. Without a folder for downloads there is no
        // lock, and no other hub that works.
        let lock = computer.lock_work_dir();
        if matches!(lock, Ok(None)) {
            let text = format!("Not brought back: {AT_WORK}");
            reply.send(Msg::BackupDone(text));
            return;
        }
        let (mut back, mut failed) = (Vec::new(), Vec::new());
        for part in &parts {
            let info = part.app.and_then(app_info);
            let name = part_name(part);
            // It would write its old settings over the ones from the backup when it closes.
            let open = info.filter(|app| !installer.closed(&computer, app));
            if let (Some(app), Kind::Settings(_)) = (open, part.kind) {
                failed.push(format!("{name} (please close {} first)", app.name));
                continue;
            }
            match restore(
                &file,
                part,
                &computer.dirs,
                (computer.now)(),
                &free_space,
                &watch,
            ) {
                Ok(dir) if part.kind == Kind::Project => {
                    back.push(format!("{name} in {}", dir.display()));
                }
                Ok(_) => back.push(name),
                Err(e) => failed.push(format!("{name} ({e})")),
            }
        }
        let mut text = Vec::new();
        if !back.is_empty() {
            text.push(format!("Brought back: {}", some_names(&back)));
        }
        if !failed.is_empty() {
            text.push(format!("Not brought back: {}", some_names(&failed)));
        }
        reply.send(Msg::BackupDone(text.join("\n")));
    });
}

/// The free space for a folder that may not be there yet (`None` = unknown).
fn free_space(dir: &Path) -> Option<u64> {
    let there = dir.ancestors().find(|dir| dir.is_dir())?;
    // Some network drives answer 0 because they do not know; a full disk is noticed anyway.
    fs4::available_space(there).ok().filter(|free| *free > 0)
}

/// Removes `app`.
pub fn remove(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    reply: Reply,
) {
    std::thread::spawn(move || {
        activity::show_thread(&format!("Remove {}", app.name));
        let result = installer.remove(&computer, app);
        reply.send(Msg::Local(app.id, computer.detect(app)));
        reply.send(Msg::JobDone(app.id, result));
    });
}

/// Updates the hub itself; [`restart_hub`] comes after it.
pub fn update_hub(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    release: Release,
    progress: Arc<Progress>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        activity::show_thread(&format!("Install {}", HUB.name));
        let result = installer.install(&computer, &HUB, &release, &progress);
        match result {
            Ok(()) => reply.send(Msg::HubInstalled),
            Err(e) => {
                reply.send(Msg::Local(HUB.id, computer.detect(&HUB)));
                reply.send(Msg::JobDone(HUB.id, Err(e)));
            }
        }
    });
}

/// Starts the updated hub, which then updates the apps `waiting`.
pub fn restart_hub(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    waiting: Vec<AppId>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        // Not saved means only that the user has to click again.
        let remember = |apps: &[AppId]| {
            let _ = computer.store().change(|s| s.set_waiting(apps));
        };
        if !waiting.is_empty() {
            remember(&waiting);
        }
        let program = computer.hub.as_ref().map(|h| h.program.as_path());
        match installer.start(program.unwrap_or(Path::new(""))) {
            Ok(()) => reply.send(Msg::HubUpdated),
            Err(e) => {
                // This hub goes on with them itself.
                if !waiting.is_empty() {
                    remember(&[]);
                }
                let text = format!(
                    "The update is installed, but Creative Hub could not start again by itself: {e}"
                );
                reply.send(Msg::Local(HUB.id, computer.detect(&HUB)));
                reply.send(Msg::JobDone(HUB.id, Err(JobError::Other(text))));
            }
        }
    });
}

/// Forgets the apps that the last hub left to this one.
pub fn forget_waiting(computer: Arc<Computer>) {
    std::thread::spawn(move || {
        // Not saved means only that the next hub looks for their updates once more.
        let _ = computer.store().change(|s| s.set_waiting(&[]));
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
pub fn tell(installer: Arc<dyn Installer>, title: String, text: String) {
    std::thread::spawn(move || installer.tell(&title, &text));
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

/// Remembers which new builds the user knows of.
pub fn save_told(computer: Arc<Computer>, builds: Vec<(AppId, u64)>) {
    std::thread::spawn(move || {
        // Not saved means only that the user is told again.
        let _ = computer.store().change(|s| {
            for (id, build) in builds {
                s.tell(id, build);
            }
        });
    });
}

/// Makes the system start the hub, `program`, with the computer, or no longer.
pub fn start_with_computer(
    installer: Arc<dyn Installer>,
    program: Option<PathBuf>,
    on: bool,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let done = match program {
            Some(program) => installer
                .start_with_computer(&program, on)
                .map_err(|e| e.to_string()),
            None => Err("this hub was built by hand".to_owned()),
        };
        if let Err(e) = done {
            reply.send(Msg::NoAutostart(on, e));
        }
    });
}

/// The installed Timesaver, if it can measure without a window.
fn collector(computer: &Computer) -> Option<PathBuf> {
    let installed = computer.detect(app_info(AppId::Timesaver)?);
    measure::program(&installed, computer.env.platform)
}

/// Lets the installed Timesaver measure without a window, if it can.
pub fn measure(installer: Arc<dyn Installer>, computer: Arc<Computer>, reply: Reply) {
    std::thread::spawn(move || {
        let Some(program) = collector(&computer) else {
            return;
        };
        // Another hub may be replacing Timesaver's files; that one goes on with the measuring.
        match computer.lock_work_dir() {
            Ok(None) => return,
            // Nobody installs now, so a pause can only be left over from a hub that was killed.
            Ok(Some(_lock)) => measure::end_pause(&computer.dirs),
            Err(_) => {}
        }
        if let Err(e) = installer.measure(&program, true) {
            let text = format!("Measuring in the background could not be started: {e}");
            reply.send(Msg::Notice(text));
        }
    });
}

/// Tells Timesaver whether the user wants to be measured, also for its own window; ends a running
/// measurement if not.
pub fn allow_measuring(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    prefs: Arc<Mutex<Prefs>>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let (on, noted) = {
            let _one_at_a_time = computer.store();
            // Read only now, so the last of quick clicks counts.
            let on = prefs.lock().unwrap_or_else(PoisonError::into_inner).measure;
            (on, measure::allow(&computer.dirs, on))
        };
        let ended = match collector(&computer) {
            Some(program) if !on => installer.measure(&program, false).and(noted),
            _ => noted,
        };
        if let Err(e) = ended {
            let text = format!("Measuring in the background could not be changed: {e}");
            reply.send(Msg::Notice(text));
        }
    });
}

/// What the window says while there are no measurements.
pub const NOT_MEASURED: &str = "Nothing was measured yet";

/// Reads the summary of what Timesaver measured, to copy it.
pub fn read_measurements(computer: Arc<Computer>, reply: Reply) {
    std::thread::spawn(move || {
        let file = measure::summary(&computer.dirs);
        let text = file.and_then(|file| std::fs::read_to_string(file).ok());
        reply.send(match text.filter(|t| !t.trim().is_empty()) {
            Some(text) => Msg::Copy(text),
            None => Msg::Notice(NOT_MEASURED.to_owned()),
        });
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
        reply.send(Msg::Copy(text));
    });
}

/// Remembers that the user changed whether `id` is updated automatically.
pub fn save_auto(computer: Arc<Computer>, id: AppId) {
    std::thread::spawn(move || {
        // Not saved means only that the hub starts with the former choice.
        let _ = computer.store().change(|s| s.change_auto(id));
    });
}

/// Looks for the projects of all apps.
pub fn look_for_projects(computer: Arc<Computer>, reply: Reply) {
    std::thread::spawn(move || reply.send(Msg::Projects(Projects::look(&computer))));
}

/// Changes the user's collections of projects and remembers them.
pub fn change_collections(
    computer: Arc<Computer>,
    change: impl FnOnce(&mut Settings) + Send + 'static,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let saved = computer.store().change(change);
        reply.send(Msg::Projects(Projects::look(&computer)));
        if let Err(e) = saved {
            reply.send(Msg::Notice(format!("The change could not be saved: {e}")));
        }
    });
}

/// Starts the program file `program` of `app` with `args` and reports if it ends with an error.
pub fn start(
    installer: Arc<dyn Installer>,
    computer: Arc<Computer>,
    app: &'static AppInfo,
    program: PathBuf,
    args: Vec<OsString>,
    reply: Reply,
) {
    std::thread::spawn(move || {
        let output = computer.output_file(app.id);
        let problem = match installer.run_app(&program, &args, output.as_deref()) {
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
        let Some(picked) = pick(Wanted::App(app)) else {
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
    fn a_release_check_looks_at_the_computer_first() {
        let tmp = tempfile::tempdir().unwrap();
        let source = Arc::new(Recorder::default());
        let msgs = messages(|reply| check_releases(source, &computer(tmp.path()), reply));
        assert_eq!(msgs.len(), 2 * catalog().len());
        for app in catalog() {
            let of =
                |m: &&Msg| matches!(m, Msg::Local(id, _) | Msg::Latest(id, _) if *id == app.id);
            let both: Vec<_> = msgs.iter().filter(of).collect();
            assert!(matches!(both[..], [Msg::Local(..), Msg::Latest(..)]));
        }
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
