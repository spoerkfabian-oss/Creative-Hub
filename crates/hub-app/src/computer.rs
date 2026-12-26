//! This computer as the workers see it: its folders, what is installed and what the hub
//! remembers.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hub_core::catalog::{catalog, AppId, AppInfo, Platform, HUB};
use hub_core::install::{
    candidate_dirs, detect, installed_package, parse_build_file, Env, InstallKind, Installed, Known,
};
use hub_core::package::{make_private_dir, work_dir, PackageError};
use hub_core::settings::{default_file, Store};
use hub_core::swap::recover;

/// Number of this build; the release workflow sets it. A hub built by hand has none and never
/// updates itself.
const BUILD: Option<&str> = option_env!("CREATIVE_HUB_BUILD");

/// The running copy of the hub.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnCopy {
    /// Its program file.
    pub program: PathBuf,
    /// Its build.
    pub build: u64,
}

impl OwnCopy {
    /// This program (`None` if it was built by hand). Ask once at the start: after an update
    /// Linux gives another path for the running program.
    fn running() -> Option<Self> {
        let build = parse_build_file(BUILD?)?;
        let program = std::env::current_exe().ok()?;
        Some(OwnCopy { program, build })
    }
}

/// The computer the hub works on. Its methods touch the disk: call them on worker threads.
#[derive(Debug)]
pub struct Computer {
    /// Platform and base folders.
    pub env: Env,
    /// The running hub, if it can update itself.
    pub hub: Option<OwnCopy>,
    work: Option<PathBuf>,
    store: Mutex<Store>,
}

/// The lock on the folder for downloads.
#[derive(Debug)]
pub struct WorkLock(File);

impl Drop for WorkLock {
    /// Closing the file alone is not enough: a program that is being started at that moment
    /// still has a copy of it and would keep the lock for an instant.
    fn drop(&mut self) {
        // If it fails, the lock ends when the last copy is closed.
        let _ = self.0.unlock();
    }
}

impl Computer {
    /// A computer with this folder for downloads and this settings file.
    pub fn new(env: Env, work: Option<PathBuf>, settings: PathBuf) -> Self {
        Computer {
            env,
            hub: None,
            work,
            store: Mutex::new(Store::load(settings)),
        }
    }

    /// The real computer (`None` if the home folder is unknown).
    pub fn real() -> Option<Self> {
        let computer = Self::new(Env::detect(), work_dir(), default_file()?);
        Some(computer.with_hub(OwnCopy::running()))
    }

    /// The same computer with this running hub.
    pub fn with_hub(mut self, hub: Option<OwnCopy>) -> Self {
        self.hub = hub;
        self
    }

