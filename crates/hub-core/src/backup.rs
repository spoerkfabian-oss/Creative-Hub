//! Backups: which files belong to the apps' settings and to the user's projects, writing them into
//! one zip file, and bringing them back.
//!
//! A backup is an ordinary zip file that can be opened without the hub. `backup.json` in it says
//! what its folders are. It is written beside its final place, read back completely, and only
//! then gets its name. Bringing something back never overwrites a file: projects go beside what is
//! there, settings that are replaced are kept in a folder of their own.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, File, TryLockError};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf, Prefix};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{json, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::catalog::{catalog, AppId, Platform};
use crate::projects::{remembered, Project, WITH_PROJECTS};

/// Version of the file format this hub writes.
const VERSION: u64 = 1;
/// Most bytes of the list of contents.
const MAX_LIST: u64 = 64 << 20;
/// Most left out files that the list names.
const MAX_LEFT_OUT: usize = 2_000;
/// The list of contents inside a backup.
const LIST: &str = "backup.json";
/// Start of a backup's file name.
const PREFIX: &str = "creative-hub-";
/// Start of the names of folders that keep replaced settings.
const ASIDE: &str = "before restore ";
/// Name of the folder into which files are unpacked before they are put in place.
const UNPACKED: &str = ".creative-hub-restore";

/// Why something could not be backed up or brought back.
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    /// The user stopped it.
    #[error("Cancelled")]
    Cancelled,
    /// There is nothing to back up.
    #[error("there is nothing to back up yet")]
    Nothing,
    /// The project is not where it was, or is too much for one zip file.
    #[error("the project is gone, or it is your whole home folder")]
    NoProject,
    /// The zip file of a project would lie in the project.
    #[error("please choose a folder outside the project")]
    Inside,
    /// The file is no backup, or damaged.
    #[error("the backup is damaged or was not made by Creative Hub")]
    Damaged,
    /// A newer hub made it.
    #[error("a newer Creative Hub made this backup; update the hub first")]
    Newer,
    /// What is in the backup does not fit on the disk.
    #[error("there is not enough free space for it")]
    NoSpace,
    /// Reading or writing failed.
    #[error("{0}")]
    Io(#[from] io::Error),
}

/// The user's folders in which apps keep their data (`None` = unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserDirs {
    /// Operating system.
    pub platform: Platform,
    /// The home folder.
    pub home: Option<PathBuf>,
    /// `%APPDATA%`, or `~/.config` on Linux.
    pub config: Option<PathBuf>,
    /// `%APPDATA%`, or `~/.local/share` on Linux.
    pub data: Option<PathBuf>,
    /// `%LOCALAPPDATA%`, or `~/.local/state` on Linux.
    pub state: Option<PathBuf>,
}

impl UserDirs {
    /// No known folders: nothing is found.
    pub fn none(platform: Platform) -> Self {
        UserDirs {
            platform,
            home: None,
            config: None,
            data: None,
            state: None,
        }
    }

    /// The real folders of this user.
    pub fn detect() -> Self {
        let dir = |var: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let platform = Platform::current();
        let (home, config, data, state) = match platform {
            Platform::Windows => (
                dir("USERPROFILE"),
                dir("APPDATA"),
                dir("APPDATA"),
                dir("LOCALAPPDATA"),
            ),
            Platform::Linux => {
                let home = dir("HOME");
                let below = |path: &str| home.as_ref().map(|h| h.join(path));
                let config = dir("XDG_CONFIG_HOME").or_else(|| below(".config"));
                let data = dir("XDG_DATA_HOME").or_else(|| below(".local/share"));
                let state = dir("XDG_STATE_HOME").or_else(|| below(".local/state"));
                (home, config, data, state)
            }
        };
        UserDirs {
            platform,
            home,
            config,
            data,
            state,
        }
    }
}

/// A folder in which an app keeps settings.
struct Place {
    app: AppId,
    /// Its name in the backup; never changes.
    key: &'static str,
    /// Below `%APPDATA%` on Windows (empty = not there).
    windows: &'static str,
    /// Below `~/.config` on Linux, or below `~/.local/share` if `data` (empty = not there).
    linux: &'static str,
    data: bool,
    /// What is not worth keeping, belongs to a running program or is secret; paths inside.
    skip: &'static [&'static str],
}

/// Where the apps keep their settings (read in their source code). Left out: whatever can be
/// downloaded or computed again, and Ungine's secret keys for signing games.
const PLACES: [Place; 11] = [
    Place {
        app: AppId::Ungine,
        key: "settings",
        windows: "Ungine",
        linux: "ungine",
        data: false,
        skip: &[
            "cache",
            "update",
            "editors",
            "keys",
            "pipelines.bin",
            "editor.log",
        ],
    },
    Place {
        app: AppId::Musiton,
        key: "settings",
        windows: "Musiton/config",
        linux: "musiton",
        data: false,
        skip: &[],
    },
    Place {
        app: AppId::Musiton,
        key: "presets",
        windows: "Musiton/data/presets",
        linux: "musiton/presets",
        data: true,
        skip: &[],
    },
    Place {
        app: AppId::Musiton,
        key: "autosave",
        windows: "Musiton/data/autosave",
        linux: "musiton/autosave",
        data: true,
        skip: &[],
    },
    // What other apps sent with "Send to Musiton".
    Place {
        app: AppId::Musiton,
        key: "received",
        windows: "Musiton/data/Received",
        linux: "musiton/Received",
        data: true,
        skip: &[],
    },
    Place {
        app: AppId::Ambiton,
        key: "settings",
        windows: "ambiton/data",
        linux: "ambiton",
        data: true,
        skip: &[],
    },
    Place {
        app: AppId::Soundify,
        key: "settings",
        windows: "soundify",
        linux: "soundify",
        data: false,
        skip: &[],
    },
    Place {
        app: AppId::Knowlify,
        key: "settings",
        windows: "Knowlify",
        linux: "knowlify",
        data: false,
        skip: &[],
    },
    Place {
        app: AppId::SysMon,
        key: "settings",
        windows: "",
        linux: "sysmon-desktop",
        data: false,
        skip: &[],
    },
    Place {
        app: AppId::Vaultiton,
        key: "settings",
        windows: "Vaultiton/data",
        linux: "vaultiton",
        data: true,
        skip: &["index.db-shm"],
    },
    Place {
        app: AppId::Hub,
        key: "settings",
        windows: "CreativeHub",
        linux: "creative-hub",
        data: false,
        skip: &[
            "settings.bad",
            "settings.new",
            "background.lock",
            "background.stop",
            "window.lock",
            "settings.lock",
        ],
    },
];

