//! Installing, updating or removing one app: download, check, install, look at the result.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

use hub_core::catalog::{AppId, AppInfo, Platform};
use hub_core::command::{linux_package, problem, remove_package, setup, uninstall, CommandLine};
use hub_core::install::{
    correct_build_file, uninstaller, Fingerprint, InstallKind, Installed, Record,
};
use hub_core::measure;
use hub_core::package::{check_address, unpack, verify, PackageError};
use hub_core::release::{expected_sha256, Asset, Release};
use hub_core::running::{blocking, blocking_setup, Process};
use hub_core::status::pick_asset;
use hub_core::swap::replace_files;
use trace_client::zone;

use crate::computer::Computer;

/// Why an app was not installed; the text is shown on its card.
#[derive(Debug, thiserror::Error)]
pub enum JobError {
    /// The user pressed "Cancel".
    #[error("Cancelled")]
    Cancelled,
    /// The app, or a helper program of it, is running.
    #[error("Please close {0} first, then try again")]
    Running(String),
    /// The release file or the folder for it is not usable.
    #[error("Nothing was changed: {0}")]
    Package(#[from] PackageError),
    /// Anything else.
    #[error("{0}")]
    Other(String),
}

/// What a job is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Downloading; can be cancelled.
    Downloading,
    /// Installing; must not be interrupted.
    Installing,
    /// Removing; must not be interrupted.
    Removing,
    /// Backing up; can be cancelled.
    Saving,
    /// Bringing back a backup; must not be interrupted.
    Restoring,
}

/// How far a job is, shared between its worker and the window.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    /// 0 = downloading or backing up, 1 = cancelled, 2 = installing, 3 = removing, 4 = bringing
    /// back. One value, so that a job is either
    /// cancelled or installs, never both.
    state: AtomicU8,
    /// Backing up, not downloading.
    saving: AtomicBool,
    /// The hub closes.
    leaving: AtomicBool,
    /// The job needs the user's answer to a system prompt.
    prompt: AtomicBool,
}

const DOWNLOADING: u8 = 0;
const CANCELLED: u8 = 1;
const INSTALLING: u8 = 2;
const REMOVING: u8 = 3;
const RESTORING: u8 = 4;

impl Progress {
    /// The progress of a removal, for which the system asks the user for permission.
    pub fn removal() -> Self {
        Progress {
            state: REMOVING.into(),
            prompt: true.into(),
            ..Progress::default()
        }
    }

    /// The progress of bringing back a backup.
    pub fn restoring() -> Self {
        Progress {
            state: RESTORING.into(),
            ..Progress::default()
        }
    }

    /// Notes whether the job backs up now; before and after that it downloads.
    pub fn set_saving(&self, saving: bool) {
        self.set(0, 0);
        self.saving.store(saving, Ordering::SeqCst);
    }

