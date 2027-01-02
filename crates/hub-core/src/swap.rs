//! Replaces the files of a portable install, all of them or none.
//!
//! The new files are first copied into a staging folder inside the install folder, so that
//! the exchange itself only renames files on one drive. Every replaced file is kept until
//! the exchange is complete; [`recover`] puts them back if the hub was stopped midway.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// The staging folder inside the install folder.
pub(crate) const STAGE: &str = ".creative-hub-update";

/// The file in the staging folder that says that all new files are in place.
const FINISHED: &str = "finished";

/// Why files were not replaced.
#[derive(Debug, thiserror::Error)]
pub enum SwapError {
    /// Everything is as before.
    #[error("the files could not be replaced, the old ones stay: {0}")]
    Undone(io::Error),
    /// Old and new files are mixed until [`recover`] succeeds.
    #[error("the update was interrupted; press Refresh to restore the old version: {0}")]
    Mixed(io::Error),
}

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

/// An error if a folder between `dir` and its `file` is a link (or a Windows junction): the
/// files behind it lie outside the install folder.
fn refuse_links(dir: &Path, file: &Path) -> io::Result<()> {
    for folder in file.ancestors().skip(1) {
        // `dir` itself, the last one, may be a link: the user chose it.
        if !folder.as_os_str().is_empty() && dir.join(folder).is_symlink() {
            return Err(is_link(folder));
        }
    }
    Ok(())
}

fn is_link(folder: &Path) -> io::Error {
    io::Error::other(format!("{} is a link to another folder", folder.display()))
}

/// Puts every file of `new` into `dir`, replacing files of the same name. Other files in
/// `dir` stay. `program` is exchanged last, so that until then the old program still starts.
pub fn replace_files(new: &Path, dir: &Path, program: &str) -> Result<(), SwapError> {
    recover(dir).map_err(SwapError::Mixed)?;
    exchange(new, dir, &dir.join(STAGE), Path::new(program)).map_err(|e| match recover(dir) {
        Ok(()) => SwapError::Undone(e),
        Err(e) => SwapError::Mixed(e),
    })
}

