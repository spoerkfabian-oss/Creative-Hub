//! Whether and where an app is installed, and which build.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::catalog::{AppInfo, DirTemplate, Platform};

/// Name of the file next to the program that holds its build number.
const BUILD_FILE: &str = "build.txt";

/// Name of the Windows installer's uninstaller, which marks a setup install.
const UNINSTALLER: &str = "uninstall.exe";

/// Longest `build.txt` that is read; anything longer counts as damaged.
const MAX_BUILD_FILE_BYTES: u64 = 64;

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
        match Platform::current() {
            Platform::Windows => Env {
                platform: Platform::Windows,
                local_app_data: env_dir("LOCALAPPDATA"),
                program_files: env_dir("ProgramFiles"),
                package_system: PackageSystem::None,
            },
            Platform::Linux => Env {
                platform: Platform::Linux,
                local_app_data: None,
                program_files: None,
                package_system: linux_package_system(),
            },
        }
    }

    /// The folder a template names here (`None` if its base folder is unknown).
    fn resolve(&self, template: &DirTemplate) -> Option<PathBuf> {
        match template {
            DirTemplate::LocalAppData(name) => self.local_app_data.as_ref().map(|b| b.join(name)),
            DirTemplate::ProgramFiles(name) => self.program_files.as_ref().map(|b| b.join(name)),
            DirTemplate::Absolute(path) => Some(PathBuf::from(path)),
        }
    }
}

/// A folder from an environment variable (`None` if unset or empty).
fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The Linux package manager, by the files it leaves on the system.
fn linux_package_system() -> PackageSystem {
    if Path::new("/var/lib/dpkg/status").exists() {
        PackageSystem::Deb
    } else if Path::new("/usr/bin/dnf").exists() {
        PackageSystem::Rpm
    } else {
        PackageSystem::None
    }
}