impl Place {
    /// The folder on this computer.
    fn dir(&self, dirs: &UserDirs) -> Option<PathBuf> {
        let base = if self.data { &dirs.data } else { &dirs.config };
        let path = match dirs.platform {
            Platform::Windows => self.windows,
            Platform::Linux => self.linux,
        };
        (!path.is_empty())
            .then_some(base.as_ref())?
            .map(|b| b.join(path))
    }
}

/// The folder with the settings of `app` on this computer (`None` = it has none).
pub(crate) fn settings_dir(dirs: &UserDirs, app: AppId) -> Option<PathBuf> {
    let mut places = PLACES.iter();
    places
        .find(|p| p.app == app && p.key == "settings")?
        .dir(dirs)
}

/// What a part of a backup is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Settings of an app, from the place with this key.
    Settings(&'static str),
    /// A project of an app, or a folder the user chose.
    Project,
}

/// A folder to back up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The app it belongs to (`None` = a folder the user chose).
    pub app: Option<AppId>,
    /// What it is.
    pub kind: Kind,
    /// Its name for people.
    pub name: String,
    /// The folder.
    pub root: PathBuf,
    /// Only these files and folders in it (empty = all).
    only: Vec<OsString>,
    /// Without these paths in it.
    skip: &'static [&'static str],
}

/// What a backup would hold.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The user's home folder: projects in it are found again under another user name.
    pub home: Option<PathBuf>,
    /// The folders.
    pub items: Vec<Item>,
    /// What an app or the user named, but cannot be backed up.
    pub missing: Vec<String>,
    /// The apps that are installed, so that another computer can get them too.
    pub apps: Vec<AppId>,
}

/// Looks what belongs into a backup of `app`, or of all apps and the folders `extra`.
/// `collected`: projects to back up beside those that the apps remember.
pub fn plan(dirs: &UserDirs, app: Option<AppId>, extra: &[PathBuf], collected: &[Project]) -> Plan {
    let mut plan = Plan {
        home: dirs.home.clone(),
        ..Plan::default()
    };
    let wanted = |id: AppId| app.is_none_or(|app| app == id);
    for place in PLACES.iter().filter(|p| wanted(p.app)) {
        let Some(root) = place.dir(dirs).filter(|d| d.is_dir()) else {
            continue;
        };
        plan.items.push(Item {
            app: Some(place.app),
            kind: Kind::Settings(place.key),
            name: place.key.to_owned(),
            root,
            only: Vec::new(),
            skip: place.skip,
        });
    }
    let mut projects = Vec::new();
    let used = WITH_PROJECTS.iter().flat_map(|id| remembered(dirs, *id));
    let all = used.map(|u| u.project).chain(collected.iter().cloned());
    projects.extend(all.filter(|p| wanted(p.app)).filter_map(project_item));
    if app.is_none() {
        projects.extend(extra.iter().map(|dir| whole(None, dir.clone())));
    }
    for item in projects {
        add_project(&mut plan, item);
    }
    plan
}

/// A project that is all of the folder `root`.
fn whole(app: Option<AppId>, root: PathBuf) -> Item {
    let name = root.file_name().unwrap_or(root.as_os_str());
    Item {
        app,
        kind: Kind::Project,
        name: name.to_string_lossy().into_owned(),
        root,
        only: Vec::new(),
        skip: &[],
    }
}

/// Adds `item` to `plan` unless it is there already.
fn add_project(plan: &mut Plan, item: Item) {
    let home = plan.home.as_deref();
    // All of the home folder, or even more, is never one project.
    let too_much = item.only.is_empty() && home.is_some_and(|h| h.starts_with(&item.root));
    let main = item
        .only
        .first()
        .map_or(item.root.clone(), |n| item.root.join(n));
    if too_much || !item.root.is_absolute() || !main.exists() {
        plan.missing.push(main.display().to_string());
        return;
    }
    let covers = |old: &Item, new: &Item| {
        old.kind == Kind::Project
            && old.only.is_empty()
            && (old.root == new.root || old.skip.is_empty() && new.root.starts_with(&old.root))
    };
    for old in &mut plan.items {
        if covers(old, &item) {
            return;
        }
        // Several songs in one folder.
        let both = !old.only.is_empty() && !item.only.is_empty();
        if old.kind == Kind::Project && old.root == item.root && both {
            for name in item.only {
                if !old.only.contains(&name) {
                    old.only.push(name);
                }
            }
            return;
        }
    }
    plan.items
        .retain(|old| old.kind != Kind::Project || !covers(&item, old));
    plan.items.push(item);
}

