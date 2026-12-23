//! Installing or updating one app: download, check, install, look at the result.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

use hub_core::catalog::{AppInfo, Platform};
use hub_core::command::{linux_package, problem, setup, CommandLine};
use hub_core::install::{Fingerprint, InstallKind, Installed, Record};
use hub_core::package::{check_address, unpack, verify, PackageError};
use hub_core::release::{expected_sha256, Asset, Release};
use hub_core::running::{blocking, blocking_setup, Process};
use hub_core::status::pick_asset;
use hub_core::swap::replace_files;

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
}

/// How far a job is, shared between its worker and the window.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
    /// 0 = downloading, 1 = cancelled, 2 = installing. One value, so that a job is either
    /// cancelled or installs, never both.
    state: AtomicU8,
    /// The job needs the user's answer to a system prompt.
    prompt: AtomicBool,
}

const DOWNLOADING: u8 = 0;
const CANCELLED: u8 = 1;
const INSTALLING: u8 = 2;

impl Progress {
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
            _ => Stage::Downloading,
        }
    }

    /// Asks the job to stop; does nothing once it installs.
    pub fn cancel(&self) {
        let _ =
            self.state
                .compare_exchange(DOWNLOADING, CANCELLED, Ordering::SeqCst, Ordering::SeqCst);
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

/// What the hub does to the system outside its own files.
pub trait System: Send + Sync {
    /// The running programs.
    fn processes(&self) -> std::io::Result<Vec<Process>>;
    /// Downloads `url` into `file`; stops soon after a cancel.
    fn download(&self, url: &str, file: &Path, progress: &Progress) -> Result<(), JobError>;
    /// Runs a program to its end; its exit code (`None` = stopped).
    fn run(&self, command: &CommandLine) -> std::io::Result<Option<i32>>;
    /// Starts a program that goes on when the hub closes.
    fn launch(&self, program: &Path, args: &[OsString]) -> std::io::Result<()>;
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
    /// Starts the program file `program`.
    fn start(&self, program: &Path) -> std::io::Result<()>;
}

/// Refuses if `app` runs.
fn check_closed(
    system: &dyn System,
    computer: &Computer,
    app: &AppInfo,
    installed: &Installed,
) -> Result<(), JobError> {
    let platform = computer.env.platform;
    let processes = system.processes().map_err(|e| {
        JobError::Other(format!(
            "Nothing was changed: the running programs could not be listed: {e}"
        ))
    })?;
    let mut found = None;
    if let Installed::Installed { dir, .. } = installed {
        found = blocking(app, platform, dir, &processes);
        // The folder may be a link; running programs are listed by their real place.
        if let (None, Ok(real)) = (found, dir.canonicalize()) {
            found = blocking(app, platform, &real, &processes);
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
        found = found.or_else(|| blocking_setup(app, &processes));
    }
    match found {
        Some(name) => Err(JobError::Running(name.to_owned())),
        None => Ok(()),
    }
}

/// The checksum `asset` must have; asks for the release's checksum list if GitHub gave none.
pub(crate) fn checksum(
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
            system.download(&list.url, &file, &Progress::default())?;
            sums = Some(std::fs::read_to_string(&file).map_err(PackageError::Io)?);
        }
    }
    expected_sha256(asset, sums.as_deref())
        .ok_or_else(|| JobError::Other("The release has no checksum, so it is not used".to_owned()))
}

/// Installs or updates `app` with `release`: the whole job.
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

/// Removes the folder `dir` with everything in it, if it exists.
pub(crate) fn clear(dir: &Path) -> Result<(), JobError> {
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
    let sha256 = checksum(system, app, release, asset, work)?;
    let file = work.join(&asset.name);
    system.download(&asset.url, &file, progress)?;
    verify(&file, &sha256)?;
    put_in_place(system, computer, app, before, &file, &|prompt| {
        // The download took a while: the user may have started the app meanwhile.
        check_closed(system, computer, app, before)?;
        progress.begin_install(prompt)
    })?;
    confirm(computer, app, release, chosen.as_deref())
}

