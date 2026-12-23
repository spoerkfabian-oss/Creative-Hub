//! The hub's own update. A program cannot replace itself while it runs, so the hub downloads
//! and checks the new version, starts a copy of itself as a helper and closes. The helper
//! (`--apply-update`) waits until the hub is closed, installs like any other app is installed
//! and starts the hub again.

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hub_core::catalog::{AppInfo, HUB};
use hub_core::install::{Fingerprint, InstallKind, Installed};
use hub_core::package::{check_address, verify, PackageError};
use hub_core::release::Release;
use hub_core::running::runs_anywhere;
use hub_core::status::pick_asset;

use crate::computer::Computer;
use crate::job::{checksum, clear, put_in_place, Installer, JobError, Progress, System};
use crate::system::RealSystem;

/// The command line option that makes the program the helper.
pub const APPLY: &str = "--apply-update";

/// The helper's file name. Not the hub's own: the Windows setup ends every program of that name.
const HELPER: &str = if cfg!(windows) {
    "creative-hub-updater.exe"
} else {
    "creative-hub-updater"
};

/// How often the helper looks whether the hub is closed, and the pause in between.
const TRIES: u32 = 150;
const PAUSE: Duration = Duration::from_millis(200);

/// This program's build number, set by the release build (`None` = built by hand).
pub fn current_build() -> Option<u64> {
    option_env!("CREATIVE_HUB_BUILD")?.parse().ok()
}

/// Refuses while another hub runs; the caller itself does not count.
fn no_other_hub(system: &dyn System) -> Result<(), JobError> {
    let processes = system
        .processes()
        .map_err(|e| JobError::Other(format!("the running programs could not be listed: {e}")))?;
    if runs_anywhere(&HUB, &processes) {
        return Err(JobError::Other(
            "Please close the other Creative Hub window first, then try again".to_owned(),
        ));
    }
    Ok(())
}

/// Refuses early, while the window is still there, if files in `dir` cannot be replaced.
fn check_writable(dir: &Path) -> Result<(), JobError> {
    let file = dir.join(".creative-hub-test");
    std::fs::write(&file, "")
        .and_then(|()| std::fs::remove_file(&file))
        .map_err(|e| {
            JobError::Other(format!(
                "Creative Hub may not change its own folder {}: {e}",
                dir.display()
            ))
        })
}

/// Downloads and checks `release` and starts the helper; the hub must close right after.
/// `exe` is the running program.
pub fn prepare(
    system: &dyn System,
    computer: &Computer,
    release: &Release,
    progress: &Progress,
    exe: &Path,
) -> Result<(), JobError> {
    let installed = computer.detect(&HUB);
    let (Installed::Installed { dir, kind, .. }, Some(asset)) = (
        &installed,
        pick_asset(&HUB, &installed, &computer.env, release),
    ) else {
        return Err(JobError::Other(
            "This copy of Creative Hub cannot update itself".to_owned(),
        ));
    };
    check_address(&HUB, asset)?;
    if *kind == InstallKind::Portable {
        check_writable(dir)?;
    }
    no_other_hub(system)?;
    let (work, _lock) = computer.lock_work_dir()?.ok_or_else(|| {
        JobError::Other("Another Creative Hub is installing something; please wait".to_owned())
    })?;
    let work = work.join(HUB.id.key());
    clear(&work)?;
    std::fs::create_dir(&work).map_err(PackageError::Io)?;
    let run = || {
        let sha256 = checksum(system, &HUB, release, asset, &work)?;
        let file = work.join(&asset.name);
        system.download(&asset.url, &file, progress)?;
        verify(&file, &sha256)?;
        let helper = work.join(HELPER);
        std::fs::copy(exe, &helper).map_err(PackageError::Io)?;
        no_other_hub(system)?;
        progress.begin_install(matches!(kind, InstallKind::LinuxPackage(_)))?;
        let args = [APPLY.into(), file.into(), sha256.into(), dir.into()];
        system
            .launch(&helper, &args)
            .map_err(|e| JobError::Other(format!("The update could not be started: {e}")))
    };
    let result = run();
    if result.is_err() {
        // Leftovers are cleared at the next start.
        let _ = clear(&work);
    }
    result
}

/// Waits until the hub is closed and the download folder is free, and locks it.
fn wait_for_hub(
    system: &dyn System,
    computer: &Computer,
    pause: &dyn Fn(),
) -> Result<File, JobError> {
    for _ in 0..TRIES {
        if no_other_hub(system).is_ok() {
            if let Some((_, lock)) = computer.lock_work_dir()? {
                return Ok(lock);
            }
        }
        pause();
    }
    Err(JobError::Other(
        "Creative Hub did not close in time; nothing was changed".to_owned(),
    ))
}

