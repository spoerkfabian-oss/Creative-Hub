//! This computer as the workers see it: its folders, what is installed and what the hub
//! remembers.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use hub_core::backup::{self, BackupError, Made, Plan, UserDirs};
use hub_core::catalog::{catalog, AppId, AppInfo, Platform, HUB};
use hub_core::install::{
    candidate_dirs, detect, installed_package, parse_build_file, Env, InstallKind, Installed, Known,
};
use hub_core::package::{make_private_dir, work_dir, PackageError};
use hub_core::settings::{default_file, Store};
use hub_core::swap::recover;

use crate::job::Progress;
use crate::settings_view::Space;

/// Number of this build; the release workflow sets it. A hub built by hand has none and never
/// updates itself.
const BUILD: Option<&str> = option_env!("CREATIVE_HUB_BUILD");

/// Shown when the folder for downloads is locked.
pub const AT_WORK: &str = "another Creative Hub is at work; please wait";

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
    /// The user's folders in which apps keep their data.
    pub dirs: UserDirs,
    /// The time, in seconds since 1970.
    pub now: fn() -> u64,
    work: Option<PathBuf>,
    /// Held together with the lock on `work`: threads of this hub wait for each other.
    working: Mutex<()>,
    store: Mutex<Store>,
}

/// The folder with the hub's settings (`None` if the home folder is unknown).
pub fn settings_folder() -> Option<PathBuf> {
    Some(default_file()?.parent()?.to_path_buf())
}

/// The time of the real clock.
pub fn real_time() -> u64 {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    time.map_or(0, |t| t.as_secs())
}

/// The lock on the folder for downloads.
#[derive(Debug)]
pub struct WorkLock<'a> {
    file: File,
    _own: MutexGuard<'a, ()>,
}

impl Drop for WorkLock<'_> {
    /// Closing the file alone is not enough: a program that is being started at that moment
    /// still has a copy of it and would keep the lock for an instant.
    fn drop(&mut self) {
        // If it fails, the lock ends when the last copy is closed.
        let _ = self.file.unlock();
    }
}

impl Computer {
    /// A computer with this folder for downloads and this settings file, but without a clock and
    /// without the user's folders.
    pub fn new(env: Env, work: Option<PathBuf>, settings: PathBuf) -> Self {
        Computer {
            dirs: UserDirs::none(env.platform),
            now: || 0,
            env,
            hub: None,
            work,
            working: Mutex::new(()),
            store: Mutex::new(Store::load(settings)),
        }
    }

    /// The real computer (`None` if the home folder is unknown).
    pub fn real() -> Option<Self> {
        let computer = Self::new(Env::detect(), work_dir(), default_file()?);
        let computer = computer.with_user(UserDirs::detect(), real_time);
        Some(computer.with_hub(OwnCopy::running()))
    }