/// The exchange of [`replace_files`]; an error leaves the work to [`recover`].
fn exchange(new: &Path, dir: &Path, stage: &Path, program: &Path) -> io::Result<()> {
    let mut files = files_in(new)?;
    files.sort_by_key(|f| f == program);
    let (staged, old, added) = (stage.join("new"), stage.join("old"), stage.join("added"));
    for file in &files {
        refuse_links(dir, file)?;
        let to = staged.join(file);
        make_parent(&to)?;
        std::fs::copy(new.join(file), &to)?;
        // The old files go as soon as the new ones are in place: a power cut must not leave them
        // empty.
        File::options().write(true).open(&to)?.sync_all()?;
        match dir.join(file).symlink_metadata() {
            Ok(meta) if meta.is_dir() => {
                return Err(io::Error::other(format!("{} is a folder", file.display())))
            }
            Ok(_) => {}
            // An empty file of the same name marks what `recover` has to remove.
            Err(_) => {
                let mark = added.join(file);
                make_parent(&mark)?;
                std::fs::write(mark, b"")?;
            }
        }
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
    // From here on `recover` only cleans up. It does so later if this fails: Windows does not
    // delete a program that still runs.
    std::fs::write(stage.join(FINISHED), b"")?;
    let _ = clean_up(stage);
    Ok(())
}

/// Removes the staging folder, the mark [`FINISHED`] last: without it, what is left would look
/// like an exchange that was stopped midway.
fn clean_up(stage: &Path) -> io::Result<()> {
    for part in ["new", "added", "old"] {
        match std::fs::remove_dir_all(stage.join(part)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    std::fs::remove_dir_all(stage)
}

/// Puts back the files of an exchange that was stopped midway and removes its leftovers.
pub fn recover(dir: &Path) -> io::Result<()> {
    let stage = dir.join(STAGE);
    let (old, added) = (stage.join("old"), stage.join("added"));
    // The hub makes no links there; the files behind one are not its own.
    for folder in [&stage, &old, &added] {
        if folder.is_symlink() {
            return Err(is_link(folder));
        }
    }
    if !stage.is_dir() {
        return Ok(());
    }
    if stage.join(FINISHED).is_file() {
        return clean_up(&stage);
    }
    // Without `old` no file was moved yet.
    if old.is_dir() {
        let new = match added.is_dir() {
            true => files_in(&added)?,
            false => Vec::new(),
        };
        let kept = files_in(&old)?;
        // All of them first, so that nothing is changed if one is refused.
        for file in new.iter().chain(&kept) {
            refuse_links(dir, file)?;
        }
        for file in new {
            // Left behind, a new `build.txt` would make the old program look updated.
            let file = dir.join(file);
            if file.symlink_metadata().is_ok() {
                std::fs::remove_file(file)?;
            }
        }
        for file in kept {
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
        replace_files(&new, &dir, "App.exe").unwrap();
        assert_eq!(read(dir.join("App.exe")), "2");
        assert_eq!(read(dir.join("data/sub/a")), "2");
        assert_eq!(read(dir.join("my song.musiton")), "mine");
        assert!(!dir.join(STAGE).exists());
    }

    #[test]
    fn a_failure_midway_puts_everything_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (new, dir) = (tmp.path().join("new"), tmp.path().join("app"));
        for name in ["a", "b", "build.txt", "c/x"] {
            put(new.join(name), "2");
        }
        put(dir.join("a"), "1");
        put(dir.join("b"), "1");
        // A file where the update needs a folder.
        put(dir.join("c"), "1");
        assert!(matches!(
            replace_files(&new, &dir, "App.exe"),
            Err(SwapError::Undone(_))
        ));
        assert!(!dir.join("build.txt").exists());
        for name in ["a", "b", "c"] {
            assert_eq!(read(dir.join(name)), "1", "{name}");
        }
        assert!(!dir.join(STAGE).exists());
    }

    #[cfg(unix)]
    #[test]
    fn files_behind_a_linked_folder_are_not_touched() {
        let tmp = tempfile::tempdir().unwrap();
        let (new, dir) = (tmp.path().join("new"), tmp.path().join("app"));
        let outside = tmp.path().join("outside");
        put(new.join("App.exe"), "2");
        put(new.join("data/sub/a"), "2");
        put(dir.join("App.exe"), "1");
        put(outside.join("sub/a"), "mine");
        std::os::unix::fs::symlink(&outside, dir.join("data")).unwrap();
        assert!(matches!(
            replace_files(&new, &dir, "App.exe"),
            Err(SwapError::Undone(_))
        ));
        assert_eq!(read(outside.join("sub/a")), "mine");
        assert_eq!(read(dir.join("App.exe")), "1");
        assert!(!dir.join(STAGE).exists());
    }

    #[cfg(unix)]
    #[test]
    fn going_back_does_not_touch_files_behind_links() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let (dir, outside) = (tmp.path().join("app"), tmp.path().join("outside"));
        let stage = dir.join(STAGE);
        put(dir.join("a"), "2");
        put(stage.join("old/a"), "1");
        put(stage.join("old/data/b"), "1");
        put(stage.join("added/data/c"), "");
        put(outside.join("b"), "mine");
        put(outside.join("c"), "mine");
        symlink(&outside, dir.join("data")).unwrap();
        assert!(recover(&dir).is_err());
        assert_eq!(read(dir.join("a")), "2", "nothing is changed");
        // Without the link it goes on.
        fs::remove_file(dir.join("data")).unwrap();
        fs::create_dir(dir.join("data")).unwrap();
        recover(&dir).unwrap();
        assert_eq!(read(dir.join("a")), "1");
        assert_eq!(read(dir.join("data/b")), "1");

        // The staging folder itself, or a folder in it.
        put(outside.join("old/a"), "other");
        symlink(&outside, &stage).unwrap();
        assert!(recover(&dir).is_err());
        fs::remove_file(&stage).unwrap();
        fs::create_dir(&stage).unwrap();
        symlink(outside.join("old"), stage.join("old")).unwrap();
        assert!(recover(&dir).is_err());
        assert_eq!(read(dir.join("a")), "1");
        for file in ["b", "c"] {
            assert_eq!(read(outside.join(file)), "mine");
        }
        assert_eq!(read(outside.join("old/a")), "other");
    }

    #[test]
    fn the_program_goes_last() {
        let tmp = tempfile::tempdir().unwrap();
        let (new, dir) = (tmp.path().join("new"), tmp.path().join("app"));
        for name in ["App.exe", "a", "z/x"] {
            put(new.join(name), "2");
        }
        put(dir.join("App.exe"), "1");
        // A file where the update needs a folder: the exchange fails at `z/x`.
        put(dir.join("z"), "1");
        let stage = dir.join(STAGE);
        assert!(exchange(&new, &dir, &stage, Path::new("App.exe")).is_err());
        assert_eq!(read(dir.join("App.exe")), "1");
        assert!(stage.join("new/App.exe").exists());
    }

    #[test]
    fn a_vanished_new_program_brings_the_old_one_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("app");
        put(dir.join(STAGE).join("old/App.exe"), "1");
        std::fs::create_dir_all(dir.join(STAGE).join("new")).unwrap();
        recover(&dir).unwrap();
        assert_eq!(read(dir.join("App.exe")), "1");
    }

    #[test]
    fn an_interrupted_rollback_goes_on() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("app");
        put(dir.join("App.exe"), "1");
        put(dir.join("z.dll"), "2");
        put(dir.join(STAGE).join("old/z.dll"), "1");
        std::fs::create_dir_all(dir.join(STAGE).join("new")).unwrap();
        recover(&dir).unwrap();
        assert_eq!(read(dir.join("z.dll")), "1");
        assert!(!dir.join(STAGE).exists());
    }

    #[test]
    fn an_old_program_left_behind_is_cleaned_up_later() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("app");
        put(dir.join("App.exe"), "2");
        put(dir.join(STAGE).join("old/App.exe"), "1");
        // Its successor was deleted since; that does not undo the update.
        put(dir.join(STAGE).join("old/README.md"), "1");
        put(dir.join(STAGE).join(FINISHED), "");
        recover(&dir).unwrap();
        assert_eq!(read(dir.join("App.exe")), "2");
        assert!(!dir.join(STAGE).exists());
    }

    #[test]
    fn a_stopped_exchange_is_undone() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        put(dir.join("a"), "2");
        put(dir.join("build.txt"), "2");
        put(dir.join("mine"), "1");
        put(dir.join(STAGE).join("old/a"), "1");
        put(dir.join(STAGE).join("added/build.txt"), "");
        put(dir.join(STAGE).join("added/b"), "");
        put(dir.join(STAGE).join("new/b"), "2");
        recover(dir).unwrap();
        assert_eq!(read(dir.join("a")), "1");
        assert_eq!(read(dir.join("mine")), "1");
        assert!(!dir.join("build.txt").exists());
        assert!(!dir.join("b").exists());
        assert!(!dir.join(STAGE).exists());
    }

    #[test]
    fn a_finished_exchange_is_only_cleaned_up() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        put(dir.join("a"), "2");
        put(dir.join("build.txt"), "2");
        put(dir.join(STAGE).join("old/a"), "1");
        put(dir.join(STAGE).join(FINISHED), "");
        put(dir.join(STAGE).join("added/build.txt"), "");
        recover(dir).unwrap();
        assert_eq!(read(dir.join("a")), "2");
        assert_eq!(read(dir.join("build.txt")), "2");
        assert!(!dir.join(STAGE).exists());
        recover(dir).unwrap();
    }
}
