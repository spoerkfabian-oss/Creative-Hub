//! The apps the hub knows: one table, filled with each app's facts.

/// One app of the suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppId {
    /// Game engine (C++).
    Ungine,
    /// DAW.
    Musiton,
    /// Foley and sound-effect synth.
    Ambiton,
    /// Wavetable synth.
    Soundify,
    /// Code and frame profiler.
    Timesaver,
    /// Notes and canvas.
    Knowlify,
    /// System monitor.
    SysMon,
    /// Archive for presets and assets.
    Vaultiton,
    /// Creative Hub itself; not in [`catalog`].
    Hub,
}

impl AppId {
    /// The app's name in the hub's settings file; never changes.
    pub fn key(self) -> &'static str {
        match self {
            AppId::Ungine => "ungine",
            AppId::Musiton => "musiton",
            AppId::Ambiton => "ambiton",
            AppId::Soundify => "soundify",
            AppId::Timesaver => "timesaver",
            AppId::Knowlify => "knowlify",
            AppId::SysMon => "sysmon",
            AppId::Vaultiton => "vaultiton",
            AppId::Hub => "hub",
        }
    }
}

/// The kind of Windows installer an app uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupKind {
    /// Made by cargo-packager: per user, `/P` installs without questions.
    PerUser,
    /// NSIS for the whole computer: needs the administrator, `/S` installs without questions.
    Administrator,
}

/// Where a Linux package's version holds the build number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionRule {
    /// The dot-separated number at this position, counted from 0 (`0.1.0.42`: 3).
    Part(usize),
    /// After `-build.` (`0.44.0-build.120`); versions without it have no build number.
    BuildSuffix,
}

impl VersionRule {
    /// The build number in a package version.
    pub fn build(self, version: &str) -> Option<u64> {
        let digits = match self {
            VersionRule::BuildSuffix => version.split_once("-build.")?.1,
            // A `-<revision>` belongs to the package, not to the version.
            VersionRule::Part(n) => version.split('-').next()?.split('.').nth(n)?,
        };
        crate::install::parse_build_file(digits)
    }
}

/// The operating system the hub runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Windows 10/11.
    Windows,
    /// Linux.
    Linux,
}

impl Platform {
    /// The platform of this build.
    pub fn current() -> Self {
        if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }
}

/// A folder where an app may be installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirTemplate {
    /// A folder inside `%LOCALAPPDATA%` (Windows), e.g. `Musiton`.
    LocalAppData(&'static str),
    /// A folder inside `%ProgramFiles%` (Windows), e.g. `Ungine`.
    ProgramFiles(&'static str),
    /// A fixed path, e.g. `/opt/musiton`.
    Absolute(&'static str),
}

/// A release file name pattern: the name starts with `prefix` and ends with `suffix`
/// (names may carry a version in between, e.g. `Ungine-1.2-windows-x64.exe`).
/// An empty `suffix` means the name must equal `prefix` exactly, so that
/// `Musiton-setup.exe` does not also match `Musiton-setup.exe.sig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetPattern {
    /// Start of the file name.
    pub prefix: &'static str,
    /// End of the file name.
    pub suffix: &'static str,
}

impl AssetPattern {
    /// Whether `name` matches this pattern.
    pub fn matches(&self, name: &str) -> bool {
        if self.suffix.is_empty() {
            return name == self.prefix;
        }
        name.len() >= self.prefix.len() + self.suffix.len()
            && name.starts_with(self.prefix)
            && name.ends_with(self.suffix)
    }
}

/// The release files of an app, per kind of install (`None` = the app does not publish it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetPatterns {
    /// Windows installer.
    pub setup: Option<AssetPattern>,
    /// Windows portable archive.
    pub portable: Option<AssetPattern>,
    /// Debian/Ubuntu package.
    pub deb: Option<AssetPattern>,
    /// Fedora package.
    pub rpm: Option<AssetPattern>,
    /// Linux archive.
    pub tar_gz: Option<AssetPattern>,
}

