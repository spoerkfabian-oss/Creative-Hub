//! Installed build against newest build: what the card shows and offers.

use crate::catalog::AppInfo;
use crate::install::{Env, Installed};
use crate::release::{Asset, Release};

/// The state of one app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Not on this computer.
    NotInstalled,
    /// Installed build equals the newest.
    UpToDate,
    /// A newer build exists.
    UpdateAvailable,
    /// Installed, but its build is unknown (no `build.txt`); updating is offered.
    BuildUnknown,
    /// Installed; the newest build could not be found out (offline, no release yet).
    NewestUnknown,
    /// Installed build is newer than the newest release (own build).
    Ahead,
}

/// Compares what is installed with the newest release's build.
pub fn compare(installed: &Installed, newest: Option<u64>) -> Status {
    let _ = (installed, newest);
    Status::NotInstalled
}

/// The release file to install or update `app` with, for this install and computer
/// (`None` = nothing fits, e.g. an unmanaged install or no file for this platform).
pub fn pick_asset<'r>(
    app: &AppInfo,
    installed: &Installed,
    env: &Env,
    release: &'r Release,
) -> Option<&'r Asset> {
    let _ = (app, installed, env, release);
    None
}
