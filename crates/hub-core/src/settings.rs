//! What the hub remembers: folders the user chose, builds the hub installed and its look.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::catalog::{catalog, AppId, Platform};
use crate::install::{Fingerprint, Record};

/// Version of the file format this hub writes.
const VERSION: u64 = 1;

/// The remembered facts.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    folders: BTreeMap<&'static str, PathBuf>,
    /// Apps whose chosen folder the hub may update.
    agreed: BTreeSet<&'static str>,
    records: BTreeMap<&'static str, Record>,
    /// Newest builds from which the user went back to an older one.
    skipped: BTreeMap<&'static str, u64>,
    /// Apps that are updated without a click.
    auto: BTreeSet<&'static str>,
    /// Builds whose install the user stopped or that could not be installed.
    stopped: BTreeMap<&'static str, u64>,
    light: bool,
    system_frame: bool,
}

impl Settings {
    /// The install folder the user chose for `id`.
    pub fn folder(&self, id: AppId) -> Option<&Path> {
        self.folders.get(id.key()).map(PathBuf::as_path)
    }

    /// Remembers the folder the user chose for `id`. Another folder than before has to be
    /// allowed anew.
    pub fn set_folder(&mut self, id: AppId, folder: PathBuf) {
        if self.folder(id) != Some(&folder) {
            self.agreed.remove(id.key());
        }
        self.folders.insert(id.key(), folder);
    }

    /// Whether the user allowed the hub to replace the files in the chosen folder of `id`.
    pub fn folder_agreed(&self, id: AppId) -> bool {
        self.agreed.contains(id.key())
    }

    /// The user allows the hub to replace the files in `folder`; does nothing if that is no
    /// longer the chosen folder of `id`.
    pub fn agree_to_folder(&mut self, id: AppId, folder: &Path) {
        if self.folder(id) == Some(folder) {
            self.agreed.insert(id.key());
        }
    }

    /// The build the hub installed of `id`.
    pub fn record(&self, id: AppId) -> Option<Record> {
        self.records.get(id.key()).copied()
    }

    /// Remembers (or with `None` forgets) the build the hub installed of `id`.
    pub fn set_record(&mut self, id: AppId, record: Option<Record>) {
        match record {
            Some(record) => self.records.insert(id.key(), record),
            None => self.records.remove(id.key()),
        };
    }

    /// The build of `id` that the user does not want: they went back to an older one.
    pub fn skipped(&self, id: AppId) -> Option<u64> {
        self.skipped.get(id.key()).copied()
    }

    /// Remembers that the user does not want `build` of `id`.
    pub fn skip(&mut self, id: AppId, build: u64) {
        self.skipped.insert(id.key(), build);
    }

    /// Whether `id` is updated without a click.
    pub fn auto(&self, id: AppId) -> bool {
        self.auto.contains(id.key())
    }

    /// Changes whether `id` is updated without a click.
    pub fn change_auto(&mut self, id: AppId) {
        if !self.auto.remove(id.key()) {
            self.auto.insert(id.key());
        }
    }

    /// The build of `id` whose install was stopped or failed: it is not started again without a
    /// click.
    pub fn stopped(&self, id: AppId) -> Option<u64> {
        self.stopped.get(id.key()).copied()
    }

    /// Remembers that the install of `build` of `id` was stopped or failed.
    pub fn stop(&mut self, id: AppId, build: u64) {
        self.stopped.insert(id.key(), build);
    }

    /// Whether the user chose the light look instead of the dark one.
    pub fn light(&self) -> bool {
        self.light
    }

    /// Remembers whether the user wants the light look.
    pub fn set_light(&mut self, light: bool) {
        self.light = light;
    }

    /// Whether the user chose the system's title bar instead of the hub's own window buttons.
    pub fn system_frame(&self) -> bool {
        self.system_frame
    }

    /// Changes between the system's title bar and the hub's own window buttons.
    pub fn change_frame(&mut self) {
        self.system_frame = !self.system_frame;
    }