/// The build number in a `build.txt` (only digits, surrounding white space allowed).
pub fn parse_build_file(text: &str) -> Option<u64> {
    let digits = text.strip_prefix('\u{feff}').unwrap_or(text).trim();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The build in `dir/build.txt` (`None` if missing, too long, not text or not a number).
fn read_build_file(dir: &Path) -> Option<u64> {
    let file = std::fs::File::open(dir.join(BUILD_FILE)).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_BUILD_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BUILD_FILE_BYTES {
        return None;
    }
    parse_build_file(std::str::from_utf8(&bytes).ok()?)
}

/// The folders searched for `app`, in order; `override_dir` (chosen by the user) first.
pub fn candidate_dirs(
    app: &AppInfo,
    env: &Env,
    override_dir: Option<&std::path::Path>,
) -> Vec<PathBuf> {
    let templates = match env.platform {
        Platform::Windows => app.dirs_windows,
        Platform::Linux => app.dirs_linux,
    };
    let mut dirs: Vec<PathBuf> = override_dir.map(Path::to_path_buf).into_iter().collect();
    for dir in templates.iter().filter_map(|t| env.resolve(t)) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Looks for `app` in its candidate folders; the first folder holding the program wins.
pub fn detect(app: &AppInfo, env: &Env, override_dir: Option<&std::path::Path>) -> Installed {
    let exe = match env.platform {
        Platform::Windows => app.exe_windows,
        Platform::Linux => app.exe_linux,
    };
    let Some(dir) = candidate_dirs(app, env, override_dir)
        .into_iter()
        .find(|d| d.join(exe).is_file())
    else {
        return Installed::NotInstalled;
    };
    let kind = match env.platform {
        Platform::Windows if dir.join(UNINSTALLER).is_file() => InstallKind::Setup,
        Platform::Windows => InstallKind::Portable,
        Platform::Linux
            if dir == Path::new(app.linux_package_dir)
                && env.package_system != PackageSystem::None =>
        {
            InstallKind::LinuxPackage
        }
        Platform::Linux => InstallKind::Unmanaged,
    };
    let build = read_build_file(&dir);
    Installed::Installed { dir, build, kind }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{app, AppId, AssetPatterns};
    use std::fs;

    fn windows_env(local: Option<&Path>, program_files: Option<&Path>) -> Env {
        Env {
            platform: Platform::Windows,
            local_app_data: local.map(Path::to_path_buf),
            program_files: program_files.map(Path::to_path_buf),
            package_system: PackageSystem::None,
        }
    }

    fn linux_env(package_system: PackageSystem) -> Env {
        Env {
            platform: Platform::Linux,
            local_app_data: None,
            program_files: None,
            package_system,
        }
    }

    fn musiton() -> &'static AppInfo {
        app(AppId::Musiton).unwrap()
    }

    /// A test app whose Linux package folder is `dir` (leaked: tests only).
    fn linux_app_in(dir: &Path) -> AppInfo {
        let dir: &'static str = Box::leak(dir.to_str().unwrap().to_owned().into_boxed_str());
        let dirs: &'static [DirTemplate] = Box::leak(Box::new([DirTemplate::Absolute(dir)]));
        AppInfo {
            dirs_linux: dirs,
            linux_package_dir: dir,
            assets: AssetPatterns {
                setup: None,
                portable: None,
                deb: None,
                rpm: None,
                tar_gz: None,
            },
            ..musiton().clone()
        }
    }

    fn put(dir: &Path, name: &str, content: &str) {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join(name), content).unwrap();
    }

    #[test]
    fn build_file_text() {
        assert_eq!(parse_build_file("42"), Some(42));
        assert_eq!(parse_build_file("  42\r\n"), Some(42));
        assert_eq!(parse_build_file("0"), Some(0));
        assert_eq!(parse_build_file("\u{feff}42\r\n"), Some(42));
        for bad in [
            "",
            "  ",
            "build 42",
            "-1",
            "+1",
            "4 2",
            "42a",
            "1.0",
            "99999999999999999999999",
        ] {
            assert_eq!(parse_build_file(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn candidates_windows_with_override_first() {
        let ungine = app(AppId::Ungine).unwrap();
        let env = windows_env(Some(Path::new("L")), Some(Path::new("P")));
        let over = Path::new("X");
        assert_eq!(
            candidate_dirs(ungine, &env, Some(over)),
            [
                PathBuf::from("X"),
                Path::new("P").join("Ungine"),
                Path::new("L").join("Ungine")
            ]
        );
    }

    #[test]
    fn candidates_skip_missing_base_folders() {
        let ungine = app(AppId::Ungine).unwrap();
        let env = windows_env(Some(Path::new("L")), None);
        assert_eq!(
            candidate_dirs(ungine, &env, None),
            [Path::new("L").join("Ungine")]
        );
        let env = windows_env(None, None);
        assert!(candidate_dirs(ungine, &env, None).is_empty());
    }

    #[test]
    fn candidates_linux() {
        let env = linux_env(PackageSystem::Deb);
        assert_eq!(
            candidate_dirs(musiton(), &env, None),
            [PathBuf::from("/opt/musiton")]
        );
        assert_eq!(
            candidate_dirs(musiton(), &env, Some(Path::new("/opt/musiton"))),
            [PathBuf::from("/opt/musiton")]
        );
    }

    #[test]
    fn nothing_found_is_not_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let env = windows_env(Some(tmp.path()), None);
        assert_eq!(detect(musiton(), &env, None), Installed::NotInstalled);
        fs::create_dir_all(tmp.path().join("Musiton")).unwrap();
        assert_eq!(detect(musiton(), &env, None), Installed::NotInstalled);
    }

    #[test]
    fn exe_folder_counts_as_missing() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("Musiton").join("Musiton.exe")).unwrap();
        let env = windows_env(Some(tmp.path()), None);
        assert_eq!(detect(musiton(), &env, None), Installed::NotInstalled);
    }

    #[test]
    fn windows_setup_with_build() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Musiton");
        put(&dir, "Musiton.exe", "");
        put(&dir, "uninstall.exe", "");
        put(&dir, "build.txt", "42\n");
        let env = windows_env(Some(tmp.path()), None);
        assert_eq!(
            detect(musiton(), &env, None),
            Installed::Installed {
                dir,
                build: Some(42),
                kind: InstallKind::Setup
            }
        );
    }

    #[test]
    fn windows_portable_without_build_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Musiton");
        put(&dir, "Musiton.exe", "");
        let env = windows_env(Some(tmp.path()), None);
        assert_eq!(
            detect(musiton(), &env, None),
            Installed::Installed {
                dir,
                build: None,
                kind: InstallKind::Portable
            }
        );
    }

    #[test]
    fn damaged_or_huge_build_file_is_unknown() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Musiton");
        put(&dir, "Musiton.exe", "");
        let env = windows_env(Some(tmp.path()), None);
        for content in ["forty-two", &"1".repeat(65)] {
            put(&dir, "build.txt", content);
            assert!(matches!(
                detect(musiton(), &env, None),
                Installed::Installed { build: None, .. }
            ));
        }
        fs::write(dir.join("build.txt"), [0xff, 0xfe, b'4']).unwrap();
        assert!(matches!(
            detect(musiton(), &env, None),
            Installed::Installed { build: None, .. }
        ));
    }

    #[test]
    fn first_folder_with_program_wins() {
        let tmp = tempfile::tempdir().unwrap();
        let ungine = app(AppId::Ungine).unwrap();
        let program_files = tmp.path().join("pf");
        let local = tmp.path().join("local");
        put(&local.join("Ungine"), "Ungine.exe", "");
        let env = windows_env(Some(&local), Some(&program_files));
        assert!(matches!(
            detect(ungine, &env, None),
            Installed::Installed { dir, .. } if dir == local.join("Ungine")
        ));
        put(&program_files.join("Ungine"), "Ungine.exe", "");
        assert!(matches!(
            detect(ungine, &env, None),
            Installed::Installed { dir, .. } if dir == program_files.join("Ungine")
        ));
        let own = tmp.path().join("own");
        put(&own, "Ungine.exe", "");
        assert!(matches!(
            detect(ungine, &env, Some(&own)),
            Installed::Installed { dir, .. } if dir == own
        ));
    }

    #[test]
    fn windows_program_name_is_not_found_on_linux() {
        let tmp = tempfile::tempdir().unwrap();
        put(tmp.path(), "Musiton.exe", "");
        let env = linux_env(PackageSystem::Deb);
        assert_eq!(
            detect(musiton(), &env, Some(tmp.path())),
            Installed::NotInstalled
        );
    }

    #[test]
    fn linux_package_folder_with_package_system() {
        let tmp = tempfile::tempdir().unwrap();
        let info = linux_app_in(tmp.path());
        put(tmp.path(), "musiton", "");
        put(tmp.path(), "build.txt", "7");
        for system in [PackageSystem::Deb, PackageSystem::Rpm] {
            assert_eq!(
                detect(&info, &linux_env(system), None),
                Installed::Installed {
                    dir: tmp.path().to_path_buf(),
                    build: Some(7),
                    kind: InstallKind::LinuxPackage
                }
            );
        }
        assert!(matches!(
            detect(&info, &linux_env(PackageSystem::None), None),
            Installed::Installed {
                kind: InstallKind::Unmanaged,
                ..
            }
        ));
    }

    #[test]
    fn linux_other_folder_is_unmanaged() {
        let tmp = tempfile::tempdir().unwrap();
        let info = linux_app_in(&tmp.path().join("opt"));
        let own = tmp.path().join("own");
        put(&own, "musiton", "");
        assert_eq!(
            detect(&info, &linux_env(PackageSystem::Deb), Some(&own)),
            Installed::Installed {
                dir: own,
                build: None,
                kind: InstallKind::Unmanaged
            }
        );
    }

    #[test]
    fn detect_env_matches_platform() {
        let env = Env::detect();
        assert_eq!(env.platform, Platform::current());
        if env.platform == Platform::Linux {
            assert_eq!(env.local_app_data, None);
            assert_eq!(env.program_files, None);
        } else {
            assert_eq!(env.package_system, PackageSystem::None);
        }
    }
}