/// What of `project` is backed up (`None` = its path names no file in a folder).
fn project_item(project: Project) -> Option<Item> {
    let Project { app, path } = project;
    if app == AppId::Knowlify {
        return Some(whole(Some(app), path));
    }
    let root = path.parent()?.to_path_buf();
    let item = whole(Some(app), root);
    Some(match app {
        AppId::Ungine => Item {
            skip: &["Saved/Cache", "Saved/Trash"],
            ..item
        },
        // A song may lie among other things, e.g. directly in "Documents".
        _ => Item {
            only: [path.file_name()?, "audio".as_ref(), "plugins".as_ref()]
                .map(|n| n.to_owned())
                .to_vec(),
            ..item
        },
    })
}

/// A finished backup.
#[derive(Debug, PartialEq, Eq)]
pub struct Made {
    /// The zip file.
    pub file: PathBuf,
    /// Its size in bytes.
    pub size: u64,
    /// Files and folders that could not be read.
    pub left_out: Vec<String>,
}

/// Called with the bytes done so far and all bytes; `false` stops the work.
pub type Watch<'a> = &'a dyn Fn(u64, u64) -> bool;

/// A file or folder on its way into the backup.
struct Source {
    path: PathBuf,
    /// Its name in the zip file.
    name: String,
    /// Bytes (`None` = a folder).
    size: Option<u64>,
}

/// Writes a backup of `plan` into the folder `dir`. `app`: the only app in it; `hub`: build of
/// this hub; `now`: seconds since 1970.
pub fn create(
    plan: &Plan,
    dir: &Path,
    app: Option<AppId>,
    hub: Option<u64>,
    now: u64,
    watch: Watch<'_>,
) -> Result<Made, BackupError> {
    if plan.items.is_empty() {
        return Err(BackupError::Nothing);
    }
    let mut left_out = plan.missing.clone();
    let mut sources = Vec::new();
    let mut entries = Vec::new();
    let mut names = HashSet::new();
    for item in &plan.items {
        let folder = zip_folder(item, &mut names);
        collect(item, dir, &folder, &mut sources, &mut left_out);
        entries.push((item, folder));
    }
    fs::create_dir_all(dir)?;
    let app_part = app.map_or(String::new(), |a| format!("{}-", a.key()));
    let file = dir.join(format!("{PREFIX}{app_part}{}.zip", stamp(now)));
    remove_unfinished(dir)?;
    let part = file.with_extension("part");
    let out = begin(&part, &file)?;
    let written = write_zip(&out, &sources, &mut left_out, watch, |left_out| {
        Some(list_text(&entries, app, hub, now, plan, left_out))
    });
    finish(written, out, &part, file, left_out)
}

