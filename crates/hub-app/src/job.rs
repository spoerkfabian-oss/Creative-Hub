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
mod tests {
    use std::io::Write;
    use std::sync::Mutex;

    use hub_core::catalog::{app, AppId, HUB};
    use hub_core::install::{Env, PackageSystem};
    use hub_core::release::ReleaseVersion;
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::computer::OwnCopy;

    /// A made-up system: `file` is what every download gives.
    #[derive(Default)]
    struct Fake {
        file: Vec<u8>,
        /// One list of running programs per question; the last one stays.
        running: Mutex<Vec<Vec<Process>>>,
        /// Files a setup writes.
        writes: Vec<(PathBuf, &'static str)>,
        /// Files an uninstaller deletes.
        deletes: Vec<PathBuf>,
        code: Option<i32>,
        cancel: bool,
        /// How much each download could bring at most.
        allowed: Mutex<Vec<u64>>,
        commands: Mutex<Vec<CommandLine>>,
        /// A file, and whether it was there at each command.
        watched: PathBuf,
        seen: Mutex<Vec<bool>>,
    }

    impl System for Fake {
        fn processes(&self) -> std::io::Result<Vec<Process>> {
            let mut lists = self.running.lock().unwrap();
            Ok(if lists.len() > 1 {
                lists.remove(0)
            } else {
                lists.first().cloned().unwrap_or_default()
            })
        }

        fn download(
            &self,
            _: &str,
            file: &Path,
            most: u64,
            progress: &Progress,
        ) -> Result<(), JobError> {
            if self.cancel {
                progress.cancel();
            }
            self.allowed.lock().unwrap().push(most);
            std::fs::write(file, &self.file).unwrap();
            progress.check()
        }

        fn run(&self, command: &CommandLine) -> std::io::Result<Option<i32>> {
            assert!(command.program.is_file(), "the setup was not downloaded");
            self.commands.lock().unwrap().push(command.clone());
            self.seen.lock().unwrap().push(self.watched.exists());
            for (file, content) in &self.writes {
                std::fs::create_dir_all(file.parent().unwrap())?;
                std::fs::write(file, content)?;
            }
            for file in &self.deletes {
                std::fs::remove_file(file)?;
            }
            Ok(self.code)
        }

        fn pause(&self) {}
    }

    fn sha256(bytes: &[u8]) -> String {
        let hash = Sha256::digest(bytes);
        hash.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, content) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    struct Bench {
        tmp: tempfile::TempDir,
        computer: Computer,
        progress: Progress,
    }

    impl Bench {
        /// A made-up Windows computer.
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let env = Env {
                platform: Platform::Windows,
                local_app_data: Some(tmp.path().join("local")),
                program_files: None,
                package_system: PackageSystem::None,
            };
            let computer = Computer::new(
                env,
                Some(tmp.path().join("work")),
                tmp.path().join("settings.json"),
            );
            Bench {
                tmp,
                computer,
                progress: Progress::default(),
            }
        }

        fn musiton(&self, file: &str) -> PathBuf {
            self.tmp.path().join("local").join("Musiton").join(file)
        }

        fn put(&self, file: &str, content: &str) {
            let file = self.musiton(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, content).unwrap();
        }

        fn read(&self, file: &str) -> String {
            std::fs::read_to_string(self.musiton(file)).unwrap()
        }

        fn build(&self) -> Option<u64> {
            match self.computer.detect(app(AppId::Musiton).unwrap()) {
                Installed::Installed { build, .. } => build,
                Installed::NotInstalled => panic!("not installed"),
            }
        }

        fn install(&self, fake: &Fake, release: &Release) -> Result<(), String> {
            let musiton = app(AppId::Musiton).unwrap();
            let result = install(fake, &self.computer, musiton, release, &self.progress);
            // Nothing stays behind.
            assert!(!self.tmp.path().join("work").join("musiton").exists());
            result.map_err(|e| e.to_string())
        }
    }

    /// Musiton build 42; every file has the checksum of `file`.
    fn release(file: &[u8]) -> Release {
        let asset = |name: &str| Asset {
            name: name.to_owned(),
            url: format!(
                "https://github.com/spoerkfabian-oss/Musiton/releases/download/build-42/{name}"
            ),
            sha256: Some(sha256(file)),
            size: Some(43_000_000),
        };
        Release {
            version: ReleaseVersion {
                build: Some(42),
                semver: None,
            },
            notes: String::new(),
            assets: vec![asset("Musiton-setup.exe"), asset("Musiton-portable.zip")],
        }
    }

