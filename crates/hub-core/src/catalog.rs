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
    /// Program file on Windows, e.g. `Musiton.exe`.
    pub exe_windows: &'static str,
    /// Program file on Linux, e.g. `musiton`.
    pub exe_linux: &'static str,
    /// Install folders searched on Windows, in order.
    pub dirs_windows: &'static [DirTemplate],
    /// Install folders searched on Linux, in order.
    pub dirs_linux: &'static [DirTemplate],
    /// Folder the Linux packages install into, e.g. `/opt/musiton`.
    pub linux_package_dir: &'static str,
    /// Release files.
    pub assets: AssetPatterns,
    /// The facts were confirmed by the app's own project (not guessed from the pattern).
    pub verified: bool,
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
static CATALOG: [AppInfo; 5] = [
    AppInfo {
        id: AppId::Ungine,
        name: "Ungine",
        repo: "spoerkfabian-oss/Ungine",
        description: "Game engine",
        exe_windows: "Ungine.exe",
        exe_linux: "ungine",
        dirs_windows: &[
            DirTemplate::ProgramFiles("Ungine"),
            DirTemplate::LocalAppData("Ungine"),
        ],
        dirs_linux: &[DirTemplate::Absolute("/opt/ungine")],
        linux_package_dir: "/opt/ungine",
        assets: AssetPatterns {
            setup: between("Ungine-", "-windows-x64.exe"),
            portable: between("Ungine-", "-windows-x64.zip"),
            deb: between("Ungine-", "-linux-amd64.deb"),
            rpm: None,
            tar_gz: between("Ungine-", "-linux-x64.tar.gz"),
        },
        verified: false,
    },
    AppInfo {
        id: AppId::Musiton,
        name: "Musiton",
        repo: "spoerkfabian-oss/Musiton",
        description: "Digital audio workstation (DAW)",
        exe_windows: "Musiton.exe",
        exe_linux: "musiton",
        dirs_windows: &[DirTemplate::LocalAppData("Musiton")],
        dirs_linux: &[DirTemplate::Absolute("/opt/musiton")],
        linux_package_dir: "/opt/musiton",
        assets: AssetPatterns {
            setup: exact("Musiton-setup.exe"),
            portable: exact("Musiton-portable.zip"),
            deb: exact("Musiton-linux-amd64.deb"),
            rpm: exact("Musiton-linux-x86_64.rpm"),
            tar_gz: exact("Musiton-linux-x86_64.tar.gz"),
        },
        verified: true,
    },
    AppInfo {
        id: AppId::Ambiton,
        name: "Ambiton",
        repo: "spoerkfabian-oss/Ambiton",
        description: "Foley and sound-effect synth",
        exe_windows: "Ambiton.exe",
        exe_linux: "ambiton",
        dirs_windows: &[DirTemplate::LocalAppData("Ambiton")],
        dirs_linux: &[DirTemplate::Absolute("/opt/ambiton")],
        linux_package_dir: "/opt/ambiton",
        assets: AssetPatterns {
            setup: exact("Ambiton-setup.exe"),
            portable: exact("Ambiton-portable.zip"),
            deb: exact("Ambiton-linux-amd64.deb"),
            rpm: exact("Ambiton-linux-x86_64.rpm"),
            tar_gz: exact("Ambiton-linux-x86_64.tar.gz"),
        },
        verified: false,
    },
    AppInfo {
        id: AppId::Soundify,
        name: "Soundify",
        repo: "spoerkfabian-oss/Soundify",
        description: "Wavetable synth",
        exe_windows: "Soundify.exe",
        exe_linux: "soundify",
        dirs_windows: &[DirTemplate::LocalAppData("Soundify")],
        dirs_linux: &[DirTemplate::Absolute("/opt/soundify")],
        linux_package_dir: "/opt/soundify",
        assets: AssetPatterns {
            setup: exact("Soundify-setup.exe"),
            portable: None,
            deb: None,
            rpm: None,
            tar_gz: exact("Soundify-linux-x86_64.tar.gz"),
        },
        verified: false,
    },
    AppInfo {
        id: AppId::Timesaver,
        name: "Timesaver",
        repo: "spoerkfabian-oss/Timesaver",
        description: "Code and frame profiler",
        exe_windows: "Timesaver.exe",
        exe_linux: "timesaver",
        dirs_windows: &[DirTemplate::LocalAppData("Timesaver")],
        dirs_linux: &[DirTemplate::Absolute("/opt/timesaver")],
        linux_package_dir: "/opt/timesaver",
        assets: AssetPatterns {
            setup: exact("Timesaver-setup.exe"),
            portable: exact("Timesaver-portable.zip"),
            deb: exact("Timesaver-linux-amd64.deb"),
            rpm: exact("Timesaver-linux-x86_64.rpm"),
            tar_gz: exact("Timesaver-linux-x86_64.tar.gz"),
        },
        verified: false,
    },
];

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
    fn five_apps_in_display_order() {
        let ids: Vec<AppId> = catalog().iter().map(|a| a.id).collect();
        assert_eq!(
            ids,
            [
                AppId::Ungine,
                AppId::Musiton,
                AppId::Ambiton,
                AppId::Soundify,
                AppId::Timesaver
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
    fn only_musiton_is_verified() {
        for a in catalog() {
            assert_eq!(a.verified, a.id == AppId::Musiton, "{}", a.name);
        }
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