/// Creates `part`, which will become `file`; an error if one of them is there. Another hub may
/// write the same in the same second. Until it is closed, [`remove_unfinished`] leaves it alone.
fn begin(part: &Path, file: &Path) -> io::Result<File> {
    let out = private_file(part)?;
    // Without locks (on some network drives) only the next backup must not come too early.
    let _ = out.try_lock();
    // Only now: whoever wrote it had `part` until then.
    if file.exists() {
        drop(out);
        fs::remove_file(part)?;
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    Ok(out)
}

/// Gives the written zip file `part` its name `file`, or deletes it if writing failed. `out` is
/// `part`, still open: no other hub takes it for a leftover before it has its name.
fn finish(
    written: Result<(), BackupError>,
    out: File,
    part: &Path,
    file: PathBuf,
    left_out: Vec<String>,
) -> Result<Made, BackupError> {
    let done = written.and_then(|()| Ok(fs::rename(part, &file)?));
    drop(out);
    if let Err(e) = done {
        // Nobody takes half a backup for a whole one.
        let _ = fs::remove_file(part);
        return Err(e);
    }
    let size = fs::metadata(&file)?.len();
    Ok(Made {
        file,
        size,
        left_out,
    })
}

/// Writes only `project` into a new zip file in the folder `dir`, to keep or to give away. It
/// holds what a backup holds of the project, in one folder with the project's name. `home`: the
/// user's home folder; `now`: seconds since 1970.
pub fn pack(
    project: &Project,
    home: Option<&Path>,
    dir: &Path,
    now: u64,
    watch: Watch<'_>,
) -> Result<Made, BackupError> {
    let mut plan = Plan {
        home: home.map(Path::to_path_buf),
        ..Plan::default()
    };
    if let Some(item) = project_item(project.clone()) {
        add_project(&mut plan, item);
    }
    let item = plan.items.first().ok_or(BackupError::NoProject)?;
    // The same folder may be written in several ways.
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let (root, target) = (real(&item.root), real(dir));
    let inside = match item.only.as_slice() {
        [] => target.starts_with(&root),
        only => only.iter().any(|name| target.starts_with(root.join(name))),
    };
    if inside {
        return Err(BackupError::Inside);
    }
    fs::create_dir_all(dir)?;
    let name = plain_name(&project.name());
    let name = if name.is_empty() { "Project" } else { &name };
    let (mut sources, mut left_out) = (Vec::new(), Vec::new());
    collect(item, dir, name, &mut sources, &mut left_out);
    let file = dir.join(format!("{name} {}.zip", stamp(now)));
    let part = dir.join(format!("{name} {}.part", stamp(now)));
    let out = begin(&part, &file)?;
    let written = write_zip(&out, &sources, &mut left_out, watch, |_| None);
    finish(written, out, &part, file, left_out)
}

/// `name` with only such characters as every system allows in a file name.
fn plain_name(name: &str) -> String {
    let plain = |c: char| {
        if c.is_alphanumeric() || " -_".contains(c) {
            c
        } else {
            '_'
        }
    };
    let name: String = name.chars().map(plain).collect();
    name.trim().to_owned()
}

/// Deletes what backups left in `dir` that were stopped with the hub, but not what another hub
/// writes at the moment.
fn remove_unfinished(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)?.flatten() {
        let name = entry.file_name();
        let part = name.to_str().and_then(|n| n.strip_suffix(".part"));
        if part.is_some_and(|n| read_name(n).is_some()) && !in_use(&entry.path()) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Whether another hub writes the file `part` at the moment.
fn in_use(part: &Path) -> bool {
    // Some network drives lock only files that may be written.
    let file = File::options().read(true).write(true).open(part);
    let lock = file.map(|file| file.try_lock());
    matches!(lock, Ok(Err(TryLockError::WouldBlock)))
}

/// The folder of `item` in the zip file; no two are the same, whatever their case.
fn zip_folder(item: &Item, names: &mut HashSet<String>) -> String {
    let app = item.app.map_or("folders", AppId::key);
    let base = match item.kind {
        Kind::Settings(key) => format!("settings/{app}/{key}"),
        Kind::Project => format!("projects/{app}/{}", plain_name(&item.name)),
    };
    let mut folder = base.clone();
    let mut n = 2;
    while !names.insert(folder.to_lowercase()) {
        folder = format!("{base} ({n})");
        n += 1;
    }
    folder
}

/// Notes the files of `item`. Links are not followed, and the folder `backups` is left out.
fn collect(
    item: &Item,
    backups: &Path,
    folder: &str,
    sources: &mut Vec<Source>,
    left_out: &mut Vec<String>,
) {
    // The same folder may be written in several ways: with links, or in other case on Windows.
    // With the backups in it, each backup would hold all the earlier ones.
    // Some drives cannot say where a folder really lies: then the paths as they are written count.
    let real = fs::canonicalize(&item.root).and_then(|r| Ok((r, fs::canonicalize(backups)?)));
    let (root, backups) = real.unwrap_or_else(|_| (item.root.clone(), backups.to_path_buf()));
    let backups = backups.strip_prefix(root).ok().map(Path::to_path_buf);
    // Folders still to be looked at, with their path inside the item.
    let mut open = vec![(item.root.clone(), String::new())];
    while let Some((dir, inside)) = open.pop() {
        let Ok(list) = fs::read_dir(&dir) else {
            left_out.push(dir.display().to_string());
            continue;
        };
        for entry in list {
            let Ok(entry) = entry else {
                left_out.push(dir.display().to_string());
                continue;
            };
            let (path, name) = (entry.path(), entry.file_name());
            if inside.is_empty() && !item.only.is_empty() && !item.only.contains(&name) {
                continue;
            }
            let (Some(name), Ok(data)) = (name.to_str(), entry.metadata()) else {
                left_out.push(path.display().to_string());
                continue;
            };
            let below = if inside.is_empty() {
                name.to_owned()
            } else {
                format!("{inside}/{name}")
            };
            let ours = inside.is_empty() && (name.starts_with(ASIDE) || name == UNPACKED);
            let old_backup = match backups.as_deref() {
                // They lie beside other files of the user.
                Some(dir) if dir.as_os_str().is_empty() => {
                    let stem = below.strip_suffix(".zip").or(below.strip_suffix(".part"));
                    stem.is_some_and(|n| read_name(n).is_some())
                }
                Some(dir) => dir == Path::new(&below),
                None => false,
            };
            if ours || old_backup || item.skip.contains(&below.as_str()) {
                continue;
            }
            // Windows would take it for a folder.
            if name.contains('\\') {
                left_out.push(path.display().to_string());
                continue;
            }
            let size = if data.is_dir() {
                open.push((path.clone(), below.clone()));
                None
            } else if data.is_file() {
                Some(data.len())
            } else {
                // A link or a device.
                left_out.push(path.display().to_string());
                continue;
            };
            sources.push(Source {
                path,
                name: format!("{folder}/{below}"),
                size,
            });
        }
    }
}

/// The text of [`LIST`].
fn list_text(
    entries: &[(&Item, String)],
    app: Option<AppId>,
    hub: Option<u64>,
    now: u64,
    plan: &Plan,
    left_out: &[String],
) -> String {
    let items: Vec<Value> = entries
        .iter()
        .map(|(item, folder)| {
            let mut entry = json!({
                "app": item.app.map(AppId::key),
                "name": item.name,
                "folder": folder,
            });
            match item.kind {
                Kind::Settings(key) => entry["settings"] = json!(key),
                Kind::Project => match plan.home.as_ref().map(|h| item.root.strip_prefix(h)) {
                    Some(Ok(below)) => {
                        let parts: Vec<_> = below.iter().map(|p| p.to_string_lossy()).collect();
                        entry["below_home"] = json!(parts);
                    }
                    _ => entry["path"] = json!(item.root.to_string_lossy()),
                },
            }
            entry
        })
        .collect();
    let list = json!({
        "version": VERSION,
        "created": now,
        "hub": hub,
        "app": app.map(AppId::key),
        "apps": plan.apps.iter().map(|a| a.key()).collect::<Vec<_>>(),
        "items": items,
        // Only to be looked up; the list must stay small enough to be read again.
        "left_out": &left_out[..left_out.len().min(MAX_LEFT_OUT)],
    });
    format!("{list:#}\n")
}

/// Writes the zip file `part` with `sources` and the list that `list` makes, if any, and reads it
/// back.
fn write_zip(
    part: &File,
    sources: &[Source],
    left_out: &mut Vec<String>,
    watch: Watch<'_>,
    list: impl FnOnce(&[String]) -> Option<String>,
) -> Result<(), BackupError> {
    // Everything is written and then read again.
    let all: u64 = sources.iter().filter_map(|s| s.size).sum();
    let mut done = 0;
    let mut step = |n: usize| {
        done += n as u64;
        // Files may have grown meanwhile.
        match watch(done.min(all * 2), all * 2) {
            true => Ok(()),
            false => Err(BackupError::Cancelled),
        }
    };
    let mut zip = ZipWriter::new(BufWriter::new(part));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut count = 0;
    for source in sources {
        step(0)?;
        let Some(size) = source.size else {
            zip.add_directory(&*source.name, options)
                .map_err(zip_error)?;
            count += 1;
            continue;
        };
        let Ok(mut file) = File::open(&source.path) else {
            left_out.push(source.path.display().to_string());
            continue;
        };
        let mut options = options.large_file(size > u64::from(u32::MAX / 2));
        if let Some(time) = file.metadata().ok().and_then(|d| zip_time(&d)) {
            options = options.last_modified_time(time);
        }
        #[cfg(unix)]
        if let Ok(data) = file.metadata() {
            use std::os::unix::fs::PermissionsExt;
            options = options.unix_permissions(data.permissions().mode() & 0o777);
        }
        zip.start_file(&*source.name, options).map_err(zip_error)?;
        if copy(&mut file, &mut zip, &mut step)? {
            count += 1;
        } else {
            zip.abort_file().map_err(zip_error)?;
            left_out.push(source.path.display().to_string());
        }
    }
    if let Some(list) = list(left_out) {
        zip.start_file(LIST, options).map_err(zip_error)?;
        zip.write_all(list.as_bytes())?;
        count += 1;
    }
    let file = zip.finish().map_err(zip_error)?;
    file.into_inner().map_err(|e| e.into_error())?.sync_all()?;

    let zip = ZipArchive::new(BufReader::new(part));
    let mut zip = zip.map_err(|_| BackupError::Damaged)?;
    if zip.len() != count {
        return Err(BackupError::Damaged);
    }
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(zip_error)?;
        // A wrong checksum is an error of the last read.
        if !copy(&mut entry, &mut io::sink(), &mut step)? {
            return Err(BackupError::Damaged);
        }
    }
    Ok(())
}

/// Copies `from` to `to`; `false` if `from` cannot be read to its end.
fn copy(
    from: &mut impl Read,
    to: &mut impl Write,
    step: &mut impl FnMut(usize) -> Result<(), BackupError>,
) -> Result<bool, BackupError> {
    let mut buffer = vec![0; 1 << 16];
    loop {
        match from.read(&mut buffer) {
            Ok(0) => return Ok(true),
            Ok(n) => {
                to.write_all(&buffer[..n])?;
                step(n)?;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Ok(false),
        }
    }
}

/// Creates the new file `path` so that only this user can read it.
fn private_file(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn open_zip(file: &Path) -> Result<ZipArchive<BufReader<File>>, BackupError> {
    ZipArchive::new(BufReader::new(File::open(file)?)).map_err(|_| BackupError::Damaged)
}

fn zip_error(e: zip::result::ZipError) -> BackupError {
    match e {
        zip::result::ZipError::Io(e) => BackupError::Io(e),
        _ => BackupError::Damaged,
    }
}

/// When a file was changed last, as zip files write it.
fn zip_time(data: &fs::Metadata) -> Option<zip::DateTime> {
    let time = data.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let [y, m, d, h, min, s] = date(time.as_secs());
    let small = |n: u64| u8::try_from(n).ok();
    let year = u16::try_from(y).ok()?;
    zip::DateTime::from_date_and_time(
        year,
        small(m)?,
        small(d)?,
        small(h)?,
        small(min)?,
        small(s)?,
    )
    .ok()
}

/// Year, month, day, hour, minute and second (UTC) of `secs` since 1970.
fn date(secs: u64) -> [u64; 6] {
    // After "chrono-Compatible Low-Level Date Algorithms" by Howard Hinnant: years begin in
    // March, so that the leap day is the last one.
    let days = secs / 86_400 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + u64::from(month <= 2);
    let secs = secs % 86_400;
    [year, month, day, secs / 3_600, secs / 60 % 60, secs % 60]
}

/// Seconds since 1970 of a date (UTC).
fn seconds([year, month, day, h, min, s]: [u64; 6]) -> Option<u64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let (era, year) = (year / 400, year % 400);
    let month = if month > 2 { month - 3 } else { month + 9 };
    let day = (153 * month + 2) / 5 + day - 1;
    let day = year * 365 + year / 4 - year / 100 + day;
    let days = era * 146_097 + day;
    Some((days - 719_468) * 86_400 + h * 3_600 + min * 60 + s)
}

/// `secs` since 1970 as part of a file name.
fn stamp(secs: u64) -> String {
    let [y, m, d, h, min, s] = date(secs);
    format!("{y:04}-{m:02}-{d:02}-{h:02}{min:02}{s:02}")
}

/// The time that [`stamp`] wrote.
fn read_stamp(text: &str) -> Option<u64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse().ok();
    let secs = seconds([
        number(0, 4)?,
        number(5, 7)?,
        number(8, 10)?,
        number(11, 13)?,
        number(13, 15)?,
        number(15, 17)?,
    ])?;
    // Only exactly this form, so that no other file is taken for a backup.
    (stamp(secs) == text).then_some(secs)
}

/// A backup in the user's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    /// The zip file.
    pub file: PathBuf,
    /// The only app in it (`None` = everything).
    pub app: Option<AppId>,
    /// When it was made, in seconds since 1970.
    pub created: u64,
    /// Its size in bytes.
    pub size: u64,
}