    fn running(path: PathBuf) -> Vec<Process> {
        vec![Process {
            name: "Musiton.exe".to_owned(),
            program: Some(path),
            args: Vec::new(),
        }]
    }

    #[test]
    fn a_fresh_install_runs_the_setup_and_remembers_the_build() {
        let bench = Bench::new();
        let fake = Fake {
            file: b"setup".to_vec(),
            writes: vec![(bench.musiton("Musiton.exe"), "new")],
            code: Some(0),
            ..Fake::default()
        };
        bench.install(&fake, &release(b"setup")).unwrap();
        let commands = fake.commands.lock().unwrap();
        assert_eq!(commands[0].args, ["/P"]);
        assert_eq!(commands[0].raw_arg, None);
        assert_eq!(bench.build(), Some(42));
        assert_eq!(bench.progress.stage(), Stage::Installing);
    }

    #[test]
    fn an_older_build_without_a_build_file_is_recognised() {
        for setup in [false, true] {
            let bench = Bench::new();
            bench.put("Musiton.exe", "newer program");
            bench.put("build.txt", "43");
            if setup {
                bench.put("uninstall.exe", "x");
            }
            let file = zip_of(&[("Musiton.exe", "older")]);
            let release = release(&file);
            let mut fake = Fake {
                file,
                code: Some(0),
                ..Fake::default()
            };
            if setup {
                // A setup that says it worked but changed nothing is still noticed.
                let error = bench.install(&fake, &release).unwrap_err();
                assert!(error.contains("build 43 is still"), "{error}");
                fake.writes = vec![(bench.musiton("Musiton.exe"), "older")];
            }
            let again = Bench {
                progress: Progress::default(),
                ..bench
            };
            again.install(&fake, &release).unwrap();
            assert_eq!(again.build(), Some(42));
        }
    }

    #[test]
    fn a_timesaver_that_only_measures_ends_before_its_files_are_replaced() {
        let mut bench = Bench::new();
        bench.computer.dirs.state = Some(bench.tmp.path().to_owned());
        let off = bench.tmp.path().join("TimesaverRecordings/collect.off");
        let timesaver = app(AppId::Timesaver).unwrap();
        let dir = bench.tmp.path().join("local").join("Timesaver");
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("Timesaver.exe");
        for file in ["Timesaver.exe", "uninstall.exe"] {
            std::fs::write(dir.join(file), "x").unwrap();
        }
        std::fs::write(dir.join("build.txt"), measure::SINCE.to_string()).unwrap();
        let process = |args: &[&str]| Process {
            name: "Timesaver.exe".to_owned(),
            program: Some(program.clone()),
            args: args.iter().map(Into::into).collect(),
        };
        let fake = |args: &[&str]| Fake {
            running: Mutex::new(vec![vec![process(args)]]),
            code: Some(0),
            ..Fake::default()
        };
        // Whoever waits for a closed window need not wait for the measuring.
        assert!(closed(&fake(&["--collect"]), &bench.computer, timesaver));
        assert!(!closed(&fake(&[]), &bench.computer, timesaver));

        // It did not end: nothing is changed, and nothing waits for a window to be closed.
        let stop = measure::stop(program.clone());
        let stuck = fake(&["--collect"]);
        let error = remove(&stuck, &bench.computer, timesaver).unwrap_err();
        assert!(error.to_string().contains("still measures"), "{error}");
        assert_eq!(*stuck.commands.lock().unwrap(), vec![stop.clone()]);

        // It ends a moment after the command.
        let ends = || Fake {
            file: b"setup".to_vec(),
            running: Mutex::new(vec![vec![process(&["--collect"])], Vec::new()]),
            code: Some(0),
            watched: off.clone(),
            ..Fake::default()
        };
        let fake = ends();
        let _ = remove(&fake, &bench.computer, timesaver);
        let commands = fake.commands.lock().unwrap();
        assert_eq!(commands[0], stop);
        assert!(commands[1].program.ends_with("uninstall.exe"));
        // Meanwhile no app that opens can start it again; afterwards it may go on.
        assert_eq!(*fake.seen.lock().unwrap(), [true, true]);
        assert!(!off.exists());

        let mut release = release(b"setup");
        release.assets[0].name = "Timesaver-setup.exe".to_owned();
        release.assets[0].url = release.assets[0].url.replace("Musiton", "Timesaver");
        let fake = ends();
        let _ = install(&fake, &bench.computer, timesaver, &release, &bench.progress);
        let commands = fake.commands.lock().unwrap();
        // Before the download, and again after it.
        assert_eq!(commands[..2], [stop.clone(), stop]);
        assert!(commands[2].program.ends_with("Timesaver-setup.exe"));
        assert_eq!(*fake.seen.lock().unwrap(), [false, true, true]);
        assert!(!off.exists());
    }

