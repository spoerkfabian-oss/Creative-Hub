//! Whether and where an app is installed, and which build.

use std::path::PathBuf;

use crate::catalog::{AppInfo, Platform};

/// How an app was installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// Windows installer (an `uninstall.exe` lies next to the program).
    Setup,
    /// Windows portable folder.
    Portable,
    /// Linux package in the app's package folder (`/opt/<name>`).
    LinuxPackage,
    /// Anything else (unpacked archive, own build): the hub does not update it.
    Unmanaged,
}

/// What the hub found on this computer for one app.
#[derive(Debug, Clone, PartialEq)]
pub enum Installed {
    /// No program file in any known folder.
    NotInstalled,
    /// Found.
    Installed {
        /// The folder holding the program.
        dir: PathBuf,
        /// Build number from `build.txt` (`None` = file missing or unreadable).
        build: Option<u64>,
        /// How it was installed.
        kind: InstallKind,
    },
}

/// The system's package manager on Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackageSystem {
    /// dpkg/apt (Ubuntu, Zorin, Mint, Debian).
    Deb,
    /// rpm with dnf (Fedora).
    Rpm,
    /// Neither (or Windows).
    None,
}

/// The facts about this computer that detection needs (injected, so tests can fake them).
#[derive(Debug, Clone, PartialEq)]
pub struct Env {
    /// Operating system.
    pub platform: Platform,
    /// `%LOCALAPPDATA%` on Windows.
    pub local_app_data: Option<PathBuf>,
    /// `%ProgramFiles%` on Windows.
    pub program_files: Option<PathBuf>,
    /// Linux package manager.
    pub package_system: PackageSystem,
}

impl Env {
    /// The real environment of this computer.
    pub fn detect() -> Self {
        Env {
            platform: Platform::current(),
            local_app_data: None,
            program_files: None,
            package_system: PackageSystem::None,
        }
    }
}

/// The build number in a `build.txt` (only digits, surrounding white space allowed).
pub fn parse_build_file(text: &str) -> Option<u64> {
    let _ = text;
    None
}

/// The folders searched for `app`, in order; `override_dir` (chosen by the user) first.
pub fn candidate_dirs(
    app: &AppInfo,
    env: &Env,
    override_dir: Option<&std::path::Path>,
) -> Vec<PathBuf> {
    let _ = (app, env, override_dir);
    Vec::new()
}

/// Looks for `app` in its candidate folders; the first folder holding the program wins.
pub fn detect(app: &AppInfo, env: &Env, override_dir: Option<&std::path::Path>) -> Installed {
    let _ = (app, env, override_dir);
    Installed::NotInstalled
}