/// The app and the time in the file name of a backup, without its ending.
fn read_name(name: &str) -> Option<(Option<AppId>, u64)> {
    let name = name.strip_prefix(PREFIX)?;
    let one = catalog().iter().find_map(|app| {
        let time = name.strip_prefix(app.id.key())?.strip_prefix('-')?;
        Some((Some(app.id), time))
    });
    let (app, time) = one.unwrap_or((None, name));
    Some((app, read_stamp(time)?))
}

/// The backups in `dir`, newest first.
pub fn list(dir: &Path) -> Vec<Backup> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut found: Vec<_> = entries
        .filter_map(|entry| {
            let name = entry.file_name();
            let (app, created) = read_name(name.to_str()?.strip_suffix(".zip")?)?;
            let data = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            Some(Backup {
                file: entry.path(),
                app,
                created,
                size: data.len(),
            })
        })
        .collect();
    found.sort_by(|a, b| b.created.cmp(&a.created).then(a.file.cmp(&b.file)));
    found
}

/// Deletes the oldest backups of the same kind as `app` in `dir`, so that `keep` stay. `new`, the
/// one just made, always stays: with a wrong clock it may look like the oldest.
pub fn remove_old(dir: &Path, app: Option<AppId>, keep: usize, new: &Path) -> io::Result<()> {
    let old = list(dir).into_iter();
    let old = old.filter(|b| b.app == app && b.file != new);
    old.skip(keep.saturating_sub(1))
        .try_for_each(|b| fs::remove_file(b.file))
}