/// Everything the hub knows about one app.
#[derive(Debug, Clone, PartialEq)]
pub struct AppInfo {
    /// Which app.
    pub id: AppId,
    /// Display name.
    pub name: &'static str,
    /// GitHub repository, `owner/name`.
    pub repo: &'static str,
    /// One-line description for the card.
    pub description: &'static str,
    /// Program file on Windows inside the install folder, e.g. `Musiton.exe`; `/` separates
    /// folders.
    pub exe_windows: &'static str,
    /// Program file on Linux inside the install folder, e.g. `musiton`.
    pub exe_linux: &'static str,
    /// File names of the other programs the Windows setup installs; running, they block it. Only
    /// programs that do not usually run from elsewhere: not Musiton's `ffmpeg.exe`, nor
    /// `musiton-mcp.exe`, of which Claude's plugin runs a copy of its own.
    pub helpers_windows: &'static [&'static str],
    /// The argument with which the app's program runs without a window and, after an update, goes
    /// on as the new version by itself; after a removal it ends by itself. Such a process blocks
    /// neither.
    pub background: Option<&'static str>,
    /// Install folders searched on Windows, in order.
    pub dirs_windows: &'static [DirTemplate],
    /// Install folders searched on Linux, in order.
    pub dirs_linux: &'static [DirTemplate],
    /// Folder the Linux packages install into, e.g. `/opt/musiton`.
    pub linux_package_dir: &'static str,
    /// Name of the Linux packages, e.g. `musiton`.
    pub linux_package: &'static str,
    /// Where the Linux packages' version holds the build number.
    pub version_rule: VersionRule,
    /// The Windows installer's kind.
    pub setup_kind: SetupKind,
    /// Release files.
    pub assets: AssetPatterns,
    /// What to do before installing or updating, if anything special.
    pub hint: Option<&'static str>,
    /// The facts were checked against the app's own release workflow. The hub installs and
    /// updates only such apps.
    pub verified: bool,
}

impl AppInfo {
    /// The program file inside the install folder on `platform`.
    pub fn program(&self, platform: Platform) -> &'static str {
        match platform {
            Platform::Windows => self.exe_windows,
            Platform::Linux => self.exe_linux,
        }
    }
}

/// A pattern that matches exactly `name`.
const fn exact(name: &'static str) -> Option<AssetPattern> {
    Some(AssetPattern {
        prefix: name,
        suffix: "",
    })
}

/// A pattern with a version (or anything else) between `prefix` and `suffix`.
const fn between(prefix: &'static str, suffix: &'static str) -> Option<AssetPattern> {
    Some(AssetPattern { prefix, suffix })
}

