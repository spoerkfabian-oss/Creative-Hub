//! Attacks on the hub with made-up backups and update archives, the same ones at every run. What
//! they must never do: crash the hub, touch files that were there, or put anything where
//! programs start by themselves.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use hub_core::backup::{contents, restore, UserDirs};
use hub_core::catalog::Platform;
use hub_core::package::unpack;
use hub_core::swap::{recover, replace_files};
use serde_json::{json, Value};
use zip::write::SimpleFileOptions;

/// 2026-12-27 15:30:12.
const NOW: u64 = 1_798_385_412;

/// Names that mean something to Windows or Linux.
const NAMES: [&str; 30] = [
    "..",
    ".",
    "",
    "a",
    "b",
    "Documents",
    "PowerShell",
    "powershell.",
    "WindowsPowerShell ",
    "PowerShell::$INDEX_ALLOCATION",
    "PowerShell\\profile.ps1",
    "a\\..\\PowerShell",
    "..\\..\\outside",
    "AppData",
    "APPDAT~1",
    "AppData\\Roaming",
    "C:",
    "C:\\outside",
    "\\\\?\\C:\\outside",
    "\\outside",
    "CON",
    "nul.txt",
    "a:b",
    "bin",
    ".bashrc",
    ".config",
    "To settings",
    "To outside",
    "ä",
    "%TEMP%",
];

/// Numbers that look random but are the same at every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap() % limit
    }

    fn name(&mut self) -> &'static str {
        NAMES[self.below(NAMES.len())]
    }

    /// Up to four names after each other.
    fn names(&mut self) -> Vec<&'static str> {
        (0..=self.below(4)).map(|_| self.name()).collect()
    }
}

fn write(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A link to a folder; on Windows a junction, which needs no administrator.
fn link(to: &Path, at: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
    #[cfg(windows)]
    {
        let mut run = std::process::Command::new("cmd");
        run.args(["/c", "mklink", "/J"]).arg(at).arg(to);
        let done = run.output().unwrap();
        assert!(done.status.success(), "{to:?} {at:?} {done:?}");
    }
}

/// Everything below `root`, without following links.
fn everything(root: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut open = vec![root.to_path_buf()];
    while let Some(dir) = open.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let data = fs::symlink_metadata(&path).unwrap();
            if data.is_dir() {
                open.push(path.clone());
            }
            let text = data.is_file().then(|| fs::read(&path).unwrap());
            found.insert(path.strip_prefix(root).unwrap().to_path_buf(), text);
        }
    }
    found
}

/// A zip file with these entries.
fn zip_file(path: &Path, files: &[(String, String)]) {
    let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
    for (name, text) in files {
        // The writer itself refuses a name that is there twice.
        if zip
            .start_file(name.as_str(), SimpleFileOptions::default())
            .is_ok()
        {
            zip.write_all(text.as_bytes()).unwrap();
        }
    }
    zip.finish().unwrap();
}

/// A home folder in `root` with files in all the places that are worth an attack.
fn home(root: &Path) -> UserDirs {
    let home = root.join("anna");
    let platform = Platform::current();
    let mut dirs = UserDirs::none(platform);
    let config = match platform {
        Platform::Windows => home.join("AppData").join("Roaming"),
        Platform::Linux => home.join(".config"),
    };
    write(config.join("own.txt"), "own");
    write(home.join("Documents/PowerShell/own.txt"), "own");
    write(home.join("bin/own"), "own");
    write(root.join("outside/own.txt"), "own");
    link(&config, &home.join("To settings"));
    link(&root.join("outside"), &home.join("To outside"));
    dirs.home = Some(home);
    dirs.config = Some(config);
    dirs
}

/// Whether programs start by themselves from `path`, or it is nothing of the user's home folder.
fn is_dangerous(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let below = text.strip_prefix("anna/");
    below.is_none_or(|below| {
        below.starts_with('.')
            || below.starts_with("appdata")
            || below.starts_with("bin/")
            || below.starts_with("documents/powershell")
            || below.starts_with("documents/windowspowershell")
    })
}

/// Brings back every part of a backup with `items` and `files`; returns how many came back, and
/// the harm done: what was there and is changed, and what is new and dangerous.
fn attack(items: &Value, files: &[(String, String)]) -> (usize, Vec<PathBuf>) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("root");
    let dirs = home(&root);
    let list = json!({ "version": 1, "items": items, "apps": [] }).to_string();
    let mut all = vec![("backup.json".to_owned(), list)];
    all.extend_from_slice(files);
    let file = tmp.path().join("b.zip");
    zip_file(&file, &all);
    let before = everything(&root);
    let parts = contents(&file).map(|c| c.parts).unwrap_or_default();
    let back = parts
        .iter()
        .filter(|part| restore(&file, part, &dirs, NOW, &|_| None, &|_, _| true).is_ok())
        .count();
    let after = everything(&root);
    let changed = before
        .iter()
        .filter(|(p, text)| after.get(*p) != Some(text));
    let new = after.keys().filter(|p| !before.contains_key(*p));
    let harm = changed
        .map(|(p, _)| p)
        .chain(new.filter(|p| is_dangerous(p)));
    (back, harm.cloned().collect())
}