    #[test]
    fn a_removal_leaves_only_the_users_files() {
        for song in [None, Some("song.musiton")] {
            let bench = Bench::new();
            let files = ["Musiton.exe", "uninstall.exe"].into_iter().chain(song);
            files.for_each(|file| bench.put(file, "x"));
            let fake = Fake {
                deletes: vec![bench.musiton("Musiton.exe")],
                code: Some(0),
                ..Fake::default()
            };
            let musiton = app(AppId::Musiton).unwrap();
            remove(&fake, &bench.computer, musiton).unwrap();
            assert_eq!(bench.computer.detect(musiton), Installed::NotInstalled);
            assert!(!bench.musiton("uninstall.exe").exists());
            let dir = bench.musiton("");
            assert_eq!(dir.exists(), song.is_some());
            assert!(song.is_none_or(|song| dir.join(song).is_file()));
        }
    }

    #[test]
    fn a_removal_that_may_not_or_does_not_happen_changes_nothing() {
        let bench = Bench::new();
        let musiton = app(AppId::Musiton).unwrap();
        let attempt = |fake: &Fake| {
            let result = remove(fake, &bench.computer, musiton);
            let ran = !fake.commands.lock().unwrap().is_empty();
            (result.unwrap_err().to_string(), ran)
        };
        bench.put("Musiton.exe", "x");
        // A portable copy has no uninstaller, and the user's files may lie in it.
        let (text, ran) = attempt(&Fake::default());
        assert!(text.contains("cannot remove") && !ran, "{text}");
        bench.put("uninstall.exe", "x");
        let (text, ran) = attempt(&Fake {
            running: Mutex::new(vec![running(bench.musiton("Musiton.exe"))]),
            ..Fake::default()
        });
        assert!(text.contains("close Musiton.exe") && !ran, "{text}");
        for (code, says) in [(Some(2), "code 2"), (Some(0), "still there")] {
            let (text, ran) = attempt(&Fake {
                code,
                ..Fake::default()
            });
            assert!(text.contains(says) && ran, "{text}");
        }
        assert!(bench.musiton("uninstall.exe").exists());
    }

    #[test]
    fn a_portable_copy_gets_new_files_and_keeps_the_users() {
        let bench = Bench::new();
        bench.put("Musiton.exe", "old");
        bench.put("build.txt", "41");
        bench.put("song.musiton", "mine");
        let file = zip_of(&[("Musiton.exe", "new"), ("build.txt", "42\n")]);
        let release = release(&file);
        let fake = Fake {
            file,
            ..Fake::default()
        };
        bench.install(&fake, &release).unwrap();
        assert_eq!(bench.read("Musiton.exe"), "new");
        assert_eq!(bench.read("song.musiton"), "mine");
        assert_eq!(bench.build(), Some(42));
    }

    #[test]
    fn a_chosen_folder_is_replaced_only_with_the_users_word() {
        let bench = Bench::new();
        bench.put("Musiton.exe", "own build");
        let file = zip_of(&[("Musiton.exe", "new")]);
        let release = release(&file);
        let fake = Fake {
            file,
            ..Fake::default()
        };
        let dir = bench.tmp.path().join("local").join("Musiton");
        let change = |f: &dyn Fn(&mut hub_core::settings::Settings)| {
            bench.computer.store().change(|s| f(s)).unwrap();
        };
        change(&|s| s.set_folder(AppId::Musiton, dir.clone()));
        let error = bench.install(&fake, &release).unwrap_err();
        assert!(error.contains("may not be replaced"), "{error}");
        assert_eq!(bench.read("Musiton.exe"), "own build");
        change(&|s| s.agree_to_folder(AppId::Musiton, &dir));
        bench.install(&fake, &release).unwrap();
        assert_eq!(bench.read("Musiton.exe"), "new");
    }

    #[test]
    fn a_folder_chosen_during_the_job_gets_no_record() {
        let bench = Bench::new();
        bench.put("Musiton.exe", "own build");
        let dir = bench.tmp.path().join("local").join("Musiton");
        let mut store = bench.computer.store();
        store
            .change(|s| s.set_folder(AppId::Musiton, dir.clone()))
            .unwrap();
        drop(store);
        let musiton = app(AppId::Musiton).unwrap();
        confirm(&bench.computer, musiton, &release(b""), None).unwrap();
        assert_eq!(bench.build(), None);
        confirm(&bench.computer, musiton, &release(b""), Some(&dir)).unwrap();
        assert_eq!(bench.build(), Some(42));
    }