/// A part of a backup that can be brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The app it belongs to (`None` = a folder the user chose).
    pub app: Option<AppId>,
    /// What it is.
    pub kind: Kind,
    /// Its name for people.
    pub name: String,
    /// Its folder in the zip file; no two parts have the same.
    pub folder: String,
    /// Where it was: below the home folder, or anywhere.
    place: Origin,
}

/// Where a project was.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Origin {
    BelowHome(Vec<String>),
    Path(PathBuf),
}

/// What is in a backup.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contents {
    /// What can be brought back.
    pub parts: Vec<Part>,
    /// The apps that were installed.
    pub apps: Vec<AppId>,
}

/// What is in the backup `file`. The hub's own settings are left out: they are only there to be
/// looked up.
pub fn contents(file: &Path) -> Result<Contents, BackupError> {
    let mut zip = open_zip(file)?;
    let mut text = String::new();
    zip.by_name(LIST)
        .map_err(zip_error)?
        .take(MAX_LIST)
        .read_to_string(&mut text)
        .map_err(|_| BackupError::Damaged)?;
    let list: Value = serde_json::from_str(&text).map_err(|_| BackupError::Damaged)?;
    match list["version"].as_u64() {
        Some(VERSION) => {}
        Some(v) if v > VERSION => return Err(BackupError::Newer),
        _ => return Err(BackupError::Damaged),
    }
    let items = list["items"].as_array().ok_or(BackupError::Damaged)?;
    let parts: Vec<_> = items.iter().filter_map(read_part).collect();
    let named = list["apps"].as_array();
    let had = |app: AppId| match named {
        Some(named) => named.iter().any(|key| key == app.key()),
        // Only one app was backed up.
        None => parts.iter().any(|p| p.app == Some(app)),
    };
    let apps = catalog().iter().map(|a| a.id).filter(|id| had(*id));
    Ok(Contents {
        apps: apps.collect(),
        parts,
    })
}

/// An entry of the list; `None` if this hub cannot bring it back.
fn read_part(entry: &Value) -> Option<Part> {
    let text = |key: &str| entry[key].as_str().map(str::to_owned);
    let app = match text("app") {
        Some(key) => Some(catalog().iter().find(|a| a.id.key() == key)?.id),
        None => None,
    };
    let kind = match text("settings") {
        Some(key) => {
            let place = PLACES.iter().find(|p| Some(p.app) == app && p.key == key)?;
            Kind::Settings(place.key)
        }
        None => Kind::Project,
    };
    let place = match entry["below_home"].as_array() {
        Some(parts) => Origin::BelowHome(
            parts
                .iter()
                .map(|p| p.as_str().map(str::to_owned))
                .collect::<Option<_>>()?,
        ),
        None => Origin::Path(text("path").unwrap_or_default().into()),
    };
    Some(Part {
        app,
        kind,
        name: text("name")?,
        folder: text("folder")?,
        place,
    })
}

