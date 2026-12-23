//! `--demo`: a fixed fake Windows computer with a few made-up installs, so the window shows
//! every kind of card without network and without touching real installs.

use std::io;
use std::path::{Path, PathBuf};

use hub_core::catalog::{catalog, DirTemplate, Platform};
use hub_core::install::{Env, PackageSystem};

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
    Ok(Env {
        platform: Platform::Windows,
        local_app_data: Some(local_app_data),
        program_files: Some(program_files),
        package_system: PackageSystem::None,
    })
}

/// An empty program file in `dir`.
fn install(dir: &Path, exe: &str) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(exe), b"")
}

/// The demo's own folder: inside `%TEMP%` on Windows, `~/.cache` on Linux (never a shared
/// `/tmp`).
pub fn default_root() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("TEMP").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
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
        // Running it twice starts from a clean tree.
        assert_eq!(prepare(&demo).unwrap(), env);
    }
}