    #[test]
    fn a_running_app_is_never_replaced() {
        let bench = Bench::new();
        bench.put("Musiton.exe", "old");
        let file = zip_of(&[("Musiton.exe", "new")]);
        let release = release(&file);
        let open = || running(bench.musiton("Musiton.exe"));
        // Open from the start, and opened during the download.
        for lists in [vec![open()], vec![Vec::new(), open()]] {
            let fake = Fake {
                file: file.clone(),
                running: Mutex::new(lists),
                ..Fake::default()
            };
            let error = bench.install(&fake, &release).unwrap_err();
            assert!(error.contains("close Musiton.exe"), "{error}");
            assert_eq!(bench.read("Musiton.exe"), "old");
        }
    }

    #[test]
    fn a_setup_never_meets_a_running_copy_elsewhere() {
        let bench = Bench::new();
        let fake = || Fake {
            file: b"setup".to_vec(),
            running: Mutex::new(vec![running(PathBuf::from("D:/Other/Musiton.exe"))]),
            ..Fake::default()
        };
        // Neither a fresh install nor the update of another copy.
        for _ in 0..2 {
            let fake = fake();
            let error = bench.install(&fake, &release(b"setup")).unwrap_err();
            assert!(error.contains("close Musiton.exe"), "{error}");
            assert!(fake.commands.lock().unwrap().is_empty());
            bench.put("Musiton.exe", "old");
            bench.put("uninstall.exe", "");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_running_app_behind_a_link_is_found() {
        let bench = Bench::new();
        let real = bench.tmp.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("Musiton.exe"), "old").unwrap();
        std::fs::create_dir_all(bench.tmp.path().join("local")).unwrap();
        let link = bench.tmp.path().join("local").join("Musiton");
        std::os::unix::fs::symlink(&real, link).unwrap();
        let real = real.canonicalize().unwrap();
        let fake = Fake {
            running: Mutex::new(vec![running(real.join("Musiton.exe"))]),
            ..Fake::default()
        };
        let error = bench.install(&fake, &release(b"zip")).unwrap_err();
        assert!(error.contains("close Musiton.exe"), "{error}");
    }

    /// A recording in memory.
    #[derive(Clone, Default)]
    struct Recording(std::sync::Arc<Mutex<Vec<u8>>>);

    impl Write for Recording {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_steps_of_an_install_are_in_the_recording() {
        let bench = Bench::new();
        let fake = Fake {
            file: b"setup".to_vec(),
            writes: vec![
                (bench.musiton("Musiton.exe"), "new"),
                (bench.musiton("build.txt"), "42\n"),
            ],
            code: Some(0),
            ..Fake::default()
        };
        let recording = Recording::default();
        let session =
            trace_client::Session::start_with(recording.clone(), trace_client::Config::default())
                .unwrap();
        session.handle().register_thread("Install Musiton");
        bench.install(&fake, &release(b"setup")).unwrap();
        session.finish().unwrap();

        let bytes = recording.0.lock().unwrap();
        let mut reader = trace_format::TraceReader::new(bytes.as_slice()).unwrap();
        let (mut names, mut steps) = (std::collections::HashMap::new(), Vec::new());
        while let Some(chunk) = reader.next_chunk().unwrap() {
            match chunk {
                trace_format::Chunk::Strings(texts) => {
                    names.extend(texts.into_iter().map(|t| (t.id, t.text)));
                }
                trace_format::Chunk::Events(block) => {
                    for event in block.events {
                        if let trace_format::EventKind::ZoneBegin { name } = event.kind {
                            steps.push(names[&name].clone());
                        }
                    }
                }
                _ => {}
            }
        }
        assert_eq!(
            steps,
            [
                "List running programs",
                "Download",
                "Check download",
                "List running programs",
                "Run installer",
            ]
        );
    }

    #[test]
    fn a_damaged_download_changes_nothing() {
        let bench = Bench::new();
        bench.put("Musiton.exe", "old");
        let fake = Fake {
            file: b"something else".to_vec(),
            ..Fake::default()
        };
        let error = bench.install(&fake, &release(b"zip")).unwrap_err();
        assert!(error.contains("checksum"), "{error}");
        assert_eq!(bench.read("Musiton.exe"), "old");
    }

    #[test]
    fn without_a_checksum_nothing_is_downloaded() {
        let bench = Bench::new();
        let mut release = release(b"setup");
        for asset in &mut release.assets {
            asset.sha256 = None;
        }
        let error = bench.install(&Fake::default(), &release).unwrap_err();
        assert!(error.contains("no checksum"), "{error}");
    }

    #[test]
    fn cancelling_stops_before_the_installation() {
        let bench = Bench::new();
        let fake = Fake {
            file: b"setup".to_vec(),
            cancel: true,
            ..Fake::default()
        };
        let mut release = release(b"setup");
        for size in [Some(5), None] {
            release.assets.iter_mut().for_each(|a| a.size = size);
            let error = bench.install(&fake, &release).unwrap_err();
            assert_eq!(error, "Cancelled");
        }
        assert_eq!(*fake.allowed.lock().unwrap(), [5, MAX_DOWNLOAD]);
        assert!(fake.commands.lock().unwrap().is_empty());
    }

    #[test]
    fn a_setup_that_did_not_do_its_work_is_reported() {
        let bench = Bench::new();
        let fake = |code| Fake {
            file: b"setup".to_vec(),
            code,
            ..Fake::default()
        };
        let run = |code| {
            let bench = Bench {
                progress: Progress::default(),
                ..Bench::new()
            };
            bench.install(&fake(code), &release(b"setup")).unwrap_err()
        };
        assert!(run(Some(2)).contains("code 2"));
        assert!(run(None).contains("stopped"));
        assert!(run(Some(0)).contains("not found"));

        bench.put("Musiton.exe", "old");
        bench.put("uninstall.exe", "");
        bench.put("build.txt", "41");
        let error = bench
            .install(&fake(Some(0)), &release(b"setup"))
            .unwrap_err();
        assert!(error.contains("build 41 is still"), "{error}");
    }

    /// Runs a Windows update of the hub `running` (a file name) in a folder of its own, which
    /// also holds the uninstaller of something else; gives the folder too.
    fn update_hub(running: &str, fake: &Fake) -> (Result<(), JobError>, String, bool) {
        let mut bench = Bench::new();
        let dir = bench.tmp.path().join("Downloads");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("creative-hub.exe"), "old").unwrap();
        std::fs::write(dir.join("uninstall.exe"), "").unwrap();
        let hub = OwnCopy {
            program: dir.join(running),
            build: 11,
        };
        bench.computer = bench.computer.with_hub(Some(hub));
        let mut release = release(&fake.file);
        for asset in &mut release.assets {
            asset.name = asset.name.replace("Musiton", "CreativeHub");
            asset.url = asset.url.replace("/Musiton/", "/Creative-Hub/");
        }
        let result = install(fake, &bench.computer, &HUB, &release, &bench.progress);
        let program = std::fs::read_to_string(dir.join("creative-hub.exe")).unwrap();
        (result, program, fake.commands.lock().unwrap().is_empty())
    }

    #[test]
    fn the_hub_replaces_its_own_files_without_a_setup() {
        let fake = Fake {
            file: zip_of(&[("creative-hub.exe", "new"), ("build.txt", "42")]),
            ..Fake::default()
        };
        let (result, program, no_setup) = update_hub("creative-hub.exe", &fake);
        result.unwrap();
        assert_eq!((program.as_str(), no_setup), ("new", true));
    }

    #[test]
    fn a_renamed_hub_is_left_alone() {
        let fake = Fake {
            file: zip_of(&[("creative-hub.exe", "new"), ("build.txt", "42")]),
            ..Fake::default()
        };
        let (result, program, no_setup) = update_hub("creative-hub (1).exe", &fake);
        assert!(result.is_err());
        assert_eq!((program.as_str(), no_setup), ("old", true));
    }

    #[test]
    fn one_hub_installs_at_a_time() {
        let bench = Bench::new();
        let _other = bench.computer.lock_work_dir().unwrap().unwrap();
        let error = bench
            .install(&Fake::default(), &release(b"setup"))
            .unwrap_err();
        assert!(error.contains("Another Creative Hub"), "{error}");
    }

    #[test]
    fn a_job_is_cancelled_or_installs_never_both() {
        let progress = Progress::default();
        progress.begin_install(false).unwrap();
        progress.cancel();
        progress.check().unwrap();
        let progress = Progress::default();
        progress.cancel();
        assert!(progress.begin_install(false).is_err());
        assert_eq!(progress.stage(), Stage::Downloading);
    }
}
