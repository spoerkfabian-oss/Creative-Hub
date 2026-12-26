//! Whether and where an app is installed, and which build.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::catalog::{AppInfo, DirTemplate, Platform};

/// Name of the file next to the program that holds its build number.
const BUILD_FILE: &str = "build.txt";

/// Names of the Windows installers' uninstallers, which mark a setup install.
const UNINSTALLERS: [&str; 2] = ["uninstall.exe", "Uninstall.exe"];

/// Longest `build.txt` that is read; anything longer counts as damaged.
const MAX_BUILD_FILE_BYTES: u64 = 64;

/// The list of packages dpkg knows.
const DPKG_STATUS: &str = "/var/lib/dpkg/status";

/// How an app was installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// Windows installer (its uninstaller lies in the install folder).
    Setup,
    /// Windows portable folder.
    Portable,
    /// Windows portable folder the user chose by hand and has not yet allowed the hub to
    /// update: it could be the user's own build.
    ChosenFolder,
    /// Linux package, known to this package manager.
    LinuxPackage(PackageSystem),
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
        /// The install folder; the program is `dir` joined with [`AppInfo::program`].
        dir: PathBuf,
        /// Build number (`None` = nothing tells it).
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

/// What is known about one app besides the files in its folder.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Known {
    /// Install folder chosen by the user; searched first.
    pub folder: Option<PathBuf>,
    /// The user allowed the hub to replace the files in `folder`.
    pub folder_agreed: bool,
    /// What the hub noted when it installed the app.
    pub record: Option<Record>,
    /// The app's Linux package, if a package manager lists it as installed.
    pub package: Option<Package>,
}

/// An installed Linux package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The package manager that lists it.
    pub system: PackageSystem,
    /// Its version.
    pub version: String,
}

/// The build the hub installed, for apps that ship no `build.txt`. It counts only while the
/// program file is unchanged, so an app that updated itself is not reported wrongly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    /// Installed build.
    pub build: u64,
    /// The program file right after the installation.
    pub program: Fingerprint,
}

/// Size and modification time of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fingerprint {
    /// Size in bytes.
    pub size: u64,
    /// Modification time in seconds since 1970.
    pub modified: u64,
}

impl Fingerprint {
    /// Reads it from `file` (`None` if the file cannot be read).
    pub fn of(file: &Path) -> Option<Self> {
        let meta = std::fs::metadata(file).ok()?;
        let modified = meta.modified().ok()?;
        Some(Fingerprint {
            size: meta.len(),
            modified: modified
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?
                .as_secs(),
        })
    }
}

/// The installed package `name` (`None` = not installed). The computer's own package manager
/// `native` is asked first, then the other one, because a computer can have both. Reads the
/// package managers' data, so call it off the UI thread.
pub fn installed_package(native: PackageSystem, name: &str) -> Option<Package> {
    let order = match native {
        PackageSystem::Deb => [PackageSystem::Deb, PackageSystem::Rpm],
        PackageSystem::Rpm => [PackageSystem::Rpm, PackageSystem::Deb],
        PackageSystem::None => return None,
    };
    order.into_iter().find_map(|system| {
        let version = package_version(system, name)?;
        Some(Package { system, version })
    })
}

/// The version of the package `name` in `system` (`None` = not installed).
fn package_version(system: PackageSystem, name: &str) -> Option<String> {
    match system {
        PackageSystem::Deb => {
            let status = std::fs::read(DPKG_STATUS).ok()?;
            dpkg_version(&String::from_utf8_lossy(&status), name)
        }
        PackageSystem::Rpm => {
            let out = std::process::Command::new("/usr/bin/rpm")
                .args(["-q", "--qf", "%{VERSION}\n", name])
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            let text = String::from_utf8(out.stdout).ok()?;
            Some(text.lines().next()?.trim().to_owned())
        }
        PackageSystem::None => None,
    }
}

/// The version of `name` in dpkg's status file, if it is fully installed (a removed package
/// can stay listed with its settings).
fn dpkg_version(status: &str, name: &str) -> Option<String> {
    let field = |entry: &str, key: &str| {
        entry
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))
            .map(|v| v.trim().to_owned())
    };
    status
        .split("\n\n")
        .find(|e| field(e, "Package").as_deref() == Some(name))
        .filter(|e| field(e, "Status").is_some_and(|s| s.ends_with(" ok installed")))
        .and_then(|e| field(e, "Version"))
}

