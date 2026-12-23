//! This computer as the workers see it: its folders, what is installed and what the hub
//! remembers.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hub_core::catalog::{catalog, AppInfo, Platform, HUB};
use hub_core::install::{candidate_dirs, detect, installed_package, Env, Installed, Known};
use hub_core::package::{make_private_dir, work_dir, PackageError};
use hub_core::settings::{default_file, Store};
use hub_core::swap::recover;

/// The computer the hub works on. Its methods touch the disk: call them on worker threads.
#[derive(Debug)]
pub struct Computer {
    /// Platform and base folders.
    pub env: Env,
    work: Option<PathBuf>,
    store: Mutex<Store>,
    own: Option<Own>,
}

/// The running hub itself.
#[derive(Debug)]
struct Own {
    /// Its install folder.
    dir: PathBuf,
    /// Its build (`None` = built by hand).
    build: Option<u64>,
}

impl Computer {
    /// A computer with this folder for downloads and this settings file.
    pub fn new(env: Env, work: Option<PathBuf>, settings: PathBuf) -> Self {
        Computer {
            env,
            work,
            store: Mutex::new(Store::load(settings)),
            own: None,
        }
    }

    /// This computer, with the hub itself installed in `dir`.
    pub fn with_own(mut self, dir: PathBuf, build: Option<u64>) -> Self {
        self.own = Some(Own { dir, build });
        self
    }

    /// The apps to look after: the catalog, and the hub itself if its build is known.
    pub fn apps(&self) -> impl Iterator<Item = &'static AppInfo> {
        let own = self.own.as_ref().is_some_and(|own| own.build.is_some());
        catalog().iter().chain(own.then_some(&HUB))
    }

    /// The real computer (`None` if the home folder is unknown).
    pub fn real() -> Option<Self> {
        Some(Self::new(Env::detect(), work_dir(), default_file()?))
    }

    /// The remembered settings.
    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Looks for `app`.
    pub fn detect(&self, app: &AppInfo) -> Installed {
        if app.id == HUB.id {
            return self.detect_own();
        }
        let known = {
            let store = self.store();
            Known {
                folder: store.settings().folder(app.id).map(Path::to_path_buf),
                folder_agreed: store.settings().folder_agreed(app.id),
                record: store.settings().record(app.id),
                package: None,
            }
        };
        let package = installed_package(self.env.package_system, app.linux_package);
        detect(app, &self.env, &Known { package, ..known })
    }

    /// How the running hub was installed; its build is the one it was built with.
    fn detect_own(&self) -> Installed {
        let Some(own) = &self.own else {
            return Installed::NotInstalled;
        };
        let known = Known {
            folder: Some(own.dir.clone()),
            folder_agreed: true,
            record: None,
            package: installed_package(self.env.package_system, HUB.linux_package),
        };
        match detect(&HUB, &self.env, &known) {
            Installed::Installed { dir, kind, .. } => Installed::Installed {
                dir,
                build: own.build,
                kind,
            },
            Installed::NotInstalled => Installed::NotInstalled,
        }
    }

    /// The file that tells the next hub why its update failed.
    fn own_problem_file(&self) -> Option<PathBuf> {
        Some(self.work.as_ref()?.join("hub-update-problem"))
    }

    /// Notes why the hub's own update failed, for the hub that starts next.
    pub fn note_own_problem(&self, text: &str) {
        if let Some(file) = self.own_problem_file() {
            // Without the note the hub just offers the update again.
            let _ = std::fs::write(file, text);
        }
    }

    /// Why the hub's own update failed; tells it only once.
    pub fn take_own_problem(&self) -> Option<String> {
        let file = self.own_problem_file()?;
        let text = std::fs::read_to_string(&file).ok()?;
        std::fs::remove_file(file).ok()?;
        Some(text)
    }

    /// The file that is locked while the helper replaces the hub.
    fn own_update_lock_file(&self) -> Option<File> {
        let work = self.work.as_ref().filter(|work| work.is_dir())?;
        File::create(work.join("hub-update-lock")).ok()
    }

    /// Tells hubs that start now that the hub is being replaced, until the file is dropped
    /// (`None` if that is not possible or another helper is at work).
    pub fn lock_own_update(&self) -> Option<File> {
        let file = self.own_update_lock_file()?;
        file.try_lock().is_ok().then_some(file)
    }

    /// Whether a helper is replacing the hub right now.
    pub fn own_update_runs(&self) -> bool {
        self.own_update_lock_file()
            .is_some_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
    }

    /// Removes the hub's own download once it is used, unless a hub is at work.
    pub fn clear_own_download(&self) {
        let left = self.work.as_ref().map(|w| w.join(HUB.id.key()));
        if let Some(left) = left.filter(|dir| dir.exists()) {
            if let Ok(Some(_lock)) = self.lock_work_dir() {
                // The helper may still be closing; the next start tries again.
                let _ = std::fs::remove_dir_all(left);
            }
        }
    }

    /// The private folder for downloads, locked for this hub: `Ok(None)` while another hub
    /// installs something. The lock ends when the file is dropped.
    pub fn lock_work_dir(&self) -> Result<Option<(PathBuf, File)>, PackageError> {
        let dir = self
            .work
            .clone()
            .ok_or_else(|| PackageError::Io(std::io::Error::other("the home folder is unknown")))?;
        make_private_dir(&dir)?;
        let file = File::create(dir.join("lock"))?;
        Ok(file.try_lock().is_ok().then_some((dir, file)))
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
        // What cannot be put back now is tried again at the next check.
        if let Some(own) = &self.own {
            let _ = recover(&own.dir);
        }
        for app in catalog() {
            let folder = self
                .store()
                .settings()
                .folder(app.id)
                .map(Path::to_path_buf);
            for dir in candidate_dirs(app, &self.env, folder.as_deref()) {
                let _ = recover(&dir);
            }
        }
    }
}