/// Brings `part` of the backup `file` back and returns the folder it is in now. Files that are
/// there already stay: a project then goes into a new folder beside them, and settings are moved
/// into a folder "before restore …" first. The app must be closed. `free` says how much space is
/// free for a folder (`None` = unknown); nothing is changed if the files do not fit.
pub fn restore(
    file: &Path,
    part: &Part,
    dirs: &UserDirs,
    now: u64,
    free: &dyn Fn(&Path) -> Option<u64>,
    watch: Watch<'_>,
) -> Result<PathBuf, BackupError> {
    let mut zip = open_zip(file)?;
    let start = format!("{}/", part.folder);
    let mut names: Vec<OsString> = Vec::new();
    // A folder with sounds can hold very many.
    let mut known = HashSet::new();
    for name in zip.file_names() {
        let name = name.map_err(zip_error)?;
        let below = name.strip_prefix(&start).unwrap_or_default();
        let first = below.split('/').next().unwrap_or_default();
        // There it leads into a folder that may be one of programs. No backup of the hub has it.
        if cfg!(windows) && first.contains('\\') {
            return Err(BackupError::Damaged);
        }
        if !first.is_empty() && known.insert(first.to_owned()) {
            names.push(first.into());
        }
    }
    let (target, aside) = match part.kind {
        Kind::Settings(key) => {
            let place = PLACES
                .iter()
                .find(|p| Some(p.app) == part.app && p.key == key);
            let dir = place
                .and_then(|p| p.dir(dirs))
                .ok_or_else(|| io::Error::other("this app keeps no settings on this system"))?;
            // A backup made by this hub does not hold them.
            let skip = place.map_or(&[][..], |p| p.skip);
            names.retain(|n| {
                let same = |s: &&str| n.to_string_lossy().eq_ignore_ascii_case(s);
                !skip.iter().any(same)
            });
            // A new folder each time: what is kept in an older one is never replaced.
            let aside = dir.join(format!("{ASIDE}{}", stamp(now)));
            (dir, Some(free_place(aside, &names)))
        }
        Kind::Project => (free_place(project_place(part, dirs, &names)?, &names), None),
    };
    let (entries, total) = entries_below(&mut zip, &start)?;
    let unpacked = target.join(UNPACKED);
    // What an interrupted try left behind takes space too.
    remove_dir(&unpacked)?;
    if free(&target).is_some_and(|free| free < total) {
        return Err(BackupError::NoSpace);
    }
    fs::create_dir_all(&target)?;
    fs::create_dir(&unpacked)?;
    let done = unpack(&mut zip, &start, &entries, total, &unpacked, watch)
        .and_then(|()| Ok(put_in_place(&unpacked, &target, &names, aside.as_deref())?));
    // What is left of it is removed by the next try.
    let _ = remove_dir(&unpacked);
    done.map(|()| target)
}

/// Removes the folder `dir` if it is there.
fn remove_dir(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Folders of PowerShell in "Documents": a script in them runs whenever it starts.
const POWERSHELL: [&str; 2] = ["powershell", "windowspowershell"];

/// Folders of the system and of programs; projects are never brought back into them, nor into
/// those of [`POWERSHELL`].
const NOT_FOR_PROJECTS: [&str; 6] = [
    "appdata",
    "programdata",
    "program files",
    "program files (x86)",
    "windows",
    // Linux finds programs in the one of the home folder first.
    "bin",
];

/// Whether `name` is the name of one folder that may lead to a project. Windows ignores the case
/// as well as dots and spaces at the end, and knows short names with `~`.
fn is_plain(name: &str) -> bool {
    let lower = name.to_lowercase();
    let mut parts = Path::new(name).components();
    let one = matches!(parts.next(), Some(Component::Normal(_))) && parts.next().is_none();
    one && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && !name.contains(['\\', ':', '~'])
        && !NOT_FOR_PROJECTS.contains(&lower.as_str())
        && !POWERSHELL.contains(&lower.as_str())
}

/// Whether `path` lies in `dir`, whatever the case.
fn lies_in(path: &Path, dir: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    lower(path).starts_with(lower(dir))
}

/// Where a project with `names` in it was, if a project may be there; otherwise a folder
/// "Restored" in the home folder. The list in a backup is not trusted: nothing goes into hidden
/// folders or those of programs.
fn project_place(part: &Part, dirs: &UserDirs, names: &[OsString]) -> Result<PathBuf, BackupError> {
    let home = dirs
        .home
        .as_ref()
        .ok_or_else(|| io::Error::other("the home folder is unknown"))?;
    let place = match &part.place {
        Origin::BelowHome(parts) if !parts.is_empty() && parts.iter().all(|p| is_plain(p)) => {
            Some(parts.iter().fold(home.clone(), |dir, p| dir.join(p)))
        }
        // A folder on another drive, if the drive is there.
        Origin::Path(path) => {
            let inside = path.components().filter_map(|c| match c {
                Component::Normal(name) => Some(name.to_str()),
                Component::ParentDir | Component::CurDir => Some(None),
                _ => None,
            });
            // Neither a network folder nor another way to write a path.
            let odd = path.components().any(|c| match c {
                Component::Prefix(prefix) => !matches!(prefix.kind(), Prefix::Disk(_)),
                _ => false,
            });
            let safe = path.is_absolute()
                && !odd
                && inside.into_iter().all(|n| n.is_some_and(is_plain))
                && !lies_in(path, home);
            (safe && path.parent().is_some_and(Path::is_dir)).then(|| path.clone())
        }
        Origin::BelowHome(_) => None,
    };
    let name = part.folder.rsplit('/').next().filter(|n| is_plain(n));
    let restored = || home.join("Restored").join(name.unwrap_or("Project"));
    let script = |n: &OsString| {
        let name = n.to_string_lossy().to_lowercase();
        // Windows also knows a folder as "name::$INDEX_ALLOCATION".
        let name = name.split(':').next().unwrap_or_default();
        POWERSHELL.contains(&name.trim_end_matches(['.', ' ']))
    };
    let place = place.filter(|p| leads_to_plain(p, home) && !names.iter().any(script));
    let place = place.unwrap_or_else(restored);
    if !leads_to_plain(&place, home) {
        return Err(io::Error::other("the folder \"Restored\" is a link to another folder").into());
    }
    Ok(place)
}

/// Whether the folder around `place` is one for projects even if links lead there, such as
/// `Music` on another drive.
fn leads_to_plain(place: &Path, home: &Path) -> bool {
    let there = place.ancestors().skip(1).find(|dir| dir.exists());
    let Some(Ok(real)) = there.map(fs::canonicalize) else {
        return false;
    };
    let real_home = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    let below = real.strip_prefix(&real_home).unwrap_or(&real);
    below.components().all(|c| match c {
        Component::Normal(name) => name.to_str().is_some_and(is_plain),
        // Also a network folder: only the user can have given it a drive letter or a link.
        _ => true,
    })
}

/// `place` if none of `names` is in it, or a new folder beside it. Never a link: what it leads
/// to is not the folder that was backed up.
fn free_place(place: PathBuf, names: &[OsString]) -> PathBuf {
    let free = |dir: &Path| {
        // A link to a folder is no folder here.
        fs::symlink_metadata(dir).map_or(true, |data| {
            data.is_dir()
                && names
                    .iter()
                    .all(|n| fs::symlink_metadata(dir.join(n)).is_err())
        })
    };
    if free(&place) {
        return place;
    }
    let name = place.file_name().unwrap_or_default().to_string_lossy();
    let beside = (1..).map(|n| match n {
        1 => place.with_file_name(format!("{name} (restored)")),
        n => place.with_file_name(format!("{name} (restored {n})")),
    });
    let mut beside = beside.filter(|dir| free(dir));
    beside.next().unwrap_or_else(|| place.clone())
}

/// The entries below `start` in `zip`, and how many bytes they say they unpack to.
fn entries_below(
    zip: &mut ZipArchive<BufReader<File>>,
    start: &str,
) -> Result<(Vec<usize>, u64), BackupError> {
    let mut entries = Vec::new();
    let mut total = 0_u64;
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(zip_error)?;
        let name = entry.name().map_err(zip_error)?;
        if name.starts_with(start) && name != start {
            entries.push(i);
            total = total
                .checked_add(entry.size())
                .ok_or(BackupError::Damaged)?;
        }
    }
    Ok((entries, total))
}