    /// Notes how many bytes have arrived, of how many (0 = unknown).
    pub fn set(&self, done: u64, total: u64) {
        self.done.store(done, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    /// Bytes that have arrived, and all bytes (0 = unknown).
    pub fn bytes(&self) -> (u64, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }

    /// What the job is doing.
    pub fn stage(&self) -> Stage {
        match self.state.load(Ordering::SeqCst) {
            INSTALLING => Stage::Installing,
            REMOVING => Stage::Removing,
            RESTORING => Stage::Restoring,
            _ if self.saving.load(Ordering::SeqCst) => Stage::Saving,
            _ => Stage::Downloading,
        }
    }

    /// Asks the job to stop; does nothing once it installs.
    pub fn cancel(&self) {
        let _ =
            self.state
                .compare_exchange(DOWNLOADING, CANCELLED, Ordering::SeqCst, Ordering::SeqCst);
    }

    /// Asks the job to stop because the hub closes, not because the user does not want it.
    pub fn leave(&self) {
        self.leaving.store(true, Ordering::SeqCst);
        self.cancel();
    }

    /// Whether the hub closes.
    pub fn leaving(&self) -> bool {
        self.leaving.load(Ordering::SeqCst)
    }

    /// An error if the user cancelled.
    pub fn check(&self) -> Result<(), JobError> {
        if self.state.load(Ordering::SeqCst) == CANCELLED {
            return Err(JobError::Cancelled);
        }
        Ok(())
    }

    /// Starts installing, unless the user cancelled before. `prompt`: the system will ask the
    /// user for permission.
    pub fn begin_install(&self, prompt: bool) -> Result<(), JobError> {
        self.prompt.store(prompt, Ordering::SeqCst);
        self.state
            .compare_exchange(DOWNLOADING, INSTALLING, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| ())
            .map_err(|_| JobError::Cancelled)
    }

    /// Whether the system asks the user for permission.
    pub fn prompt(&self) -> bool {
        self.prompt.load(Ordering::SeqCst)
    }
}

/// Most bytes of a release file whose size GitHub does not say.
const MAX_DOWNLOAD: u64 = 4 << 30;
/// Most bytes of a list of checksums.
const MAX_SUMS: u64 = 1 << 20;

/// What the hub does to the system outside its own files.
pub trait System: Send + Sync {
    /// The running programs.
    fn processes(&self) -> std::io::Result<Vec<Process>>;
    /// Downloads `url` into `file`; stops soon after a cancel, and with an error once more than
    /// `most` bytes arrive.
    fn download(
        &self,
        url: &str,
        file: &Path,
        most: u64,
        progress: &Progress,
    ) -> Result<(), JobError>;
    /// Runs a program to its end; its exit code (`None` = stopped).
    fn run(&self, command: &CommandLine) -> std::io::Result<Option<i32>>;
    /// Waits a moment before something is looked at again.
    fn pause(&self);
}

/// Installs and starts apps: for real, or made up for the demo. Both take a while: call them
/// on a worker thread.
pub trait Installer: Send + Sync {
    /// Installs or updates `app` with `release`.
    fn install(
        &self,
        computer: &Computer,
        app: &'static AppInfo,
        release: &Release,
        progress: &Progress,
    ) -> Result<(), JobError>;
    /// Removes `app`; the user's own files stay.
    fn remove(&self, computer: &Computer, app: &'static AppInfo) -> Result<(), JobError>;
    /// Whether `app` is closed, so that its files can be replaced.
    fn closed(&self, computer: &Computer, app: &AppInfo) -> bool;
    /// Starts the program file `program`.
    fn start(&self, program: &Path) -> std::io::Result<()>;
    /// Starts the program file `program` with `args` and waits until it ends; whether it ended
    /// without an error. What it writes about problems goes into the file `output`.
    fn run_app(
        &self,
        program: &Path,
        args: &[OsString],
        output: Option<&Path>,
    ) -> std::io::Result<bool>;
    /// Name and version of the system, for problem reports.
    fn system_name(&self) -> String;
    /// Starts the hub's own program without a window when the user logs in, or no longer.
    fn start_with_computer(&self, program: &Path, on: bool) -> std::io::Result<()>;
    /// Lets the Timesaver with the file `program` measure without a window, or ends that.
    fn measure(&self, program: &Path, on: bool) -> std::io::Result<()>;
    /// Shows a message on the desktop, if the system can.
    fn tell(&self, title: &str, text: &str);
}

/// How often it is looked whether Timesaver has ended, with a [`System::pause`] in between.
const LOOKS: usize = 30;

/// Keeps the apps from starting the measuring again while `app`, if it is Timesaver, is replaced.
/// Only after the download, when the window can no longer be closed, and only with the work lock:
/// whoever holds that deletes what a killed hub left over.
fn pause_measuring(computer: &Computer, app: &AppInfo) -> Option<measure::Paused> {
    (app.id == AppId::Timesaver).then(|| measure::pause(&computer.dirs))
}

/// Lets a Timesaver that only measures end, before its files are replaced. Not reported as
/// [`JobError::Running`]: the user sees no window to close.
fn stop_measuring(
    system: &dyn System,
    computer: &Computer,
    app: &AppInfo,
    installed: &Installed,
) -> Result<(), JobError> {
    if app.id != AppId::Timesaver {
        return Ok(());
    }
    if let Some(program) = measure::program(installed, computer.env.platform) {
        // If that fails, it is still among the running programs.
        let _ = system.run(&measure::stop(program));
    }
    for _ in 0..LOOKS {
        let mut measuring = processes(system)?;
        measuring.retain(measure::is_measuring);
        if check_running(computer, app, installed, &measuring).is_ok() {
            return Ok(());
        }
        // It has written everything, but its program ends a moment later.
        system.pause();
    }
    Err(JobError::Other(
        "Nothing was changed: Timesaver still measures in the background. Switch that off under \
         Settings, Advanced, then try again"
            .to_owned(),
    ))
}

/// Refuses if `app` runs.
fn check_closed(
    system: &dyn System,
    computer: &Computer,
    app: &AppInfo,
    installed: &Installed,
) -> Result<(), JobError> {
    check_running(computer, app, installed, &processes(system)?)
}

/// The running programs.
fn processes(system: &dyn System) -> Result<Vec<Process>, JobError> {
    zone!("List running programs");
    system.processes().map_err(|e| {
        JobError::Other(format!(
            "Nothing was changed: the running programs could not be listed: {e}"
        ))
    })
}

/// Refuses if `app` is one of `processes`.
fn check_running(
    computer: &Computer,
    app: &AppInfo,
    installed: &Installed,
    processes: &[Process],
) -> Result<(), JobError> {
    let platform = computer.env.platform;
    let mut found = None;
    if let Installed::Installed { dir, .. } = installed {
        found = blocking(app, platform, dir, processes);
        // The folder may be a link; running programs are listed by their real place.
        if let (None, Ok(real)) = (found, dir.canonicalize()) {
            found = blocking(app, platform, &real, processes);
        }
    }
    let portable = matches!(
        installed,
        Installed::Installed {
            kind: InstallKind::Portable,
            ..
        }
    );
    if platform == Platform::Windows && !portable {
        found = found.or_else(|| blocking_setup(app, processes));
    }
    match found {
        Some(_) if app.id == AppId::Hub => Err(JobError::Other(
            "Please close the other Creative Hub window first, then try again".to_owned(),
        )),
        Some(name) => Err(JobError::Running(name.to_owned())),
        None => Ok(()),
    }
}

/// Whether `app` is closed. If that cannot be found out, it counts as closed: the install checks
/// again and says what is wrong. A Timesaver that only measures is ended by the install.
pub fn closed(system: &dyn System, computer: &Computer, app: &AppInfo) -> bool {
    let answer = processes(system).and_then(|mut processes| {
        processes.retain(|p| app.id != AppId::Timesaver || !measure::is_measuring(p));
        check_running(computer, app, &computer.detect(app), &processes)
    });
    !matches!(answer, Err(JobError::Running(_)))
}

/// The checksum `asset` must have; asks for the release's checksum list if GitHub gave none.
fn checksum(
    system: &dyn System,
    app: &AppInfo,
    release: &Release,
    asset: &Asset,
    dir: &Path,
) -> Result<String, JobError> {
    let mut sums = None;
    if asset.sha256.is_none() {
        if let Some(list) = release.sums_file() {
            check_address(app, list)?;
            let file = dir.join("sums");
            zone!("Download checksums");
            system.download(&list.url, &file, MAX_SUMS, &Progress::default())?;
            sums = Some(std::fs::read_to_string(&file).map_err(PackageError::Io)?);
        }
    }
    expected_sha256(asset, sums.as_deref())
        .ok_or_else(|| JobError::Other("The release has no checksum, so it is not used".to_owned()))
}

/// Installs or updates `app` with `release`: the whole job. The hub itself can be updated while
/// it runs: Windows lets the file of a running program be moved, and Linux package managers
/// replace it.
pub fn install(
    system: &dyn System,
    computer: &Computer,
    app: &'static AppInfo,
    release: &Release,
    progress: &Progress,
) -> Result<(), JobError> {
    let before = computer.detect(app);
    if let Installed::Installed {
        kind: InstallKind::ChosenFolder,
        dir,
        ..
    } = &before
    {
        // The window asks first; this holds if the folder was chosen in between.
        return Err(JobError::Other(format!(
            "Nothing was changed: the files in {} may not be replaced yet",
            dir.display()
        )));
    }
    let asset = pick_asset(app, &before, &computer.env, release)
        .filter(|_| app.verified)
        .ok_or_else(|| JobError::Other("There is no download for this system".to_owned()))?;
    check_address(app, asset)?;
    stop_measuring(system, computer, app, &before)?;
    check_closed(system, computer, app, &before)?;
    let (work, _lock) = computer.lock_work_dir()?.ok_or_else(|| {
        JobError::Other("Another Creative Hub is installing something; please wait".to_owned())
    })?;
    let dir = work.join(app.id.key());
    clear(&dir)?;
    std::fs::create_dir(&dir).map_err(PackageError::Io)?;
    let result = install_in(
        system, computer, app, release, progress, &before, asset, &dir,
    );
    // Leftovers are cleared by the next job of this app.
    let _ = clear(&dir);
    result
}

/// Removes `app` with its own uninstaller or the package manager. The user's own files stay,
/// also those in the install folder.
pub fn remove(
    system: &dyn System,
    computer: &Computer,
    app: &'static AppInfo,
) -> Result<(), JobError> {
    let before = computer.detect(app);
    let Installed::Installed { dir, kind, .. } = &before else {
        return Err(JobError::Other(
            "The app is not installed any more".to_owned(),
        ));
    };
    let uninstaller = uninstaller(dir);
    let command = match (kind, &uninstaller) {
        (InstallKind::Setup, Some(file)) => Some(uninstall(app.setup_kind, file, dir)),
        (InstallKind::LinuxPackage(system), _) => remove_package(*system, app.linux_package),
        _ => None,
    }
    .ok_or_else(|| JobError::Other("The hub cannot remove this kind of install".to_owned()))?;
    let (_, _lock) = computer.lock_work_dir()?.ok_or_else(|| {
        JobError::Other("Another Creative Hub is installing something; please wait".to_owned())
    })?;
    let _paused = pause_measuring(computer, app);
    stop_measuring(system, computer, app, &before)?;
    check_closed(system, computer, app, &before)?;
    let code = {
        zone!("Run uninstaller");
        system.run(&command)
    }
    .map_err(|e| JobError::Other(format!("The removal could not be started: {e}")))?;
    if let Some(text) = problem(computer.env.platform == Platform::Linux, code) {
        return Err(JobError::Other(text));
    }
    if dir.join(app.program(computer.env.platform)).exists() {
        return Err(JobError::Other(
            "The uninstaller finished, but the app is still there".to_owned(),
        ));
    }
    if let Some(file) = uninstaller {
        // It could not remove itself. In a folder of the system it stays behind, harmless. The
        // folder goes only if it is empty.
        let _ = std::fs::remove_file(file);
        let _ = std::fs::remove_dir(dir);
    }
    // Not saved does no harm: the note counts only for the very same program file.
    let _ = computer.store().change(|s| s.set_record(app.id, None));
    Ok(())
}

/// Removes the folder `dir` with everything in it, if it exists.
fn clear(dir: &Path) -> Result<(), JobError> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(PackageError::Io(e).into()),
        _ => Ok(()),
    }
}

/// [`install`] with its download folder `work`.
#[allow(clippy::too_many_arguments)]
fn install_in(
    system: &dyn System,
    computer: &Computer,
    app: &'static AppInfo,
    release: &Release,
    progress: &Progress,
    before: &Installed,
    asset: &Asset,
    work: &Path,
) -> Result<(), JobError> {
    let chosen = chosen_folder(computer, app);
    let program = |i: &Installed| match i {
        Installed::Installed { dir, .. } => Some(dir.join(app.program(computer.env.platform))),
        Installed::NotInstalled => None,
    };
    let old_program = program(before).and_then(|p| Fingerprint::of(&p));
    let sha256 = checksum(system, app, release, asset, work)?;
    let file = work.join(&asset.name);
    {
        zone!("Download");
        system.download(
            &asset.url,
            &file,
            asset.size.unwrap_or(MAX_DOWNLOAD),
            progress,
        )?;
    }
    {
        zone!("Check download");
        verify(&file, &sha256)?;
    }
    let (dir, kind) = match before {
        Installed::Installed { dir, kind, .. } => (Some(dir.as_path()), Some(*kind)),
        Installed::NotInstalled => (None, None),
    };
    if let (Some(InstallKind::Portable), Some(dir)) = (kind, dir) {
        let program = app.program(computer.env.platform);
        let new = {
            zone!("Unpack");
            unpack(&file, &work.join("files"), program)?
        };
        let _paused = pause_measuring(computer, app);
        // The download took a while: the user may have started the app meanwhile.
        stop_measuring(system, computer, app, before)?;
        check_closed(system, computer, app, before)?;
        progress.begin_install(false)?;
        zone!("Replace files");
        replace_files(&new, dir, program)
            .map_err(|e| JobError::Other(format!("Update failed: {e}")))?;
    } else {
        let command = match computer.env.platform {
            Platform::Windows => Some(setup(app.setup_kind, &file, dir)),
            Platform::Linux => {
                let system = match kind {
                    Some(InstallKind::LinuxPackage(system)) => system,
                    _ => computer.env.package_system,
                };
                linux_package(system, &file)
            }
        }
        .ok_or_else(|| JobError::Other("This system has no package manager".to_owned()))?;
        let _paused = pause_measuring(computer, app);
        stop_measuring(system, computer, app, before)?;
        check_closed(system, computer, app, before)?;
        progress.begin_install(true)?;
        zone!("Run installer");
        let code = system
            .run(&command)
            .map_err(|e| JobError::Other(format!("The installer could not be started: {e}")))?;
        if let Some(text) = problem(computer.env.platform == Platform::Linux, code) {
            return Err(JobError::Other(text));
        }
    }
    let after = computer.detect(app);
    let new_program = program(&after).and_then(|p| Fingerprint::of(&p));
    if computer.env.platform == Platform::Windows && new_program != old_program {
        correct_stale_build(app, before, &after, release);
    }
    confirm(computer, app, release, chosen.as_deref())
}

/// An older build may come without a `build.txt`; the one of the newer build then stays in the
/// folder on Windows and has to be corrected. Call it only if the program file has changed.
fn correct_stale_build(app: &AppInfo, before: &Installed, after: &Installed, release: &Release) {
    let build = |i: &Installed| match i {
        Installed::Installed { build, .. } => *build,
        Installed::NotInstalled => None,
    };
    let (Installed::Installed { dir, .. }, Some(new)) = (after, release.version.build) else {
        return;
    };
    if build(before) == build(after) && build(before) > Some(new) {
        // If it cannot be written, the job reports that the build did not change.
        let program = dir.join(app.program(Platform::Windows));
        let _ = correct_build_file(dir, &program, new);
    }
}

/// The Windows folder.
pub fn system_root() -> PathBuf {
    std::env::var_os("SystemRoot").map_or_else(|| r"C:\Windows".into(), PathBuf::from)
}

/// The folder the user chose for `app`.
fn chosen_folder(computer: &Computer, app: &AppInfo) -> Option<PathBuf> {
    let store = computer.store();
    store.settings().folder(app.id).map(Path::to_path_buf)
}

/// Checks that the app is now there with the new build, and notes the build if the app itself
/// does not tell it. `chosen`: the folder the user had chosen when the job began.
fn confirm(
    computer: &Computer,
    app: &AppInfo,
    release: &Release,
    chosen: Option<&Path>,
) -> Result<(), JobError> {
    if chosen_folder(computer, app).as_deref() != chosen {
        // The user chose another folder meanwhile; what lies there was not updated.
        return Ok(());
    }
    let Installed::Installed { dir, build, .. } = computer.detect(app) else {
        return Err(JobError::Other(
            "The installer finished, but the app was not found: choose its folder with Locate…"
                .to_owned(),
        ));
    };
    let Some(new) = release.version.build else {
        return Ok(());
    };
    match build {
        Some(build) if build == new => Ok(()),
        Some(build) => Err(JobError::Other(format!(
            "The installer finished, but build {build} is still installed"
        ))),
        None => {
            let program = dir.join(app.program(computer.env.platform));
            let record = Fingerprint::of(&program).map(|program| Record {
                build: new,
                program,
            });
            // Not saved means only that the card says "build unknown" next time.
            let _ = computer.store().change(|s| s.set_record(app.id, record));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