/// The table behind [`catalog`].
static CATALOG: [AppInfo; 8] = [
    AppInfo {
        id: AppId::Ungine,
        name: "Ungine",
        repo: "spoerkfabian-oss/Ungine",
        description: "Game engine",
        exe_windows: "bin/UngineEditor.exe",
        exe_linux: "bin/UngineEditor",
        helpers_windows: &["UnginePlayer.exe", "UngineCook.exe"],
        background: None,
        dirs_windows: &[DirTemplate::ProgramFiles("Ungine")],
        dirs_linux: &[DirTemplate::Absolute("/opt/ungine")],
        linux_package_dir: "/opt/ungine",
        linux_package: "ungine",
        version_rule: VersionRule::BuildSuffix,
        setup_kind: SetupKind::Administrator,
        assets: AssetPatterns {
            setup: between("Ungine-", "-windows-x64.exe"),
            portable: between("Ungine-", "-windows-x64.zip"),
            deb: between("Ungine-", "-linux-amd64.deb"),
            rpm: None,
            tar_gz: between("Ungine-", "-linux-x64.tar.gz"),
        },
        hint: None,
        verified: true,
    },
    AppInfo {
        id: AppId::Musiton,
        name: "Musiton",
        repo: "spoerkfabian-oss/Musiton",
        description: "Digital audio workstation (DAW)",
        exe_windows: "Musiton.exe",
        exe_linux: "musiton",
        helpers_windows: &["musiraw.exe"],
        background: None,
        dirs_windows: &[DirTemplate::LocalAppData("Musiton")],
        dirs_linux: &[DirTemplate::Absolute("/opt/musiton")],
        linux_package_dir: "/opt/musiton",
        linux_package: "musiton",
        version_rule: VersionRule::Part(3),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: exact("Musiton-setup.exe"),
            portable: exact("Musiton-portable.zip"),
            deb: exact("Musiton-linux-amd64.deb"),
            rpm: exact("Musiton-linux-x86_64.rpm"),
            tar_gz: exact("Musiton-linux-x86_64.tar.gz"),
        },
        hint: None,
        verified: true,
    },
    AppInfo {
        id: AppId::Ambiton,
        name: "Ambiton",
        repo: "spoerkfabian-oss/Ambiton",
        description: "Foley and sound-effect synth",
        exe_windows: "Ambiton.exe",
        exe_linux: "ambiton",
        helpers_windows: &[],
        background: None,
        dirs_windows: &[DirTemplate::LocalAppData("Ambiton")],
        dirs_linux: &[DirTemplate::Absolute("/opt/ambiton")],
        linux_package_dir: "/opt/ambiton",
        linux_package: "ambiton",
        version_rule: VersionRule::Part(3),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: exact("Ambiton-setup.exe"),
            portable: exact("Ambiton-portable.zip"),
            deb: exact("Ambiton-linux-amd64.deb"),
            rpm: exact("Ambiton-linux-x86_64.rpm"),
            tar_gz: exact("Ambiton-linux-x86_64.tar.gz"),
        },
        hint: None,
        verified: true,
    },
    AppInfo {
        id: AppId::Soundify,
        name: "Soundify",
        repo: "spoerkfabian-oss/Soundify",
        description: "Wavetable synth",
        exe_windows: "Soundify.exe",
        exe_linux: "soundify",
        helpers_windows: &[],
        background: None,
        dirs_windows: &[DirTemplate::LocalAppData("Soundify")],
        dirs_linux: &[DirTemplate::Absolute("/usr/bin")],
        linux_package_dir: "/usr/bin",
        linux_package: "soundify",
        version_rule: VersionRule::Part(2),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: exact("Soundify-setup.exe"),
            portable: None,
            deb: exact("Soundify-amd64.deb"),
            rpm: exact("Soundify-x86_64.rpm"),
            tar_gz: exact("Soundify-linux-x86_64.tar.gz"),
        },
        hint: Some("Close Musiton and other DAWs first: the plugins are replaced too"),
        verified: true,
    },
    AppInfo {
        id: AppId::Timesaver,
        name: "Timesaver",
        repo: "spoerkfabian-oss/Timesaver",
        description: "Code and frame profiler",
        exe_windows: "Timesaver.exe",
        exe_linux: "timesaver",
        helpers_windows: &["trace-app.exe"],
        background: None,
        dirs_windows: &[DirTemplate::LocalAppData("Timesaver")],
        dirs_linux: &[DirTemplate::Absolute("/opt/timesaver")],
        linux_package_dir: "/opt/timesaver",
        linux_package: "timesaver",
        version_rule: VersionRule::Part(3),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: exact("Timesaver-setup.exe"),
            portable: exact("Timesaver-portable.zip"),
            deb: exact("Timesaver-linux-amd64.deb"),
            rpm: exact("Timesaver-linux-x86_64.rpm"),
            tar_gz: exact("Timesaver-linux-x86_64.tar.gz"),
        },
        hint: None,
        verified: true,
    },
    AppInfo {
        id: AppId::Knowlify,
        name: "Knowlify",
        repo: "spoerkfabian-oss/Knowlify",
        description: "Notes and canvas",
        exe_windows: "Knowlify.exe",
        exe_linux: "knowlify",
        helpers_windows: &[],
        background: None,
        dirs_windows: &[DirTemplate::LocalAppData("Knowlify")],
        dirs_linux: &[DirTemplate::Absolute("/opt/knowlify")],
        linux_package_dir: "/opt/knowlify",
        linux_package: "knowlify",
        version_rule: VersionRule::Part(3),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: exact("Knowlify-setup.exe"),
            portable: exact("Knowlify-portable.zip"),
            deb: exact("Knowlify-linux-amd64.deb"),
            rpm: exact("Knowlify-linux-x86_64.rpm"),
            tar_gz: exact("Knowlify-linux-x86_64.tar.gz"),
        },
        hint: Some("If Claude Code uses Knowlify, close it first"),
        verified: true,
    },
    AppInfo {
        id: AppId::SysMon,
        name: "SysMon",
        repo: "spoerkfabian-oss/SysMon",
        description: "Disk space and hardware monitor (Linux only)",
        exe_windows: "SysMon.exe",
        exe_linux: "sysmon",
        helpers_windows: &[],
        background: Some("--background"),
        dirs_windows: &[],
        dirs_linux: &[DirTemplate::Absolute("/opt/sysmon-desktop")],
        linux_package_dir: "/opt/sysmon-desktop",
        linux_package: "sysmon-desktop",
        version_rule: VersionRule::Part(3),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: None,
            portable: None,
            deb: exact("SysMon-linux-amd64.deb"),
            rpm: None,
            tar_gz: exact("SysMon-linux-x86_64.tar.gz"),
        },
        hint: None,
        verified: true,
    },
    AppInfo {
        id: AppId::Vaultiton,
        name: "Vaultiton",
        repo: "spoerkfabian-oss/Vaultiton",
        description: "Archive for presets and assets",
        exe_windows: "Vaultiton.exe",
        exe_linux: "vaultiton",
        helpers_windows: &[],
        background: None,
        dirs_windows: &[DirTemplate::LocalAppData("Vaultiton")],
        dirs_linux: &[DirTemplate::Absolute("/opt/vaultiton")],
        linux_package_dir: "/opt/vaultiton",
        linux_package: "vaultiton",
        version_rule: VersionRule::Part(3),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: exact("Vaultiton-setup.exe"),
            portable: exact("Vaultiton-portable.zip"),
            deb: exact("Vaultiton-linux-amd64.deb"),
            rpm: exact("Vaultiton-linux-x86_64.rpm"),
            tar_gz: exact("Vaultiton-linux-x86_64.tar.gz"),
        },
        hint: None,
        verified: true,
    },
];