/// A folder from an environment variable (`None` if unset or empty).
fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The Linux package manager the system itself is made of. dpkg can also be there as a mere
/// tool (on Fedora), but only a Debian-like system lists the package `base-files`.
fn linux_package_system() -> PackageSystem {
    if package_version(PackageSystem::Deb, "base-files").is_some() {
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

/// Writes `build` into the `build.txt` of the app in `dir`, if it has one.
pub fn correct_build_file(dir: &Path, program: &Path, build: u64) -> std::io::Result<()> {
    let folders = [Some(dir), program.parent()];
    let mut files = folders.into_iter().flatten().map(|f| f.join(BUILD_FILE));
    match files.find(|file| file.is_file()) {
        Some(file) => std::fs::write(file, format!("{build}\n")),
        None => Ok(()),
    }
}

/// The folders searched for `app`, in order; `folder` (chosen by the user) first.
pub fn candidate_dirs(app: &AppInfo, env: &Env, folder: Option<&Path>) -> Vec<PathBuf> {
    let templates = match env.platform {
        Platform::Windows => app.dirs_windows,
        Platform::Linux => app.dirs_linux,
    };
    let mut dirs: Vec<PathBuf> = folder.map(Path::to_path_buf).into_iter().collect();
    for dir in templates.iter().filter_map(|t| env.resolve(t)) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The uninstaller of the setup install in `dir`.
pub fn uninstaller(dir: &Path) -> Option<PathBuf> {
    let files = UNINSTALLERS.iter().map(|name| dir.join(name));
    files.into_iter().find(|file| file.is_file())
}

/// Looks for `app` in its candidate folders; the first folder holding the program wins.
pub fn detect(app: &AppInfo, env: &Env, known: &Known) -> Installed {
    let program = app.program(env.platform);
    let Some(dir) = candidate_dirs(app, env, known.folder.as_deref())
        .into_iter()
        .find(|d| d.join(program).is_file())
    else {
        return Installed::NotInstalled;
    };
    let packaged = known
        .package
        .as_ref()
        .filter(|_| dir == Path::new(app.linux_package_dir));
    let kind = match env.platform {
        Platform::Windows if uninstaller(&dir).is_some() => InstallKind::Setup,
        Platform::Windows if known.folder.as_ref() == Some(&dir) && !known.folder_agreed => {
            InstallKind::ChosenFolder
        }
        Platform::Windows => InstallKind::Portable,
        Platform::Linux => packaged.map_or(InstallKind::Unmanaged, |p| {
            InstallKind::LinuxPackage(p.system)
        }),
    };
    let program = dir.join(program);
    let build = read_build_file(&dir)
        .or_else(|| program.parent().and_then(read_build_file))
        .or_else(|| packaged.and_then(|p| app.version_rule.build(&p.version)))
        .or_else(|| {
            let record = known.record?;
            (Fingerprint::of(&program) == Some(record.program)).then_some(record.build)
        });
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
        let file = dir.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, content).unwrap();
    }

    /// The user chose `dir`.
    fn in_folder(dir: &Path) -> Known {
        Known {
            folder: Some(dir.to_path_buf()),
            ..Known::default()
        }
    }

    /// The package manager lists the app with this version.
    fn packaged(version: &str) -> Known {
        Known {
            package: Some(Package {
                system: PackageSystem::Rpm,
                version: version.to_owned(),
            }),
            ..Known::default()
        }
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
    fn candidates_windows() {
        let ungine = app(AppId::Ungine).unwrap();
        let env = windows_env(Some(Path::new("L")), Some(Path::new("P")));
        assert_eq!(
            candidate_dirs(ungine, &env, Some(Path::new("X"))),
            [PathBuf::from("X"), Path::new("P").join("Ungine")]
        );
        assert_eq!(
            candidate_dirs(musiton(), &env, None),
            [Path::new("L").join("Musiton")]
        );
        // Without the base folder there is nowhere to look.
        assert!(candidate_dirs(ungine, &windows_env(None, None), None).is_empty());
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
        assert_eq!(
            detect(musiton(), &env, &Known::default()),
            Installed::NotInstalled
        );
        fs::create_dir_all(tmp.path().join("Musiton")).unwrap();
        assert_eq!(
            detect(musiton(), &env, &Known::default()),
            Installed::NotInstalled
        );
    }

    #[test]
    fn exe_folder_counts_as_missing() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("Musiton").join("Musiton.exe")).unwrap();
        let env = windows_env(Some(tmp.path()), None);
        assert_eq!(
            detect(musiton(), &env, &Known::default()),
            Installed::NotInstalled
        );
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
            detect(musiton(), &env, &Known::default()),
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
            detect(musiton(), &env, &Known::default()),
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
                detect(musiton(), &env, &Known::default()),
                Installed::Installed { build: None, .. }
            ));
        }
        fs::write(dir.join("build.txt"), [0xff, 0xfe, b'4']).unwrap();
        assert!(matches!(
            detect(musiton(), &env, &Known::default()),
            Installed::Installed { build: None, .. }
        ));
    }

    #[test]
    fn the_chosen_folder_wins() {
        let tmp = tempfile::tempdir().unwrap();
        let env = windows_env(Some(tmp.path()), None);
        let own = tmp.path().join("own");
        put(&tmp.path().join("Musiton"), "Musiton.exe", "");
        let found = |known: &Known| match detect(musiton(), &env, known) {
            Installed::Installed { dir, .. } => dir,
            Installed::NotInstalled => panic!("not found"),
        };
        // Chosen, but the program is gone from there.
        assert_eq!(found(&in_folder(&own)), tmp.path().join("Musiton"));
        put(&own, "Musiton.exe", "");
        assert_eq!(found(&in_folder(&own)), own);
    }

    #[test]
    fn a_chosen_portable_folder_needs_the_users_word() {
        let tmp = tempfile::tempdir().unwrap();
        let own = tmp.path().join("own");
        put(&own, "Musiton.exe", "");
        let env = windows_env(Some(tmp.path()), None);
        let kind = |known: &Known| match detect(musiton(), &env, known) {
            Installed::Installed { kind, .. } => kind,
            Installed::NotInstalled => panic!("not found"),
        };
        let mut known = in_folder(&own);
        assert_eq!(kind(&known), InstallKind::ChosenFolder);
        known.folder_agreed = true;
        assert_eq!(kind(&known), InstallKind::Portable);
        // An installer's folder is no own build.
        known.folder_agreed = false;
        put(&own, "uninstall.exe", "");
        assert_eq!(kind(&known), InstallKind::Setup);
        // Chosen, but the app is found in its usual folder.
        fs::remove_dir_all(&own).unwrap();
        put(&tmp.path().join("Musiton"), "Musiton.exe", "");
        assert_eq!(kind(&known), InstallKind::Portable);
    }

    #[test]
    fn ungine_keeps_its_program_in_bin() {
        let tmp = tempfile::tempdir().unwrap();
        let ungine = app(AppId::Ungine).unwrap();
        let root = tmp.path().join("Ungine");
        put(&root, "bin/UngineEditor.exe", "");
        put(&root, "bin/build.txt", "45\n");
        put(&root, "Uninstall.exe", "");
        let env = windows_env(None, Some(tmp.path()));
        assert_eq!(
            detect(ungine, &env, &Known::default()),
            Installed::Installed {
                dir: root,
                build: Some(45),
                kind: InstallKind::Setup
            }
        );
    }

    #[test]
    fn the_hubs_record_counts_while_the_program_is_unchanged() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Musiton");
        put(&dir, "Musiton.exe", "one");
        let env = windows_env(Some(tmp.path()), None);
        let known = Known {
            record: Some(Record {
                build: 42,
                program: Fingerprint::of(&dir.join("Musiton.exe")).unwrap(),
            }),
            ..Known::default()
        };
        let build = || match detect(musiton(), &env, &known) {
            Installed::Installed { build, .. } => build,
            Installed::NotInstalled => panic!("not found"),
        };
        assert_eq!(build(), Some(42));
        put(&dir, "Musiton.exe", "a newer program");
        assert_eq!(build(), None);
        put(&dir, "build.txt", "43");
        assert_eq!(build(), Some(43));
    }

    #[test]
    fn dpkg_lists_installed_packages() {
        let status = "Package: musiton\nStatus: install ok installed\nVersion: 0.1.0.42\n\n\
            Package: ambiton\nStatus: deinstall ok config-files\nVersion: 0.1.0.7\n\n\
            Package: musiton-extra\nStatus: install ok installed\nVersion: 9\n";
        assert_eq!(dpkg_version(status, "musiton").as_deref(), Some("0.1.0.42"));
        assert_eq!(dpkg_version(status, "ambiton"), None);
        assert_eq!(dpkg_version(status, "soundify"), None);
        assert_eq!(dpkg_version("", "musiton"), None);
    }

    #[test]
    fn windows_program_name_is_not_found_on_linux() {
        let tmp = tempfile::tempdir().unwrap();
        put(tmp.path(), "Musiton.exe", "");
        let env = linux_env(PackageSystem::Deb);
        assert_eq!(
            detect(musiton(), &env, &in_folder(tmp.path())),
            Installed::NotInstalled
        );
    }

    #[test]
    fn a_linux_package_must_be_known_to_the_package_manager() {
        let tmp = tempfile::tempdir().unwrap();
        let info = linux_app_in(tmp.path());
        put(tmp.path(), "musiton", "");
        let env = linux_env(PackageSystem::Deb);
        let found = |known: &Known| match detect(&info, &env, known) {
            Installed::Installed { build, kind, .. } => (build, kind),
            Installed::NotInstalled => panic!("not found"),
        };
        assert_eq!(found(&Known::default()), (None, InstallKind::Unmanaged));
        let known = packaged("0.1.0.7");
        // The system that lists the app counts, not the computer's usual one.
        let package = InstallKind::LinuxPackage(PackageSystem::Rpm);
        assert_eq!(found(&known), (Some(7), package));
        put(tmp.path(), "build.txt", "8");
        assert_eq!(found(&known), (Some(8), package));
    }

    #[test]
    fn linux_other_folder_is_unmanaged() {
        let tmp = tempfile::tempdir().unwrap();
        let info = linux_app_in(&tmp.path().join("opt"));
        let own = tmp.path().join("own");
        put(&own, "musiton", "");
        assert_eq!(
            detect(&info, &linux_env(PackageSystem::Deb), &in_folder(&own)),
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
