//! Replaces the files of a portable install, all of them or none.
//!
//! The new files are first copied into a staging folder inside the install folder, so that
//! the exchange itself only renames files on one drive. Every replaced file is kept until
//! the exchange is complete; [`recover`] puts them back if the hub was stopped midway.

use std::io;
use std::path::{Path, PathBuf};

/// The staging folder inside the install folder.
const STAGE: &str = ".creative-hub-update";

/// The files below `dir`, relative to it.
fn files_in(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut open = vec![PathBuf::new()];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(dir.join(&folder))? {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                open.push(path);
            } else {
                files.push(path);
            }
        }
    }
    Ok(files)
}

/// Creates the folder that will hold `file`.
fn make_parent(file: &Path) -> io::Result<()> {
    match file.parent() {
        Some(parent) => std::fs::create_dir_all(parent),
        None => Ok(()),
    }
}

/// Puts every file of `new` into `dir`, replacing files of the same name. Other files in
/// `dir` stay. On an error everything is as before.
pub fn replace_files(new: &Path, dir: &Path) -> io::Result<()> {
    recover(dir)?;
    let stage = dir.join(STAGE);
    let result = exchange(new, dir, &stage);
    if result.is_err() {
        recover(dir)?;
    }
    result
}

/// The exchange of [`replace_files`]; an error leaves the work to [`recover`].
fn exchange(new: &Path, dir: &Path, stage: &Path) -> io::Result<()> {
    let files = files_in(new)?;
    let (staged, old) = (stage.join("new"), stage.join("old"));
    for file in &files {
        let to = staged.join(file);
        make_parent(&to)?;
        std::fs::copy(new.join(file), to)?;
    }
    std::fs::create_dir_all(&old)?;
    for file in &files {
        let place = dir.join(file);
        if place.symlink_metadata().is_ok() {
            let kept = old.join(file);
            make_parent(&kept)?;
            std::fs::rename(&place, kept)?;
        }
        make_parent(&place)?;
        std::fs::rename(staged.join(file), &place)?;
    }
    // From here on the new files count: without `old`, `recover` only cleans up.
    std::fs::rename(&old, stage.join("done"))?;
    // Leftovers are removed by the next `recover` if this fails.
    let _ = std::fs::remove_dir_all(stage);
    Ok(())
}

/// Puts back the files of an exchange that was stopped midway and removes its leftovers.
pub fn recover(dir: &Path) -> io::Result<()> {
    let stage = dir.join(STAGE);
    if !stage.is_dir() {
        return Ok(());
    }
    let old = stage.join("old");
    if old.is_dir() {
        for file in files_in(&old)? {
            std::fs::rename(old.join(&file), dir.join(&file))?;
        }
    }
    std::fs::remove_dir_all(stage)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn put(file: PathBuf, content: &str) {
        make_parent(&file).unwrap();
        fs::write(file, content).unwrap();
    }

    fn read(file: PathBuf) -> String {
        fs::read_to_string(file).unwrap()
    }

    #[test]
    fn files_are_replaced_and_others_stay() {
        let tmp = tempfile::tempdir().unwrap();
        let (new, dir) = (tmp.path().join("new"), tmp.path().join("app"));
        put(new.join("App.exe"), "2");
        put(new.join("data/sub/a"), "2");
        put(dir.join("App.exe"), "1");
        put(dir.join("my song.musiton"), "mine");
        replace_files(&new, &dir).unwrap();
        assert_eq!(read(dir.join("App.exe")), "2");
        assert_eq!(read(dir.join("data/sub/a")), "2");
        assert_eq!(read(dir.join("my song.musiton")), "mine");
        assert!(!dir.join(STAGE).exists());
    }

    #[test]
    fn a_failure_midway_puts_everything_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (new, dir) = (tmp.path().join("new"), tmp.path().join("app"));
        for name in ["a", "b", "c/x"] {
            put(new.join(name), "2");
        }
        put(dir.join("a"), "1");
        put(dir.join("b"), "1");
        // A file where the update needs a folder.
        put(dir.join("c"), "1");
        assert!(replace_files(&new, &dir).is_err());
        for name in ["a", "b", "c"] {
            assert_eq!(read(dir.join(name)), "1", "{name}");
        }
        assert!(!dir.join(STAGE).exists());
    }

    #[test]
    fn a_stopped_exchange_is_undone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        put(dir.join("a"), "2");
        put(dir.join(STAGE).join("old/a"), "1");
        put(dir.join(STAGE).join("new/b"), "2");
        recover(dir).unwrap();
        assert_eq!(read(dir.join("a")), "1");
        assert!(!dir.join("b").exists());
        assert!(!dir.join(STAGE).exists());
    }

    #[test]
    fn a_finished_exchange_is_only_cleaned_up() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        put(dir.join("a"), "2");
        put(dir.join(STAGE).join("done/a"), "1");
        recover(dir).unwrap();
        assert_eq!(read(dir.join("a")), "2");
        assert!(!dir.join(STAGE).exists());
        recover(dir).unwrap();
    }
}