/// Unpacks `entries` of `zip`, which lie below `start`, into the folder `to`; stops once they
/// hold more than `total` bytes.
fn unpack(
    zip: &mut ZipArchive<BufReader<File>>,
    start: &str,
    entries: &[usize],
    total: u64,
    to: &Path,
    watch: Watch<'_>,
) -> Result<(), BackupError> {
    let mut done = 0;
    for &i in entries {
        let mut entry = zip.by_index(i).map_err(zip_error)?;
        // `None` for names that lead out of the folder.
        let name = entry.enclosed_name().ok_or(BackupError::Damaged)?;
        let below = name.strip_prefix(start).map_err(|_| BackupError::Damaged)?;
        if entry.is_symlink() {
            return Err(BackupError::Damaged);
        }
        let path = to.join(below);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create_new(&path)?;
        let whole = copy(&mut entry, &mut file, &mut |n| {
            done += n as u64;
            match watch(done.min(total), total) {
                _ if done > total => Err(BackupError::Damaged),
                true => Ok(()),
                false => Err(BackupError::Cancelled),
            }
        })?;
        if !whole {
            return Err(BackupError::Damaged);
        }
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            // The user can always read and write it; no special rights.
            let mode = fs::Permissions::from_mode(mode & 0o777 | 0o600);
            file.set_permissions(mode)?;
        }
        let time = entry.last_modified().and_then(|t| {
            let day = [t.year().into(), t.month().into(), t.day().into()];
            let hour = [t.hour().into(), t.minute().into(), t.second().into()];
            seconds([day[0], day[1], day[2], hour[0], hour[1], hour[2]])
        });
        if let Some(time) = time {
            // Only the date shown for the file is wrong without it.
            let _ = file.set_modified(UNIX_EPOCH + Duration::from_secs(time));
        }
    }
    Ok(())
}

/// Moves `names` from `from` into `to`. What is there already is moved into `aside` first; all of
/// it is undone if anything fails.
fn put_in_place(
    from: &Path,
    to: &Path,
    names: &[OsString],
    aside: Option<&Path>,
) -> io::Result<()> {
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut go = |old: PathBuf, new: PathBuf| {
        fs::rename(&old, &new)?;
        moved.push((old, new));
        Ok::<_, io::Error>(())
    };
    let mut all = || {
        for name in names {
            let place = to.join(name);
            if fs::symlink_metadata(&place).is_ok() {
                let aside = aside.ok_or(io::ErrorKind::AlreadyExists)?;
                fs::create_dir_all(aside)?;
                go(place.clone(), aside.join(name))?;
            }
            go(from.join(name), place)?;
        }
        Ok::<_, io::Error>(())
    };
    let result = all();
    if result.is_err() {
        for (old, new) in moved.iter().rev() {
            // Nothing better can be done; the files are still in one of the two places.
            let _ = fs::rename(new, old);
        }
    }
    result
}

#[cfg(test)]
mod tests;