    /// Reads the file's text; entries that make no sense are left out.
    fn parse(text: &str) -> Result<Self, Unreadable> {
        let value: Value = serde_json::from_str(text).map_err(|_| Unreadable::Damaged)?;
        match value["version"].as_u64() {
            Some(VERSION) => {}
            Some(v) if v > VERSION => return Err(Unreadable::Newer),
            _ => return Err(Unreadable::Damaged),
        }
        let mut settings = Settings {
            light: value["light"] == true,
            system_frame: value["system_frame"] == true,
            ..Settings::default()
        };
        for id in catalog().iter().map(|a| a.id) {
            let app = &value["apps"][id.key()];
            if let Some(folder) = app["folder"].as_str() {
                settings.set_folder(id, PathBuf::from(folder));
                if app["folder_agreed"] == true {
                    settings.agree_to_folder(id, Path::new(folder));
                }
            }
            if app["auto"] == true {
                settings.auto.insert(id.key());
            }
            if let Some(build) = app["skipped"].as_u64() {
                settings.skip(id, build);
            }
            if let Some(build) = app["stopped"].as_u64() {
                settings.stop(id, build);
            }
            let number = |key: &str| app["installed"][key].as_u64();
            if let (Some(build), Some(size), Some(modified)) =
                (number("build"), number("size"), number("modified"))
            {
                let program = Fingerprint { size, modified };
                settings.set_record(id, Some(Record { build, program }));
            }
        }
        Ok(settings)
    }

    /// The file's text (`None` if a folder name cannot be written as text).
    fn to_text(&self) -> Option<String> {
        let mut apps = serde_json::Map::new();
        for id in catalog().iter().map(|a| a.id) {
            let mut app = serde_json::Map::new();
            if let Some(folder) = self.folder(id) {
                app.insert("folder".to_owned(), json!(folder.to_str()?));
                if self.folder_agreed(id) {
                    app.insert("folder_agreed".to_owned(), json!(true));
                }
            }
            if let Some(r) = self.record(id) {
                let installed = json!({
                    "build": r.build,
                    "size": r.program.size,
                    "modified": r.program.modified,
                });
                app.insert("installed".to_owned(), installed);
            }
            if self.auto(id) {
                app.insert("auto".to_owned(), json!(true));
            }
            if let Some(build) = self.skipped(id) {
                app.insert("skipped".to_owned(), json!(build));
            }
            if let Some(build) = self.stopped(id) {
                app.insert("stopped".to_owned(), json!(build));
            }
            if !app.is_empty() {
                apps.insert(id.key().to_owned(), Value::Object(app));
            }
        }
        Some(format!(
            "{:#}\n",
            json!({
                "version": VERSION,
                "apps": apps,
                "light": self.light,
                "system_frame": self.system_frame,
            })
        ))
    }
}

/// Why a settings file cannot be used.
#[derive(Debug, PartialEq)]
enum Unreadable {
    Damaged,
    Newer,
}

/// The settings and the file they live in.
#[derive(Debug)]
pub struct Store {
    file: PathBuf,
    settings: Settings,
    /// The file must not be overwritten: a newer hub wrote it, or it could not be read.
    locked: bool,
}

impl Store {
    /// Reads `file`. A missing file gives empty settings; a damaged one is kept as `.bad`.
    pub fn load(file: PathBuf) -> Self {
        let (settings, locked) = match std::fs::read(&file) {
            Ok(bytes) => match Settings::parse(&String::from_utf8_lossy(&bytes)) {
                Ok(settings) => (settings, false),
                Err(Unreadable::Newer) => (Settings::default(), true),
                Err(Unreadable::Damaged) => {
                    let kept = std::fs::rename(&file, file.with_extension("bad"));
                    (Settings::default(), kept.is_err())
                }
            },
            Err(e) => (Settings::default(), e.kind() != io::ErrorKind::NotFound),
        };
        Store {
            file,
            settings,
            locked,
        }
    }

