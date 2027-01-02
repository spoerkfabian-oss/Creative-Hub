//! What the hub remembers: folders the user chose, builds the hub installed and the user's choices.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::catalog::{catalog, AppId, Platform};
use crate::install::{Fingerprint, Record};
use crate::prefs::Prefs;
use crate::projects::{Collection, Project, WITH_PROJECTS};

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
    /// Newest builds the user was told of or saw in the window.
    told: BTreeMap<&'static str, u64>,
    /// Apps still to be updated once the updated hub has started.
    waiting: BTreeSet<&'static str>,
    prefs: Prefs,
    /// Where backups go.
    backup_folder: Option<PathBuf>,
    /// The user's own folders that are backed up too.
    backup_extra: Vec<PathBuf>,
    collections: Vec<Collection>,
}

/// The collections in the settings file; what is damaged is left out.
fn read_collections(value: &Value) -> Vec<Collection> {
    let project = |value: &Value| {
        let key = value["app"].as_str()?;
        let app = WITH_PROJECTS.iter().find(|a| a.key() == key)?;
        let path = PathBuf::from(value["path"].as_str()?);
        path.is_absolute().then_some(Project { app: *app, path })
    };
    let mut all: Vec<Collection> = Vec::new();
    for value in value.as_array().into_iter().flatten() {
        let Some(name) = value["name"].as_str() else {
            continue;
        };
        if all.iter().any(|c| c.name == name) {
            continue;
        }
        let projects = value["projects"].as_array().into_iter().flatten();
        all.push(Collection {
            name: name.to_owned(),
            projects: projects.filter_map(project).collect(),
        });
    }
    all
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

    /// The newest build of `id` that the user was told of.
    pub fn told(&self, id: AppId) -> Option<u64> {
        self.told.get(id.key()).copied()
    }

    /// Remembers that the user knows of `build` of `id`.
    pub fn tell(&mut self, id: AppId, build: u64) {
        self.told.insert(id.key(), build);
    }

    /// Whether `id` is still to be updated once the updated hub has started.
    pub fn waiting(&self, id: AppId) -> bool {
        self.waiting.contains(id.key())
    }

    /// Remembers which apps the updated hub updates after its start; replaces the last ones.
    pub fn set_waiting(&mut self, apps: &[AppId]) {
        self.waiting = apps.iter().map(|id| id.key()).collect();
    }

    /// The user's choices on the settings page.
    pub fn prefs(&self) -> Prefs {
        self.prefs
    }

    /// Remembers the user's choices on the settings page.
    pub fn set_prefs(&mut self, prefs: Prefs) {
        self.prefs = prefs;
    }

    /// Where backups go (`None` = not chosen yet).
    pub fn backup_folder(&self) -> Option<&Path> {
        self.backup_folder.as_deref()
    }

    /// Remembers where backups go.
    pub fn set_backup_folder(&mut self, folder: PathBuf) {
        self.backup_folder = Some(folder);
    }

    /// The user's own folders that are backed up too.
    pub fn backup_extra(&self) -> &[PathBuf] {
        &self.backup_extra
    }

    /// Backs up `folder` too.
    pub fn add_backup_extra(&mut self, folder: PathBuf) {
        if !self.backup_extra.contains(&folder) {
            self.backup_extra.push(folder);
        }
    }

    /// Backs up `folder` no longer.
    pub fn remove_backup_extra(&mut self, folder: &Path) {
        self.backup_extra.retain(|f| f != folder);
    }

    /// The user's collections of projects.
    pub fn collections(&self) -> &[Collection] {
        &self.collections
    }

    /// Adds an empty collection, unless there is one with this name.
    pub fn add_collection(&mut self, name: &str) {
        let name = name.trim();
        if !name.is_empty() && !self.collections.iter().any(|c| c.name == name) {
            self.collections.push(Collection {
                name: name.to_owned(),
                projects: Vec::new(),
            });
        }
    }

    /// Removes a collection; its projects stay where they are.
    pub fn remove_collection(&mut self, name: &str) {
        self.collections.retain(|c| c.name != name);
    }

    /// Puts `project` into the collection `name`, or takes it out if it is in there.
    pub fn change_collection(&mut self, name: &str, project: Project) {
        let mut all = self.collections.iter_mut();
        if let Some(collection) = all.find(|c| c.name == name) {
            match collection.projects.iter().position(|p| *p == project) {
                Some(at) => {
                    collection.projects.remove(at);
                }
                None => collection.projects.push(project),
            }
        }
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
            prefs: Prefs::parse(&value),
            collections: read_collections(&value["collections"]),
            backup_folder: value["backup"]["folder"].as_str().map(PathBuf::from),
            ..Settings::default()
        };
        let extra = value["backup"]["extra"].as_array();
        for folder in extra.into_iter().flatten().filter_map(Value::as_str) {
            settings.add_backup_extra(PathBuf::from(folder));
        }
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
            if app["waiting"] == true {
                settings.waiting.insert(id.key());
            }
            if let Some(build) = app["skipped"].as_u64() {
                settings.skip(id, build);
            }
            if let Some(build) = app["told"].as_u64() {
                settings.tell(id, build);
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
            if self.waiting(id) {
                app.insert("waiting".to_owned(), json!(true));
            }
            if let Some(build) = self.skipped(id) {
                app.insert("skipped".to_owned(), json!(build));
            }
            if let Some(build) = self.told(id) {
                app.insert("told".to_owned(), json!(build));
            }
            if let Some(build) = self.stopped(id) {
                app.insert("stopped".to_owned(), json!(build));
            }
            if !app.is_empty() {
                apps.insert(id.key().to_owned(), Value::Object(app));
            }
        }
        let mut file = serde_json::Map::new();
        file.insert("version".to_owned(), json!(VERSION));
        file.insert("apps".to_owned(), Value::Object(apps));
        self.prefs.write(&mut file);
        let mut collections = Vec::new();
        for collection in &self.collections {
            let mut projects = Vec::new();
            for project in &collection.projects {
                let path = project.path.to_str()?;
                projects.push(json!({ "app": project.app.key(), "path": path }));
            }
            collections.push(json!({ "name": collection.name, "projects": projects }));
        }
        file.insert("collections".to_owned(), json!(collections));
        let mut backup = serde_json::Map::new();
        if let Some(folder) = self.backup_folder() {
            backup.insert("folder".to_owned(), json!(folder.to_str()?));
        }
        let extra: Option<Vec<_>> = self.backup_extra.iter().map(|f| f.to_str()).collect();
        backup.insert("extra".to_owned(), json!(extra?));
        file.insert("backup".to_owned(), Value::Object(backup));
        Some(format!("{:#}\n", Value::Object(file)))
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
    /// The last change could not be saved: the file does not have it.
    unsaved: bool,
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
            unsaved: false,
        }
    }

    /// The settings.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Changes the settings and saves them. They hold for this run even if saving fails. What
    /// another hub saved meanwhile (one in the background, or a second window) stays.
    pub fn change(&mut self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        // Held until everything is saved. Without it (a drive that knows no locks) only two
        // changes in the same moment could get in each other's way.
        let _alone = self.alone();
        if !self.locked && !self.unsaved {
            // Damaged: what this hub knows is better. Gone: it is written anew.
            match std::fs::read(&self.file).map(|b| Settings::parse(&String::from_utf8_lossy(&b))) {
                Ok(Ok(saved)) => self.settings = saved,
                // The hub was updated while this one still runs.
                Ok(Err(Unreadable::Newer)) => self.locked = true,
                Ok(Err(Unreadable::Damaged)) | Err(_) => {}
            }
        }
        change(&mut self.settings);
        let saved = self.save();
        self.unsaved = saved.is_err();
        saved
    }

    /// Waits until no other hub changes the settings; they do so until the file is dropped.
    fn alone(&self) -> io::Result<File> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let lock = self.file.with_extension("lock");
        // Windows locks no file that is opened only to append.
        let mut options = File::options();
        let lock = options.read(true).append(true).create(true).open(lock)?;
        lock.lock()?;
        Ok(lock)
    }

    /// Writes the settings into the file.
    fn save(&self) -> io::Result<()> {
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
        let mut file = File::create(&new)?;
        file.write_all(text.as_bytes())?;
        // Else a power cut could leave the new name with nothing in it.
        file.sync_all()?;
        drop(file);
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
    fn two_hubs_that_save_at_once_lose_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("hub/settings.json");
        std::thread::scope(|threads| {
            for hub in 0..4 {
                let file = file.clone();
                threads.spawn(move || {
                    let mut store = Store::load(file);
                    for n in 0..25 {
                        let name = format!("{hub}-{n}");
                        store.change(|s| s.add_collection(&name)).unwrap();
                    }
                });
            }
        });
        assert_eq!(Store::load(file).settings().collections().len(), 100);
    }

    #[test]
    fn collections_are_kept_and_damaged_ones_left_out() {
        let project = |app, name: &str| Project {
            app,
            path: std::env::temp_dir().join(name),
        };
        let game = project(AppId::Ungine, "Maze.ungineproj");
        let song = project(AppId::Musiton, "Song.musiton");
        let mut settings = Settings::default();
        settings.add_collection(" Maze ");
        settings.add_collection("Maze");
        settings.add_collection("  ");
        settings.add_collection("Old");
        for project in [&game, &song, &game, &game] {
            settings.change_collection("Maze", project.clone());
        }
        settings.change_collection("unknown", game.clone());
        settings.remove_collection("Old");
        let maze = Collection {
            name: "Maze".to_owned(),
            projects: vec![song, game],
        };
        assert_eq!(settings.collections(), std::slice::from_ref(&maze));

        let good = &json!([{ "name": "a", "projects": [
            { "app": "ambiton", "path": "/x" },
            { "app": "ungine", "path": "relative" },
            7,
        ]}, { "name": "a" }, { "projects": [] }]);
        let read = read_collections(good);
        assert_eq!(read.len(), 1);
        assert!(read[0].projects.is_empty());
        assert!(read_collections(&json!("damaged")).is_empty());
    }

    #[test]
    fn two_hubs_do_not_undo_each_others_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.json");
        let mut one = Store::load(file.clone());
        let mut two = Store::load(file.clone());
        one.change(|s| s.tell(AppId::Musiton, 1)).unwrap();
        two.change(|s| s.tell(AppId::Ungine, 2)).unwrap();
        one.change(|s| s.tell(AppId::Ambiton, 3)).unwrap();
        let all = Store::load(file.clone()).settings;
        let told = [AppId::Musiton, AppId::Ungine, AppId::Ambiton].map(|id| all.told(id));
        assert_eq!(told, [Some(1), Some(2), Some(3)]);
        // A newer hub took over: its file stays as it is.
        let newer = r#"{"version": 99}"#;
        fs::write(&file, newer).unwrap();
        assert!(one.change(|s| s.tell(AppId::Musiton, 9)).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), newer);
    }

    #[test]
    fn settings_survive_a_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let song = Project {
            app: AppId::Musiton,
            path: tmp.path().join("Song.musiton"),
        };
        let file = tmp.path().join("hub").join("settings.json");
        let mut store = Store::load(file.clone());
        assert_eq!(store.settings(), &Settings::default());
        store
            .change(|s| {
                s.set_folder(AppId::Ungine, PathBuf::from("/spiele/Übung"));
                s.set_record(AppId::Musiton, Some(record(42)));
                s.set_prefs(Prefs {
                    messages: false,
                    ..Prefs::default()
                });
                s.change_auto(AppId::Musiton);
                s.tell(AppId::Musiton, 44);
                s.set_waiting(&[AppId::Musiton]);
                s.set_backup_folder(PathBuf::from("/usb"));
                s.add_collection("Maze");
                s.change_collection("Maze", song.clone());
                s.add_backup_extra(PathBuf::from("/a"));
                s.add_backup_extra(PathBuf::from("/a"));
                s.add_backup_extra(PathBuf::from("/b"));
                s.remove_backup_extra(Path::new("/b"));
                s.stop(AppId::Musiton, 43);
            })
            .unwrap();
        let again = Store::load(file.clone());
        assert_eq!(again.settings(), store.settings());
        assert_eq!(again.settings().record(AppId::Musiton), Some(record(42)));
        assert!(!again.settings().prefs().messages);
        assert_eq!(again.settings().backup_folder(), Some(Path::new("/usb")));
        assert_eq!(again.settings().collections()[0].projects, [song]);
        assert_eq!(again.settings().backup_extra(), [PathBuf::from("/a")]);
        assert!(again.settings().auto(AppId::Musiton));
        assert_eq!(again.settings().stopped(AppId::Musiton), Some(43));
        assert_eq!(again.settings().told(AppId::Musiton), Some(44));
        assert!(again.settings().waiting(AppId::Musiton));
        assert!(!again.settings().waiting(AppId::Ungine));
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
