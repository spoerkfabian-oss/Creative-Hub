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

/// All apps, in display order.
pub fn catalog() -> &'static [AppInfo] {
    &[]
}

/// The catalog entry of `id`.
pub fn app(id: AppId) -> Option<&'static AppInfo> {
    catalog().iter().find(|a| a.id == id)
}
