//! Projects of the apps: which ones were used last, and collections of projects that belong
//! together, such as a game, its songs and its notes.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::Value;

use crate::backup::{settings_dir, UserDirs};
use crate::catalog::AppId;

/// The apps whose projects the hub knows: they write lists of them and open one when they start.
pub const WITH_PROJECTS: [AppId; 3] = [AppId::Ungine, AppId::Musiton, AppId::Knowlify];

/// A project of an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    /// The app that opens it.
    pub app: AppId,
    /// Its file; for Knowlify the folder with the notes.
    pub path: PathBuf,
}

impl Project {
    /// Its name for people.
    pub fn name(&self) -> String {
        let name = match self.app {
            AppId::Knowlify => self.path.file_name(),
            _ => self.path.file_stem(),
        };
        let name = name.unwrap_or(self.path.as_os_str());
        name.to_string_lossy().into_owned()
    }

    /// What the app gets when it starts, so that it opens the project.
    pub fn args(&self) -> Vec<OsString> {
        let path = self.path.clone().into_os_string();
        match self.app {
            AppId::Knowlify => vec!["--vault".into(), path],
            _ => vec![path],
        }
    }
}

/// A project and when it was used last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Used {
    /// The project.
    pub project: Project,
    /// Seconds since 1970 (0 = unknown).
    pub at: u64,
}

/// Projects that belong together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    /// Its name; no two collections have the same.
    pub name: String,
    /// The projects, in the order they were added.
    pub projects: Vec<Project>,
}

/// When `path` was changed last, in seconds since 1970 (0 = unknown).
fn changed(path: &Path) -> u64 {
    let time = fs::metadata(path).and_then(|data| data.modified()).ok();
    let time = time.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    time.map_or(0, |t| t.as_secs())
}

/// The projects that `app` remembers, also those that are gone. Without its list, or if that is
/// damaged, there are none.
pub fn remembered(dirs: &UserDirs, app: AppId) -> Vec<Used> {
    let Some(settings) = settings_dir(dirs, app) else {
        return Vec::new();
    };
    let read = |name: &str| fs::read_to_string(settings.join(name)).unwrap_or_default();
    let list = |name: &str, key: &str| -> Vec<Value> {
        let file: Value = serde_json::from_str(&read(name)).unwrap_or_default();
        file[key].as_array().cloned().unwrap_or_default()
    };
    let used = |path: &str, at: Option<u64>| {
        let path = PathBuf::from(path);
        let at = at.unwrap_or_else(|| changed(&path));
        let project = Project { app, path };
        Used { project, at }
    };
    match app {
        AppId::Ungine => list("recent_projects.json", "projects")
            .iter()
            .filter_map(|p| Some(used(p["file"].as_str()?, p["lastOpened"].as_u64())))
            .collect(),
        AppId::Musiton => list("settings.json", "recent_projects")
            .iter()
            .filter_map(|p| Some(used(p.as_str()?, None)))
            .collect(),
        AppId::Knowlify => {
            let name = "last-vault.txt";
            let text = read(name);
            let vault = text.trim_end_matches(['\r', '\n']);
            // The file is written when the folder is opened.
            let vault =
                (!vault.is_empty()).then(|| used(vault, Some(changed(&settings.join(name)))));
            vault.into_iter().collect()
        }
        _ => Vec::new(),
    }
}

/// The projects of all apps that are still there, the one used last first.
pub fn recent(dirs: &UserDirs) -> Vec<Used> {
    let all = WITH_PROJECTS.iter().flat_map(|app| remembered(dirs, *app));
    let mut all: Vec<_> = all.filter(|u| u.project.path.exists()).collect();
    all.sort_by_key(|u| std::cmp::Reverse(u.at));
    all
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::catalog::Platform;

    #[test]
    fn the_last_projects_of_all_apps_are_listed() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let dirs = UserDirs {
            config: Some(config.clone()),
            ..UserDirs::none(Platform::Linux)
        };
        assert_eq!(recent(&dirs), []);
        let file = |name: &str| {
            let path = tmp.path().join(name);
            fs::write(&path, "x").unwrap();
            path
        };
        let (game, old, song) = (
            file("Maze.ungineproj"),
            file("Old.ungineproj"),
            file("a.b.musiton"),
        );
        let notes = tmp.path().join("My.notes");
        fs::create_dir_all(&notes).unwrap();
        for (app, name, text) in [
            (
                "ungine",
                "recent_projects.json",
                json!({ "projects": [
                    { "file": old, "lastOpened": 1 },
                    { "file": game, "lastOpened": 99_999_999_999_u64 },
                    { "file": tmp.path().join("gone.ungineproj"), "lastOpened": 5 },
                    { "name": "damaged" },
                ]})
                .to_string(),
            ),
            (
                "musiton",
                "settings.json",
                json!({ "recent_projects": [song, 7] }).to_string(),
            ),
            (
                "knowlify",
                "last-vault.txt",
                format!("{}\n", notes.display()),
            ),
        ] {
            fs::create_dir_all(config.join(app)).unwrap();
            fs::write(config.join(app).join(name), text).unwrap();
        }
        let all = recent(&dirs);
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].project.path, game);
        assert_eq!(all[3].project.path, old);
        let of = |app| &all.iter().find(|u| u.project.app == app).unwrap().project;
        let (song_project, vault) = (of(AppId::Musiton), of(AppId::Knowlify));
        assert_eq!(song_project.name(), "a.b");
        assert_eq!(song_project.args(), [song.into_os_string()]);
        assert_eq!(vault.name(), "My.notes");
        assert_eq!(vault.args(), ["--vault".into(), notes.into_os_string()]);
        assert_eq!(remembered(&dirs, AppId::Ungine).len(), 3);

        fs::write(config.join("ungine/recent_projects.json"), "damaged").unwrap();
        assert_eq!(recent(&dirs).len(), 2);
    }
}
