//! This computer as the workers see it: its folders, what is installed and what the hub
//! remembers.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hub_core::catalog::{catalog, AppInfo, Platform};
use hub_core::install::{candidate_dirs, detect, package_version, Env, Installed, Known};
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
}

impl Computer {
    /// A computer with this folder for downloads and this settings file.
    pub fn new(env: Env, work: Option<PathBuf>, settings: PathBuf) -> Self {
        Computer {
            env,
            work,
            store: Mutex::new(Store::load(settings)),
        }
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
        let known = {
            let store = self.store();
            Known {
                folder: store.settings().folder(app.id).map(Path::to_path_buf),
                record: store.settings().record(app.id),
                package_version: None,
            }
        };
        let package_version = package_version(self.env.package_system, app.linux_package);
        detect(
            app,
            &self.env,
            &Known {
                package_version,
                ..known
            },
        )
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
        for app in catalog() {
            let folder = self
                .store()
                .settings()
                .folder(app.id)
                .map(Path::to_path_buf);
            for dir in candidate_dirs(app, &self.env, folder.as_deref()) {
                // What cannot be put back now is tried again at the next check.
                let _ = recover(&dir);
            }
        }
    }
}