/// Creative Hub itself, as its updater sees it. It has no install folders: only the running copy
/// is updated, on Windows always file by file from the portable download, whatever way it was
/// installed: a setup would have to run after the hub has closed, with nobody left to report a
/// failure.
pub static HUB: AppInfo = AppInfo {
    id: AppId::Hub,
    name: "Creative Hub",
    repo: "spoerkfabian-oss/Creative-Hub",
    description: "This launcher",
    exe_windows: "creative-hub.exe",
    exe_linux: "creative-hub",
    helpers_windows: &[],
    background: None,
    dirs_windows: &[],
    dirs_linux: &[],
    linux_package_dir: "/opt/creative-hub",
    linux_package: "creative-hub",
    version_rule: VersionRule::Part(3),
    setup_kind: SetupKind::PerUser,
    assets: AssetPatterns {
        setup: None,
        portable: exact("CreativeHub-portable.zip"),
        deb: exact("CreativeHub-linux-amd64.deb"),
        rpm: exact("CreativeHub-linux-x86_64.rpm"),
        tar_gz: exact("CreativeHub-linux-x86_64.tar.gz"),
    },
    hint: None,
    verified: true,
};

/// All apps, in display order.
pub fn catalog() -> &'static [AppInfo] {
    &CATALOG
}

