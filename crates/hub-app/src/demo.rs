//! `--demo`: a fixed fake Windows computer with a few made-up installs, so the window shows
//! every kind of card without network and without touching real installs.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hub_core::backup::UserDirs;
use hub_core::catalog::{catalog, AppInfo, DirTemplate, Platform, HUB};
use hub_core::install::{candidate_dirs, Env, Installed, PackageSystem};
use hub_core::package::PackageError;
use hub_core::release::Release;
use serde_json::json;

use crate::computer::{Computer, OwnCopy};
use crate::job::{Installer, JobError, Progress};
use crate::worker::Wanted;

/// Steps of a made-up download.
const STEPS: u64 = 40;

/// Pretends to download, and "installs" by writing the new `build.txt` into the demo folder.
#[derive(Debug)]
pub struct DemoInstaller {
    /// Pause between two steps of the download.
    pub pause: Duration,
}

/// Refuses a folder that is not the demo's, whatever the settings say: the demo must not touch
/// a real app.
fn check_own(computer: &Computer, dir: &Path) -> Result<(), JobError> {
    let own = [&computer.env.local_app_data, &computer.env.program_files];
    if own.into_iter().flatten().any(|base| dir.starts_with(base)) {
        return Ok(());
    }
    Err(JobError::Other(
        "The demo changes only its own made-up apps".to_owned(),
    ))
}

impl Installer for DemoInstaller {
    fn install(
        &self,
        computer: &Computer,
        app: &'static AppInfo,
        release: &Release,
        progress: &Progress,
    ) -> Result<(), JobError> {
        for step in 0..=STEPS {
            progress.check()?;
            progress.set(step * 1_000_000, STEPS * 1_000_000);
            std::thread::sleep(self.pause);
        }
        progress.begin_install(false)?;
        std::thread::sleep(self.pause * 20);
        let dir = match computer.detect(app) {
            Installed::Installed { dir, .. } => Some(dir),
            Installed::NotInstalled => candidate_dirs(app, &computer.env, None).pop(),
        };
        if let Some(dir) = dir {
            check_own(computer, &dir)?;
            install(&dir, app.exe_windows).map_err(PackageError::Io)?;
            if let Some(build) = release.version.build {
                std::fs::write(dir.join("build.txt"), format!("{build}\n"))
                    .map_err(PackageError::Io)?;
            }
        }
        Ok(())
    }

    fn remove(&self, computer: &Computer, app: &'static AppInfo) -> Result<(), JobError> {
        std::thread::sleep(self.pause * 20);
        if let Installed::Installed { dir, .. } = computer.detect(app) {
            check_own(computer, &dir)?;
            std::fs::remove_file(dir.join(app.exe_windows)).map_err(PackageError::Io)?;
        }
        Ok(())
    }

    fn start(&self, _program: &Path) -> io::Result<()> {
        Err(io::Error::other("this is only the demo"))
    }

    fn run_app(&self, program: &Path, _: &[OsString], _: Option<&Path>) -> io::Result<bool> {
        self.start(program).map(|()| true)
    }

    fn system_name(&self) -> String {
        "made up for the demo".to_owned()
    }

    fn closed(&self, _computer: &Computer, _app: &AppInfo) -> bool {
        true
    }

    fn start_with_computer(&self, _: &Path, _: bool) -> io::Result<()> {
        Ok(())
    }

    fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn tell(&self, _title: &str, _text: &str) {}
}

/// The folder "Locate…" gives for `app` in the demo: an old portable copy. The user is not
/// asked for a folder, so the demo never meets a real app.
pub fn chosen_folder(root: &Path, app: &AppInfo) -> PathBuf {
    let chosen = root.join("LocalAppData").join("Chosen by hand");
    chosen.join(app.name)
}

/// The folder that is chosen in the demo, for apps and backups alike: always one of its own.
pub fn picked_folder(root: &Path, wanted: Wanted) -> PathBuf {
    match wanted {
        Wanted::App(app) => chosen_folder(root, app),
        Wanted::Backups | Wanted::Package => root.join("Backups"),
        Wanted::Extra => root.join("Home").join("Samples"),
    }
}

/// The made-up user's folders.
pub fn user_dirs(root: &Path) -> UserDirs {
    let home = root.join("Home");
    let app_data = home.join("AppData").join("Roaming");
    UserDirs {
        platform: Platform::Windows,
        home: Some(home),
        config: Some(app_data.clone()),
        data: Some(app_data),
        state: None,
    }
}

/// Makes up a few settings and projects to back up.
fn user_files(root: &Path) -> io::Result<()> {
    let home = root.join("Home");
    let song = home
        .join("Music")
        .join("First song")
        .join("First song.musiton");
    let game = home.join("Games").join("Maze").join("Maze.ungineproj");
    let data = home.join("AppData").join("Roaming");
    for (file, text) in [
        (song.clone(), "a song".to_owned()),
        (game.clone(), "a game".to_owned()),
        (home.join("Samples").join("kick.wav"), "a sound".to_owned()),
        (
            data.join("Musiton").join("config").join("settings.json"),
            json!({ "recent_projects": [song] }).to_string(),
        ),
        (
            data.join("Ungine").join("recent_projects.json"),
            json!({ "projects": [{ "file": game }] }).to_string(),
        ),
    ] {
        std::fs::create_dir_all(file.parent().unwrap_or(root))?;
        std::fs::write(file, text)?;
    }
    Ok(())
}