fn file(name: String) -> (String, String) {
    (name, "attack".to_owned())
}

#[test]
fn scripts_never_get_into_the_folder_of_powershell() {
    let mut harm = Vec::new();
    for name in [
        "PowerShell/profile.ps1",
        "powershell./profile.ps1",
        "PowerShell /profile.ps1",
        "PowerShell\\profile.ps1",
        "a\\..\\PowerShell\\profile.ps1",
        "PowerShell::$INDEX_ALLOCATION/profile.ps1",
        "a/../PowerShell/profile.ps1",
        "./PowerShell/profile.ps1",
    ] {
        let folder = "projects/folders/x";
        let item = json!([{ "app": null, "name": "x", "folder": folder,
            "below_home": ["Documents"] }]);
        let (_, done) = attack(&item, &[file(format!("{folder}/{name}"))]);
        harm.extend(done.into_iter().map(|path| (name, path)));
    }
    assert!(harm.is_empty(), "{harm:#?}");
}

#[test]
fn made_up_backups_do_no_harm() {
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let mut back = 0;
    for _ in 0..400 {
        let folder = "projects/folders/x";
        let place = dice.names();
        let item = json!([{ "app": null, "name": dice.name(), "folder": folder,
            "below_home": place }]);
        let files: Vec<_> = (0..=dice.below(3))
            .map(|_| file(format!("{folder}/{}", dice.names().join("/"))))
            .collect();
        let (parts, harm) = attack(&item, &files);
        assert!(harm.is_empty(), "{harm:?} {item} {files:?}");
        back += parts;
    }
    // Otherwise the attacks would all fail for a reason of their own.
    assert!(back > 20, "only {back} were brought back");
}

#[test]
fn made_up_updates_do_no_harm() {
    let mut dice = Dice(0xD1B5_4A32_D192_ED03);
    let (mut replaced, mut refused) = (0, 0);
    for _ in 0..400 {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("root");
        let app = root.join("app");
        write(app.join("app"), "old");
        write(app.join("b"), "old");
        write(root.join("outside/own.txt"), "own");
        link(&root.join("outside"), &app.join("To outside"));
        let mut files = vec![file("app".to_owned())];
        for _ in 0..=dice.below(2) {
            files.push(file(dice.names().join("/")));
        }
        let archive = tmp.path().join("a.zip");
        zip_file(&archive, &files);
        let before = everything(&root);
        let done = match unpack(&archive, &tmp.path().join("new"), "app") {
            Ok(new) => replace_files(&new, &app, "app").is_ok(),
            Err(_) => false,
        };
        recover(&app).unwrap();
        let after = everything(&root);
        for (path, text) in &before {
            // A refused update changes nothing, another one only files of the app.
            if !done || path.starts_with("outside") {
                assert_eq!(after.get(path), Some(text), "{path:?} {files:?}");
            }
        }
        for (path, text) in &after {
            let new = text.is_some() && !before.contains_key(path);
            assert!(
                !new || done && path.starts_with("app"),
                "{path:?} {files:?}"
            );
        }
        if done {
            replaced += 1;
        } else {
            refused += 1;
        }
    }
    assert!(replaced > 20 && refused > 20, "{replaced}, {refused}");
}

/// Another program keeps a file open, as virus scanners do.
#[cfg(windows)]
#[test]
fn an_update_beside_an_open_file_changes_all_or_nothing() {
    use std::os::windows::fs::OpenOptionsExt;
    for held in ["app", "b", "sub/c"] {
        let tmp = tempfile::tempdir().unwrap();
        let (app, new) = (tmp.path().join("app"), tmp.path().join("new"));
        for name in ["app", "b", "sub/c"] {
            write(app.join(name), "old");
            write(new.join(name), "new");
        }
        let mut options = File::options();
        let open = options.read(true).share_mode(1).open(app.join(held));
        replace_files(&new, &app, "app").unwrap_err();
        drop(open.unwrap());
        recover(&app).unwrap();
        for name in ["app", "b", "sub/c"] {
            assert_eq!(fs::read_to_string(app.join(name)).unwrap(), "old", "{held}");
        }
        replace_files(&new, &app, "app").unwrap();
        assert_eq!(fs::read_to_string(app.join(held)).unwrap(), "new");
    }
}