/// Installs the checked `file` over `before`. `ready` is asked right before anything changes;
/// it gets whether the system will ask the user for permission.
pub(crate) fn put_in_place(
    system: &dyn System,
    computer: &Computer,
    app: &AppInfo,
    before: &Installed,
    file: &Path,
    ready: &dyn Fn(bool) -> Result<(), JobError>,
) -> Result<(), JobError> {
    let (dir, kind) = match before {
        Installed::Installed { dir, kind, .. } => (Some(dir.as_path()), Some(*kind)),
        Installed::NotInstalled => (None, None),
    };
    if let (Some(InstallKind::Portable), Some(dir)) = (kind, dir) {
        let files = file.with_file_name("files");
        let new = unpack(file, &files, app.program(computer.env.platform))?;
        ready(false)?;
        replace_files(&new, dir).map_err(|e| JobError::Other(format!("Update failed: {e}")))?;
    } else {
        let command = match computer.env.platform {
            Platform::Windows => Some(setup(app.setup_kind, file, dir, &system_root())),
            Platform::Linux => {
                let system = match kind {
                    Some(InstallKind::LinuxPackage(system)) => system,
                    _ => computer.env.package_system,
                };
                linux_package(system, file)
            }
        }
        .ok_or_else(|| JobError::Other("This system has no package manager".to_owned()))?;
        ready(true)?;
        let code = system
            .run(&command)
            .map_err(|e| JobError::Other(format!("The installer could not be started: {e}")))?;
        if let Some(text) = problem(computer.env.platform == Platform::Linux, code) {
            return Err(JobError::Other(text));
        }
    }
    Ok(())
}

/// The Windows folder.
fn system_root() -> PathBuf {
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
pub(crate) mod tests {
    use std::io::Write;
    use std::sync::Mutex;

    use hub_core::catalog::{app, AppId};
    use hub_core::install::{Env, PackageSystem};
    use hub_core::release::ReleaseVersion;
    use sha2::{Digest, Sha256};

    use super::*;

    /// A made-up system: `file` is what every download gives.
    #[derive(Default)]
    pub(crate) struct Fake {
        pub(crate) file: Vec<u8>,
        /// One list of running programs per question; the last one stays.
        pub(crate) running: Mutex<Vec<Vec<Process>>>,
        /// Files a setup writes.
        pub(crate) writes: Vec<(PathBuf, &'static str)>,
        pub(crate) code: Option<i32>,
        pub(crate) cancel: bool,
        pub(crate) commands: Mutex<Vec<CommandLine>>,
        /// Arguments of the programs started.
        pub(crate) launched: Mutex<Vec<Vec<OsString>>>,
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

        fn download(&self, _: &str, file: &Path, progress: &Progress) -> Result<(), JobError> {
            if self.cancel {
                progress.cancel();
            }
            std::fs::write(file, &self.file).unwrap();
            progress.check()
        }

        fn run(&self, command: &CommandLine) -> std::io::Result<Option<i32>> {
            assert!(command.program.is_file(), "the setup was not downloaded");
            self.commands.lock().unwrap().push(command.clone());
            for (file, content) in &self.writes {
                std::fs::create_dir_all(file.parent().unwrap())?;
                std::fs::write(file, content)?;
            }
            Ok(self.code)
        }

        fn launch(&self, program: &Path, args: &[OsString]) -> std::io::Result<()> {
            assert!(program.is_file(), "the helper is not there");
            self.launched.lock().unwrap().push(args.to_vec());
            Ok(())
        }
    }

    pub(crate) fn sha256(bytes: &[u8]) -> String {
        let hash = Sha256::digest(bytes);
        hash.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub(crate) fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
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
        let error = bench.install(&fake, &release(b"setup")).unwrap_err();
        assert_eq!(error, "Cancelled");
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