    /// The apps to check, and the hub if it can update itself.
    pub fn checked(&self) -> impl Iterator<Item = &'static AppInfo> {
        catalog().iter().chain(self.hub.as_ref().map(|_| &HUB))
    }

    /// The folder in which `app` is searched first, and whether its files may be replaced.
    fn folder(&self, app: &AppInfo) -> (Option<PathBuf>, bool) {
        if app.id == AppId::Hub {
            let hub = self.hub.as_ref();
            let dir = hub.and_then(|h| h.program.parent());
            return (dir.map(Path::to_path_buf), true);
        }
        let store = self.store();
        let folder = store.settings().folder(app.id).map(Path::to_path_buf);
        (folder, store.settings().folder_agreed(app.id))
    }

    /// The remembered settings.
    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Looks for `app`; for the hub only in the folder of the running copy.
    pub fn detect(&self, app: &AppInfo) -> Installed {
        let (folder, folder_agreed) = self.folder(app);
        let known = Known {
            folder,
            folder_agreed,
            record: self.store().settings().record(app.id),
            package: installed_package(self.env.package_system, app.linux_package),
        };
        let found = detect(app, &self.env, &known);
        match &self.hub {
            Some(hub) if app.id == AppId::Hub => self.own_install(hub, found),
            _ => found,
        }
    }

    /// The running hub as an install; `found` is what its folder looks like.
    fn own_install(&self, hub: &OwnCopy, found: Installed) -> Installed {
        let dir = hub.program.parent().unwrap_or(Path::new("")).to_path_buf();
        let platform = self.env.platform;
        let own_name = hub.program == dir.join(HUB.program(platform));
        // Beside an app both would share one `build.txt`.
        let shared = catalog()
            .iter()
            .any(|app| dir.join(app.program(platform)).is_file());
        match found {
            Installed::Installed { build, kind, .. } if own_name && !shared => {
                Installed::Installed {
                    dir,
                    build: build.or(Some(hub.build)),
                    // Never by a setup, see `HUB`.
                    kind: match platform {
                        Platform::Windows => InstallKind::Portable,
                        Platform::Linux => kind,
                    },
                }
            }
            // Of a renamed copy the update would put a second program beside it.
            _ => Installed::Installed {
                dir,
                build: Some(hub.build),
                kind: InstallKind::Unmanaged,
            },
        }
    }

    /// The private folder for downloads, locked for this hub: `Ok(None)` while another hub
    /// installs something. The lock ends when it is dropped.
    pub fn lock_work_dir(&self) -> Result<Option<(PathBuf, WorkLock)>, PackageError> {
        let dir = self
            .work
            .clone()
            .ok_or_else(|| PackageError::Io(std::io::Error::other("the home folder is unknown")))?;
        make_private_dir(&dir)?;
        let file = File::create(dir.join("lock"))?;
        Ok(file.try_lock().is_ok().then(|| (dir, WorkLock(file))))
    }

    /// The private file for what `app` writes when the hub starts it (`None` if there is no
    /// place for it).
    pub fn output_file(&self, app: AppId) -> Option<PathBuf> {
        let dir = self.work.as_ref()?;
        make_private_dir(dir).ok()?;
        Some(dir.join(format!("output-{}.txt", app.key())))
    }

    /// Undoes file exchanges that were stopped midway, unless another hub is at work.
    pub fn recover(&self) {
        // Only portable installs on Windows are exchanged file by file.
        if self.env.platform != Platform::Windows {
            return;
        }
        let Ok(Some(_lock)) = self.lock_work_dir() else {
            return;
        };
        for app in self.checked() {
            let (folder, _) = self.folder(app);
            for dir in candidate_dirs(app, &self.env, folder.as_deref()) {
                // What cannot be put back now is tried again at the next check.
                let _ = recover(&dir);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use hub_core::install::PackageSystem;

    use super::*;

    #[test]
    fn only_the_running_hub_is_found() {
        let tmp = tempfile::tempdir().unwrap();
        let env = Env {
            platform: Platform::Windows,
            local_app_data: Some(tmp.path().to_path_buf()),
            program_files: None,
            package_system: PackageSystem::None,
        };
        let computer = Computer::new(env, None, tmp.path().join("settings.json"));
        assert_eq!(computer.detect(&HUB), Installed::NotInstalled);
        assert!(computer.checked().all(|a| a.id != AppId::Hub));

        let dir = tmp.path().join("My Hub");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("creative-hub.exe"), "").unwrap();
        let hub = OwnCopy {
            program: dir.join("creative-hub.exe"),
            build: 7,
        };
        let computer = computer.with_hub(Some(hub));
        // Its own folder needs no question.
        let kind = InstallKind::Portable;
        let build = Some(7);
        assert_eq!(
            computer.detect(&HUB),
            Installed::Installed {
                dir: dir.clone(),
                build,
                kind
            }
        );
        assert!(computer.checked().any(|a| a.id == AppId::Hub));

        // Another app in the same folder: its `build.txt` is not the hub's.
        std::fs::write(dir.join("Musiton.exe"), "").unwrap();
        std::fs::write(dir.join("build.txt"), "60").unwrap();
        let kind = InstallKind::Unmanaged;
        let build = Some(7);
        assert_eq!(
            computer.detect(&HUB),
            Installed::Installed { dir, build, kind }
        );
    }
}