    /// The same computer with these folders of the user and this clock.
    pub fn with_user(mut self, dirs: UserDirs, now: fn() -> u64) -> Self {
        self.dirs = dirs;
        self.now = now;
        self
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
    /// installs something. Waits for other threads of this hub. The lock ends when it is dropped.
    pub fn lock_work_dir(&self) -> Result<Option<(PathBuf, WorkLock<'_>)>, PackageError> {
        let own = self.working.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = self
            .work
            .clone()
            .ok_or_else(|| PackageError::Io(std::io::Error::other("the home folder is unknown")))?;
        make_private_dir(&dir)?;
        let file = File::create(dir.join("lock"))?;
        let free = file.try_lock().is_ok();
        Ok(free.then(|| (dir, WorkLock { file, _own: own })))
    }

    /// The private file for what `app` writes when the hub starts it (`None` if there is no
    /// place for it).
    pub fn output_file(&self, app: AppId) -> Option<PathBuf> {
        let dir = self.work.as_ref()?;
        make_private_dir(dir).ok()?;
        Some(dir.join(format!("output-{}.txt", app.key())))
    }

    /// What a backup of `app`, or of everything, would hold.
    pub fn backup_plan(&self, app: Option<AppId>) -> Plan {
        let (extra, collected) = {
            let store = self.store();
            let all = store.settings().collections().iter();
            let collected: Vec<_> = all.flat_map(|c| c.projects.clone()).collect();
            (store.settings().backup_extra().to_vec(), collected)
        };
        backup::plan(&self.dirs, app, &extra, &collected)
    }

    /// Backs up `app`, or everything, into the chosen folder and deletes the oldest backups.
    pub fn back_up(&self, app: Option<AppId>, progress: &Progress) -> Result<Made, BackupError> {
        let other = |text: &str| BackupError::Io(std::io::Error::other(text));
        let (folder, keep) = {
            let store = self.store();
            let folder = store.settings().backup_folder().map(Path::to_path_buf);
            (folder, store.settings().prefs().keep.count())
        };
        let folder = folder.ok_or_else(|| other("no folder is chosen"))?;
        let lock = self.lock_work_dir().map_err(|e| other(&e.to_string()))?;
        let _lock = lock.ok_or_else(|| other(AT_WORK))?;
        let hub = self.hub.as_ref().map(|h| h.build);
        let watch = |done, all| {
            progress.set(done, all);
            progress.check().is_ok()
        };
        let mut plan = self.backup_plan(app);
        let mut apps: Vec<_> = catalog().iter().collect();
        apps.retain(|a| app.is_none_or(|id| id == a.id));
        apps.retain(|a| self.detect(a) != Installed::NotInstalled);
        plan.apps = apps.iter().map(|a| a.id).collect();
        let made = backup::create(&plan, &folder, app, hub, (self.now)(), &watch)?;
        // One backup too many does no harm; the next one tries again.
        let _ = backup::remove_old(&folder, app, keep, &made.file);
        Ok(made)
    }

    /// How much space the apps and the hub's own files take. Programs in a folder that they share
    /// with others are left out.
    pub fn space(&self) -> Space {
        let mut space = Space::default();
        for app in catalog() {
            if let Installed::Installed { dir, .. } = self.detect(app) {
                if dir != Path::new("/usr/bin") {
                    space.apps.push((app.id, folder_size(&dir)));
                }
            }
        }
        space.downloads = self.work.as_deref().map_or(0, folder_size);
        space
    }

    /// Deletes what is left of downloads, unless another hub is at work. What an open app still
    /// writes to stays on Windows.
    pub fn delete_downloads(&self) {
        let Ok(Some((dir, _lock))) = self.lock_work_dir() else {
            return;
        };
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if entry.file_name() == "lock" {
                continue;
            }
            // What cannot be deleted is still counted.
            let _ = match entry.file_type() {
                Ok(kind) if kind.is_dir() => std::fs::remove_dir_all(entry.path()),
                _ => std::fs::remove_file(entry.path()),
            };
        }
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

/// Bytes in the files of `dir` and its folders; links are not followed.
fn folder_size(dir: &Path) -> u64 {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let sizes = entries.map(|entry| match entry.metadata() {
        Ok(data) if data.is_dir() => folder_size(&entry.path()),
        Ok(data) if data.is_file() => data.len(),
        _ => 0,
    });
    sizes.sum()
}

#[cfg(test)]
mod tests {
    use hub_core::install::PackageSystem;

    use super::*;

    #[test]
    fn space_is_counted_and_downloads_are_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let env = Env {
            platform: Platform::Windows,
            local_app_data: Some(tmp.path().to_path_buf()),
            program_files: None,
            package_system: PackageSystem::None,
        };
        let work = tmp.path().join("work");
        let settings = tmp.path().join("settings.json");
        let computer = Computer::new(env, Some(work.clone()), settings);
        let musiton = tmp.path().join("Musiton");
        std::fs::create_dir_all(musiton.join("fonts")).unwrap();
        std::fs::write(musiton.join("Musiton.exe"), "12345").unwrap();
        std::fs::write(musiton.join("fonts").join("a"), "123").unwrap();
        std::fs::create_dir_all(work.join("ungine")).unwrap();
        std::fs::write(work.join("ungine").join("setup.exe"), "1234").unwrap();
        std::fs::write(work.join("output-ungine.txt"), "12").unwrap();
        let space = computer.space();
        assert_eq!(space.apps, [(AppId::Musiton, 8)]);
        assert_eq!(space.downloads, 6);
        computer.delete_downloads();
        assert_eq!(computer.space().downloads, 0);
        assert!(work.join("lock").exists());
    }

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