/// The helper's work: installs `file` over the hub that `computer` knows as its own.
pub fn apply(
    system: &dyn System,
    computer: &Computer,
    file: &Path,
    sha256: &str,
    pause: &dyn Fn(),
) -> Result<(), JobError> {
    let _lock = wait_for_hub(system, computer, pause)?;
    verify(file, sha256)?;
    let installed = computer.detect(&HUB);
    let Installed::Installed { dir, kind, .. } = &installed else {
        return Err(JobError::Other(
            "Creative Hub is no longer in its folder".to_owned(),
        ));
    };
    let program = dir.join(HUB.program(computer.env.platform));
    let old = Fingerprint::of(&program);
    let hub: &AppInfo = &HUB;
    put_in_place(system, computer, hub, &installed, file, &|_| {
        no_other_hub(system)
    })?;
    // An installer can end well without having done anything; an exchange of files cannot.
    if *kind != InstallKind::Portable && old.is_some() && Fingerprint::of(&program) == old {
        return Err(JobError::Other(
            "the installer finished, but the old version is still there".to_owned(),
        ));
    }
    Ok(())
}

/// Runs the helper with the arguments after [`APPLY`]: installs, notes a problem for the hub
/// and starts the hub again.
pub fn run_helper(mut args: impl Iterator<Item = OsString>) -> anyhow::Result<()> {
    let (Some(file), Some(sha256), Some(dir)) = (args.next(), args.next(), args.next()) else {
        anyhow::bail!("{APPLY} is only for Creative Hub itself");
    };
    let (file, dir) = (PathBuf::from(file), PathBuf::from(dir));
    let system = RealSystem::default();
    let program = dir.join(HUB.program(hub_core::catalog::Platform::current()));
    let computer = Computer::real()
        .ok_or_else(|| anyhow::anyhow!("your home folder is unknown"))?
        .with_own(dir, current_build());
    // Held until the hub starts again; without it a hub opened meanwhile only gets no notice.
    let notice = computer.lock_own_update();
    let result = apply(
        &system,
        &computer,
        &file,
        &sha256.to_string_lossy(),
        &|| std::thread::sleep(PAUSE),
    );
    if let Err(e) = result {
        computer.note_own_problem(&format!("Creative Hub was not updated: {e}"));
    }
    drop(notice);
    // A hub that did not close is still there; the user needs no second one.
    if no_other_hub(&system).is_ok() {
        system.start(&program)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use hub_core::install::{Env, PackageSystem};
    use hub_core::release::{Asset, ReleaseVersion};
    use hub_core::running::Process;

    use super::*;
    use crate::job::tests::{sha256, zip_of, Fake};
    use hub_core::catalog::Platform;

    /// A made-up Windows computer with the portable hub build 1.
    struct Bench {
        tmp: tempfile::TempDir,
        computer: Computer,
    }

    impl Bench {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let env = Env {
                platform: Platform::Windows,
                local_app_data: None,
                program_files: None,
                package_system: PackageSystem::None,
            };
            let dir = tmp.path().join("hub");
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("creative-hub.exe"), "old").unwrap();
            std::fs::write(dir.join("mine.txt"), "mine").unwrap();
            let work = Some(tmp.path().join("work"));
            let computer =
                Computer::new(env, work, tmp.path().join("settings.json")).with_own(dir, Some(1));
            Bench { tmp, computer }
        }

        fn read(&self, file: &str) -> String {
            std::fs::read_to_string(self.tmp.path().join("hub").join(file)).unwrap()
        }

        fn download(&self) -> PathBuf {
            self.tmp.path().join("work").join("creative-hub")
        }

        fn prepare(&self, fake: &Fake, progress: &Progress) -> Result<(), String> {
            let exe = self.tmp.path().join("hub").join("creative-hub.exe");
            let release = release(&fake.file);
            prepare(fake, &self.computer, &release, progress, &exe).map_err(|e| e.to_string())
        }

        /// Runs the helper with the arguments the hub started it with.
        fn apply(&self, fake: &Fake) -> Result<(), String> {
            let args = fake.launched.lock().unwrap().remove(0);
            assert_eq!(args[0], APPLY);
            assert_eq!(args[3], self.tmp.path().join("hub"));
            let sha256 = args[2].to_str().unwrap();
            apply(fake, &self.computer, Path::new(&args[1]), sha256, &|| {})
                .map_err(|e| e.to_string())
        }
    }

    fn release(file: &[u8]) -> Release {
        let asset = |name: &str| Asset {
            name: name.to_owned(),
            url: format!(
                "https://github.com/{}/releases/download/build-2/{name}",
                HUB.repo
            ),
            sha256: Some(sha256(file)),
        };
        Release {
            version: ReleaseVersion {
                build: Some(2),
                semver: None,
            },
            notes: String::new(),
            assets: vec![
                asset("CreativeHub-setup.exe"),
                asset("CreativeHub-portable.zip"),
            ],
        }
    }

    fn new_hub() -> Fake {
        Fake {
            file: zip_of(&[("creative-hub.exe", "new"), ("build.txt", "2")]),
            ..Fake::default()
        }
    }

    fn hub_runs() -> Vec<Process> {
        vec![Process {
            name: "creative-hub.exe".to_owned(),
            program: None,
        }]
    }

    #[test]
    fn a_portable_hub_is_replaced_after_it_closed() {
        let (bench, fake) = (Bench::new(), new_hub());
        bench.prepare(&fake, &Progress::default()).unwrap();
        // The hub still runs: nothing has changed yet.
        assert_eq!(bench.read("creative-hub.exe"), "old");
        *fake.running.lock().unwrap() = vec![hub_runs(), hub_runs(), Vec::new()];
        bench.apply(&fake).unwrap();
        assert_eq!(bench.read("creative-hub.exe"), "new");
        assert_eq!(bench.read("mine.txt"), "mine");
        bench.computer.clear_own_download();
        assert!(!bench.download().exists());
    }

    #[test]
    fn an_installed_hub_runs_its_setup() {
        let bench = Bench::new();
        let dir = bench.tmp.path().join("hub");
        std::fs::write(dir.join("uninstall.exe"), "").unwrap();
        let exe = dir.join("creative-hub.exe");
        // The last setup says that all went well, but changes nothing.
        for (code, writes, problem) in [
            (0, vec![(exe, "the new one")], None),
            (2, Vec::new(), Some("code 2")),
            (0, Vec::new(), Some("still there")),
        ] {
            let fake = Fake {
                file: b"setup".to_vec(),
                code: Some(code),
                writes,
                ..Fake::default()
            };
            bench.prepare(&fake, &Progress::default()).unwrap();
            let result = bench.apply(&fake);
            match problem {
                Some(text) => assert!(result.unwrap_err().contains(text)),
                None => result.unwrap(),
            }
            let commands = fake.commands.lock().unwrap();
            assert!(commands[0].program.ends_with("CreativeHub-setup.exe"));
            assert_eq!(commands[0].args, ["/P"]);
        }
    }

    #[test]
    fn an_interrupted_exchange_of_the_hub_is_undone() {
        let bench = Bench::new();
        let dir = bench.tmp.path().join("hub");
        let kept = dir.join(".creative-hub-update").join("old");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("build.txt"), "1").unwrap();
        std::fs::write(dir.join("build.txt"), "2").unwrap();
        bench.computer.recover();
        assert_eq!(bench.read("build.txt"), "1");
        assert!(!dir.join(".creative-hub-update").exists());
    }

    #[test]
    fn a_hub_opened_meanwhile_knows_of_the_update() {
        let bench = Bench::new();
        assert!(!bench.computer.own_update_runs());
        bench.computer.lock_work_dir().unwrap().unwrap();
        assert!(!bench.computer.own_update_runs());
        let helper = bench.computer.lock_own_update().unwrap();
        assert!(bench.computer.own_update_runs());
        drop(helper);
        assert!(!bench.computer.own_update_runs());
    }

    #[test]
    fn a_folder_that_cannot_be_changed_is_refused_early() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(check_writable(tmp.path()).is_ok());
        assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 0);
        assert!(check_writable(&tmp.path().join("missing")).is_err());
    }

    #[test]
    fn a_hub_that_stays_open_is_not_replaced() {
        let (bench, fake) = (Bench::new(), new_hub());
        bench.prepare(&fake, &Progress::default()).unwrap();
        *fake.running.lock().unwrap() = vec![hub_runs()];
        assert!(bench.apply(&fake).unwrap_err().contains("did not close"));
        assert_eq!(bench.read("creative-hub.exe"), "old");
    }

    #[test]
    fn a_package_changed_after_the_check_is_refused() {
        let (bench, fake) = (Bench::new(), new_hub());
        bench.prepare(&fake, &Progress::default()).unwrap();
        std::fs::write(bench.download().join("CreativeHub-portable.zip"), "x").unwrap();
        assert!(bench.apply(&fake).unwrap_err().contains("checksum"));
        assert_eq!(bench.read("creative-hub.exe"), "old");
    }

    #[test]
    fn nothing_starts_after_a_problem() {
        let bench = Bench::new();
        let other_window = Fake {
            running: Mutex::new(vec![hub_runs()]),
            ..new_hub()
        };
        let cancelled = Fake {
            cancel: true,
            ..new_hub()
        };
        for (fake, text) in [
            (other_window, "other Creative Hub"),
            (cancelled, "Cancelled"),
        ] {
            let error = bench.prepare(&fake, &Progress::default()).unwrap_err();
            assert!(error.contains(text), "{error}");
            assert!(fake.launched.lock().unwrap().is_empty());
            assert!(!bench.download().exists());
        }
    }
}