/// The made-up old copy of the hub itself.
pub fn own_copy(root: &Path) -> OwnCopy {
    let dir = root.join("LocalAppData").join(HUB.name);
    OwnCopy {
        program: dir.join(HUB.exe_windows),
        build: 1,
    }
}

/// Builds the fake install folders under `root` (removing earlier ones) and returns the
/// computer they belong to. By catalog order, apps are installed with an old build, installed
/// without `build.txt`, or not installed; apps without a portable download as Setup installs.
pub fn prepare(root: &Path) -> io::Result<Env> {
    if root.exists() {
        std::fs::remove_dir_all(root)?;
    }
    let local_app_data = root.join("LocalAppData");
    let program_files = root.join("ProgramFiles");
    for (i, app) in catalog().iter().enumerate() {
        let Some(base) = app.dirs_windows.iter().find_map(|d| match d {
            DirTemplate::LocalAppData(name) => Some(local_app_data.join(name)),
            DirTemplate::ProgramFiles(name) => Some(program_files.join(name)),
            DirTemplate::Absolute(_) => None,
        }) else {
            continue;
        };
        match i % 3 {
            0 => {
                install(&base, app.exe_windows)?;
                std::fs::write(base.join("build.txt"), "1\n")?;
            }
            1 => install(&base, app.exe_windows)?,
            _ => continue,
        }
        // An app without a portable download can only have come from its installer.
        if app.assets.portable.is_none() {
            std::fs::write(base.join("uninstall.exe"), b"")?;
        }
    }
    install(&local_app_data.join(HUB.name), HUB.exe_windows)?;
    user_files(root)?;
    for app in catalog() {
        let chosen = chosen_folder(root, app);
        install(&chosen, app.exe_windows)?;
        std::fs::write(chosen.join("build.txt"), "1\n")?;
    }
    Ok(Env {
        platform: Platform::Windows,
        local_app_data: Some(local_app_data),
        program_files: Some(program_files),
        package_system: PackageSystem::None,
    })
}

/// An empty program file `exe` in `dir`.
fn install(dir: &Path, exe: &str) -> io::Result<()> {
    let program = dir.join(exe);
    std::fs::create_dir_all(program.parent().unwrap_or(dir))?;
    std::fs::write(program, b"")
}

/// The demo's own folder: inside `%TEMP%` on Windows, `~/.cache` on Linux (never a shared
/// `/tmp`).
pub fn default_root() -> Option<PathBuf> {
    // An empty or relative folder would put the demo wherever the hub was started.
    let dir = |var: &str| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        dir("TEMP")
    } else {
        dir("XDG_CACHE_HOME").or_else(|| Some(dir("HOME")?.join(".cache")))
    }?;
    Some(base.join("creative-hub-demo"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepare_makes_a_fake_windows_computer_again_and_again() {
        let root = tempfile::tempdir().unwrap();
        let demo = root.path().join("demo");
        let env = prepare(&demo).unwrap();
        assert_eq!(env.platform, Platform::Windows);
        assert_eq!(env.local_app_data, Some(demo.join("LocalAppData")));
        assert!(demo
            .join("ProgramFiles/Ungine/bin/UngineEditor.exe")
            .is_file());
        let plan = hub_core::backup::plan(&user_dirs(&demo), None, &[], &[]);
        assert_eq!((plan.items.len(), plan.missing.len()), (4, 0));
        // Running it twice starts from a clean tree.
        assert_eq!(prepare(&demo).unwrap(), env);
    }

    #[test]
    fn the_demo_never_touches_a_real_app() {
        let tmp = tempfile::tempdir().unwrap();
        let real = tmp.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        std::fs::write(real.join("Ambiton.exe"), "mine").unwrap();
        let env = prepare(&tmp.path().join("demo")).unwrap();
        let computer = Computer::new(env, None, tmp.path().join("settings.json"));
        let ambiton = hub_core::catalog::app(hub_core::catalog::AppId::Ambiton).unwrap();
        let chosen = real.clone();
        computer
            .store()
            .change(|s| s.set_folder(ambiton.id, chosen))
            .unwrap();
        let release = crate::view::tests::release(Some(12), None);
        let demo = DemoInstaller {
            pause: Duration::ZERO,
        };
        assert!(demo
            .install(&computer, ambiton, &release, &Progress::default())
            .is_err());
        assert!(demo.remove(&computer, ambiton).is_err());
        let program = std::fs::read_to_string(real.join("Ambiton.exe")).unwrap();
        assert_eq!(program, "mine");
    }

    #[test]
    fn a_demo_install_shows_up_with_its_build() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("demo");
        let env = prepare(&root).unwrap();
        let computer = Computer::new(env, None, root.join("settings.json"));
        let ambiton = hub_core::catalog::app(hub_core::catalog::AppId::Ambiton).unwrap();
        assert_eq!(computer.detect(ambiton), Installed::NotInstalled);
        let release = crate::view::tests::release(Some(12), None);
        let demo = DemoInstaller {
            pause: Duration::ZERO,
        };
        demo.install(&computer, ambiton, &release, &Progress::default())
            .unwrap();
        assert!(matches!(
            computer.detect(ambiton),
            Installed::Installed {
                build: Some(12),
                ..
            }
        ));
    }
}