    /// The settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes the settings and saves them. They hold for this run even if saving fails.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        change(&mut self.settings);
        if self.locked {
            return Err(io::Error::other(
                "the settings file belongs to a newer Creative Hub or cannot be read",
            ));
        }
        let text = self
            .settings
            .to_text()
            .ok_or_else(|| io::Error::other("a folder name cannot be saved"))?;
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Written beside the file and then renamed, so a crash never leaves half a file.
        let new = self.file.with_extension("new");
        std::fs::write(&new, text)?;
        std::fs::rename(&new, &self.file)
    }
}

/// The settings file of this user (`None` if the home folder is unknown).
pub fn default_file() -> Option<PathBuf> {
    let dir = |var: &str| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let folder = match Platform::current() {
        Platform::Windows => dir("APPDATA")?.join("CreativeHub"),
        Platform::Linux => dir("XDG_CONFIG_HOME")
            .or_else(|| Some(dir("HOME")?.join(".config")))?
            .join("creative-hub"),
    };
    Some(folder.join("settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn record(build: u64) -> Record {
        Record {
            build,
            program: Fingerprint {
                size: 10,
                modified: 20,
            },
        }
    }

    #[test]
    fn settings_survive_a_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("hub").join("settings.json");
        let mut store = Store::load(file.clone());
        assert_eq!(store.settings(), &Settings::default());
        store
            .change(|s| {
                s.set_folder(AppId::Ungine, PathBuf::from("/spiele/Übung"));
                s.set_record(AppId::Musiton, Some(record(42)));
                s.set_light(true);
                s.change_frame();
                s.change_auto(AppId::Musiton);
                s.stop(AppId::Musiton, 43);
            })
            .unwrap();
        let again = Store::load(file.clone());
        assert_eq!(again.settings(), store.settings());
        assert_eq!(again.settings().record(AppId::Musiton), Some(record(42)));
        assert!(again.settings().light());
        assert!(again.settings().system_frame());
        assert!(again.settings().auto(AppId::Musiton));
        assert_eq!(again.settings().stopped(AppId::Musiton), Some(43));
        store
            .change(|s| s.set_record(AppId::Musiton, None))
            .unwrap();
        assert_eq!(Store::load(file).settings().record(AppId::Musiton), None);
    }

    #[test]
    fn the_users_word_counts_for_one_folder() {
        let (id, a, b) = (AppId::Musiton, Path::new("/a"), Path::new("/b"));
        let mut settings = Settings::default();
        settings.set_folder(id, a.to_path_buf());
        settings.agree_to_folder(id, b);
        assert!(!settings.folder_agreed(id));
        settings.agree_to_folder(id, a);
        settings.set_folder(id, a.to_path_buf());
        let again = Settings::parse(&settings.to_text().unwrap()).unwrap();
        assert!(again.folder_agreed(id));
        assert_eq!(again, settings);
        settings.set_folder(id, b.to_path_buf());
        assert!(!settings.folder_agreed(id));
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.json");
        for text in ["{", "[]", "{\"version\":\"x\"}", ""] {
            fs::write(&file, text).unwrap();
            let mut store = Store::load(file.clone());
            assert_eq!(store.settings(), &Settings::default());
            assert_eq!(
                fs::read_to_string(tmp.path().join("settings.bad")).unwrap(),
                text
            );
            store
                .change(|s| s.set_record(AppId::Musiton, Some(record(1))))
                .unwrap();
        }
    }

    #[test]
    fn a_newer_file_is_never_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.json");
        fs::write(&file, "{\"version\":2}").unwrap();
        let mut store = Store::load(file.clone());
        assert!(store
            .change(|s| s.set_record(AppId::Musiton, Some(record(1))))
            .is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"version\":2}");
        assert_eq!(store.settings().record(AppId::Musiton), Some(record(1)));
    }

    #[test]
    fn entries_without_sense_are_left_out() {
        let text = r#"{"version":1,"apps":{"musiton":{"folder":3,"installed":{"build":1}},"x":1}}"#;
        assert_eq!(Settings::parse(text), Ok(Settings::default()));
    }
}