/// The catalog entry of `id`.
pub fn app(id: AppId) -> Option<&'static AppInfo> {
    catalog().iter().find(|a| a.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_apps_in_display_order() {
        let ids: Vec<AppId> = catalog().iter().map(|a| a.id).collect();
        assert_eq!(
            ids,
            [
                AppId::Ungine,
                AppId::Musiton,
                AppId::Ambiton,
                AppId::Soundify,
                AppId::Timesaver,
                AppId::Knowlify,
                AppId::SysMon,
                AppId::Vaultiton
            ]
        );
    }

    #[test]
    fn ids_and_repos_are_unique() {
        let apps = catalog();
        for (i, a) in apps.iter().enumerate() {
            for b in &apps[i + 1..] {
                assert_ne!(a.id, b.id);
                assert_ne!(a.repo, b.repo);
            }
        }
    }

    #[test]
    fn repos_name_the_app() {
        for a in catalog() {
            assert_eq!(a.repo, format!("spoerkfabian-oss/{}", a.name));
            assert!(!a.description.is_empty());
        }
    }

    #[test]
    fn app_finds_each_id() {
        for a in catalog() {
            assert_eq!(app(a.id).map(|f| f.id), Some(a.id));
        }
    }

    #[test]
    fn the_hub_is_not_one_of_its_apps() {
        assert!(app(AppId::Hub).is_none());
        assert!(catalog().iter().all(|a| a.repo != HUB.repo));
    }

    #[test]
    fn keys_are_unique() {
        let keys: std::collections::HashSet<_> = catalog().iter().map(|a| a.id.key()).collect();
        assert_eq!(keys.len(), catalog().len());
    }

    #[test]
    fn package_versions_hold_the_build() {
        let build = |id, version| app(id).unwrap().version_rule.build(version);
        assert_eq!(build(AppId::Ungine, "0.44.0-build.120"), Some(120));
        assert_eq!(build(AppId::Ungine, "0.44.0"), None);
        assert_eq!(build(AppId::Musiton, "0.1.0.200"), Some(200));
        assert_eq!(build(AppId::Musiton, "0.1.0"), None);
        assert_eq!(build(AppId::Ambiton, "0.1.0.12"), Some(12));
        assert_eq!(build(AppId::Soundify, "0.1.10"), Some(10));
        assert_eq!(build(AppId::Soundify, "0.1.10-1"), Some(10));
        assert_eq!(build(AppId::Soundify, "x"), None);
    }

    #[test]
    fn exact_pattern_matches_only_the_name() {
        let p = AssetPattern {
            prefix: "Musiton-setup.exe",
            suffix: "",
        };
        assert!(p.matches("Musiton-setup.exe"));
        assert!(!p.matches("Musiton-setup.exe.sig"));
        assert!(!p.matches("Musiton-portable.zip"));
    }

    #[test]
    fn versioned_pattern_matches_prefix_and_suffix() {
        let p = AssetPattern {
            prefix: "Ungine-",
            suffix: "-windows-x64.exe",
        };
        assert!(p.matches("Ungine-1.2.0-windows-x64.exe"));
        assert!(!p.matches("Ungine-1.2.0-windows-x64.zip"));
        assert!(!p.matches("Ungine-1.2.0-linux-x64.tar.gz"));
        assert!(!p.matches("Other-1.2.0-windows-x64.exe"));
    }

    #[test]
    fn overlapping_prefix_and_suffix_do_not_match() {
        let p = AssetPattern {
            prefix: "ab",
            suffix: "bc",
        };
        assert!(!p.matches("abc"));
        assert!(p.matches("abbc"));
    }
}
