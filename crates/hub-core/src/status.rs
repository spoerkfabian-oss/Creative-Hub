//! Installed build against newest build: what the card shows and offers.

use std::cmp::Ordering;

use crate::catalog::{AppInfo, Platform};
use crate::install::{Env, InstallKind, Installed, PackageSystem};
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
    let Installed::Installed { build, .. } = installed else {
        return Status::NotInstalled;
    };
    match (build, newest) {
        (_, None) => Status::NewestUnknown,
        (None, Some(_)) => Status::BuildUnknown,
        (Some(have), Some(newest)) => match have.cmp(&newest) {
            Ordering::Equal => Status::UpToDate,
            Ordering::Less => Status::UpdateAvailable,
            Ordering::Greater => Status::Ahead,
        },
    }
}

/// The release file to install or update `app` with, for this install and computer
/// (`None` = nothing fits, e.g. an unmanaged install or no file for this platform).
pub fn pick_asset<'r>(
    app: &AppInfo,
    installed: &Installed,
    env: &Env,
    release: &'r Release,
) -> Option<&'r Asset> {
    let assets = &app.assets;
    let linux_package = || match env.package_system {
        PackageSystem::Deb => assets.deb,
        PackageSystem::Rpm => assets.rpm,
        PackageSystem::None => None,
    };
    let find =
        |pattern: Option<crate::catalog::AssetPattern>| pattern.and_then(|p| release.find(&p));
    let pattern = match installed {
        Installed::NotInstalled => match env.platform {
            Platform::Windows => {
                return find(assets.setup).or_else(|| find(assets.portable));
            }
            Platform::Linux => linux_package(),
        },
        Installed::Installed { kind, .. } => match kind {
            InstallKind::Setup => assets.setup,
            InstallKind::Portable => assets.portable,
            InstallKind::LinuxPackage => linux_package(),
            InstallKind::Unmanaged => None,
        },
    }?;
    find(Some(pattern))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{app, AppId};
    use crate::release::parse_release;
    use std::path::PathBuf;

    fn installed(build: Option<u64>, kind: InstallKind) -> Installed {
        Installed::Installed {
            dir: PathBuf::from("dir"),
            build,
            kind,
        }
    }

    fn env(platform: Platform, package_system: PackageSystem) -> Env {
        Env {
            platform,
            local_app_data: None,
            program_files: None,
            package_system,
        }
    }

    fn release(json: &str) -> Release {
        parse_release(json).unwrap()
    }

    fn picked(id: AppId, installed: &Installed, env: &Env, release: &Release) -> Option<String> {
        pick_asset(app(id).unwrap(), installed, env, release).map(|a| a.name.clone())
    }

    const MUSITON: &str = include_str!("../tests/fixtures/musiton-build-42.json");
    const UNGINE: &str = include_str!("../tests/fixtures/ungine-v-tag.json");
    const SOUNDIFY: &str = include_str!("../tests/fixtures/soundify-build.json");

    #[test]
    fn every_status() {
        let kind = InstallKind::Portable;
        assert_eq!(
            compare(&Installed::NotInstalled, Some(5)),
            Status::NotInstalled
        );
        assert_eq!(
            compare(&Installed::NotInstalled, None),
            Status::NotInstalled
        );
        assert_eq!(
            compare(&installed(None, kind), Some(5)),
            Status::BuildUnknown
        );
        assert_eq!(compare(&installed(None, kind), None), Status::NewestUnknown);
        assert_eq!(
            compare(&installed(Some(5), kind), None),
            Status::NewestUnknown
        );
        assert_eq!(
            compare(&installed(Some(5), kind), Some(5)),
            Status::UpToDate
        );
        assert_eq!(
            compare(&installed(Some(4), kind), Some(5)),
            Status::UpdateAvailable
        );
        assert_eq!(compare(&installed(Some(6), kind), Some(5)), Status::Ahead);
    }

    #[test]
    fn musiton_assets_per_install() {
        let r = release(MUSITON);
        let win = env(Platform::Windows, PackageSystem::None);
        let deb = env(Platform::Linux, PackageSystem::Deb);
        let rpm = env(Platform::Linux, PackageSystem::Rpm);
        let none = env(Platform::Linux, PackageSystem::None);
        let m = AppId::Musiton;
        let fresh = Installed::NotInstalled;
        assert_eq!(
            picked(m, &fresh, &win, &r).as_deref(),
            Some("Musiton-setup.exe")
        );
        assert_eq!(
            picked(m, &fresh, &deb, &r).as_deref(),
            Some("Musiton-linux-amd64.deb")
        );
        assert_eq!(
            picked(m, &fresh, &rpm, &r).as_deref(),
            Some("Musiton-linux-x86_64.rpm")
        );
        assert_eq!(picked(m, &fresh, &none, &r), None);
        let setup = installed(Some(1), InstallKind::Setup);
        let portable = installed(Some(1), InstallKind::Portable);
        let package = installed(Some(1), InstallKind::LinuxPackage);
        let unmanaged = installed(Some(1), InstallKind::Unmanaged);
        assert_eq!(
            picked(m, &setup, &win, &r).as_deref(),
            Some("Musiton-setup.exe")
        );
        assert_eq!(
            picked(m, &portable, &win, &r).as_deref(),
            Some("Musiton-portable.zip")
        );
        assert_eq!(
            picked(m, &package, &deb, &r).as_deref(),
            Some("Musiton-linux-amd64.deb")
        );
        assert_eq!(
            picked(m, &package, &rpm, &r).as_deref(),
            Some("Musiton-linux-x86_64.rpm")
        );
        assert_eq!(picked(m, &unmanaged, &deb, &r), None);
    }

    #[test]
    fn ungine_versioned_names() {
        let r = release(UNGINE);
        let win = env(Platform::Windows, PackageSystem::None);
        let u = AppId::Ungine;
        assert_eq!(
            picked(u, &Installed::NotInstalled, &win, &r).as_deref(),
            Some("Ungine-1.2.0-windows-x64.exe")
        );
        assert_eq!(
            picked(u, &installed(None, InstallKind::Portable), &win, &r).as_deref(),
            Some("Ungine-1.2.0-windows-x64.zip")
        );
        let rpm = env(Platform::Linux, PackageSystem::Rpm);
        assert_eq!(picked(u, &Installed::NotInstalled, &rpm, &r), None);
    }

    #[test]
    fn soundify_files() {
        let r = release(SOUNDIFY);
        let s = AppId::Soundify;
        let rpm = env(Platform::Linux, PackageSystem::Rpm);
        let deb = env(Platform::Linux, PackageSystem::Deb);
        assert_eq!(picked(s, &Installed::NotInstalled, &rpm, &r), None);
        assert_eq!(picked(s, &Installed::NotInstalled, &deb, &r), None);
        let win = env(Platform::Windows, PackageSystem::None);
        assert_eq!(
            picked(s, &Installed::NotInstalled, &win, &r).as_deref(),
            Some("Soundify-setup.exe")
        );
        assert_eq!(
            picked(s, &installed(Some(1), InstallKind::Portable), &win, &r),
            None
        );
    }

    #[test]
    fn windows_falls_back_to_portable_file_in_release() {
        let r = parse_release(
            r#"{"tag_name":"build-1","assets":[{"name":"Musiton-portable.zip","browser_download_url":"u"}]}"#,
        )
        .unwrap();
        let win = env(Platform::Windows, PackageSystem::None);
        assert_eq!(
            picked(AppId::Musiton, &Installed::NotInstalled, &win, &r).as_deref(),
            Some("Musiton-portable.zip")
        );
        let setup = installed(Some(1), InstallKind::Setup);
        assert_eq!(picked(AppId::Musiton, &setup, &win, &r), None);
    }

    #[test]
    fn windows_falls_back_to_portable() {
        let r = parse_release(
            r#"{"tag_name":"build-1","assets":[{"name":"Musiton-portable.zip","browser_download_url":"u"}]}"#,
        )
        .unwrap();
        let mut info = app(AppId::Musiton).unwrap().clone();
        info.assets.setup = None;
        let win = env(Platform::Windows, PackageSystem::None);
        assert_eq!(
            pick_asset(&info, &Installed::NotInstalled, &win, &r).map(|a| a.name.as_str()),
            Some("Musiton-portable.zip")
        );
    }

    #[test]
    fn missing_file_in_release_is_none() {
        let r = parse_release(r#"{"tag_name":"build-1","assets":[]}"#).unwrap();
        let win = env(Platform::Windows, PackageSystem::None);
        assert_eq!(
            picked(AppId::Musiton, &Installed::NotInstalled, &win, &r),
            None
        );
    }
}
