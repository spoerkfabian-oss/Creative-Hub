//! Measuring in the background: Timesaver runs without a window and sums up how smoothly the
//! other apps run. Its side is described in `docs/MEASUREMENTS.md` of its repository.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::backup::UserDirs;
use crate::catalog::{app, AppId, Platform};
use crate::command::CommandLine;
use crate::install::Installed;
use crate::running::Process;

/// Argument with which Timesaver measures without a window. A second one ends at once.
pub const START: &str = "--collect";
/// Argument that ends the measuring and waits until everything is written.
const STOP: &str = "--collect-stop";
/// The first build that knows both; older ones take them for a file and open a window.
pub const SINCE: u64 = 22;

/// The program file of the `installed` Timesaver, if it can measure without a window.
pub fn program(installed: &Installed, platform: Platform) -> Option<PathBuf> {
    match installed {
        Installed::Installed {
            dir,
            build: Some(build),
            ..
        } if *build >= SINCE => Some(dir.join(app(AppId::Timesaver)?.program(platform))),
        _ => None,
    }
}

/// Ends the measuring; `program`: from [`program`].
pub fn stop(program: PathBuf) -> CommandLine {
    CommandLine {
        program,
        args: vec![STOP.into()],
        raw_arg: None,
        env: Vec::new(),
        administrator: false,
    }
}

/// Whether `process`, one of Timesaver, only measures: the user sees no window to close.
pub fn is_measuring(process: &Process) -> bool {
    process.args == [START]
}

/// The folder of the results (`None` = unknown).
fn folder(dirs: &UserDirs) -> Option<PathBuf> {
    let folder = match dirs.platform {
        Platform::Windows => Path::new("TimesaverRecordings"),
        Platform::Linux => Path::new("timesaver/recordings"),
    };
    Some(dirs.state.as_ref()?.join(folder))
}

/// The short text with the results, made for a chat (`None` = the folder is unknown).
pub fn summary(dirs: &UserDirs) -> Option<PathBuf> {
    Some(folder(dirs)?.join("summary.md"))
}

/// Held while `collect.off` is read and changed: a job and the user's click may come together.
static OFF: Mutex<()> = Mutex::new(());

/// Waits until nobody else changes `collect.off`.
fn alone() -> MutexGuard<'static, ()> {
    OFF.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes whether the user wants to be measured: while the file `collect.off` is there, neither
/// Timesaver's window nor `--collect` measures (from the build after 22 on).
pub fn allow(dirs: &UserDirs, on: bool) -> std::io::Result<()> {
    let _alone = alone();
    let Some(off) = off_file(dirs) else {
        return Ok(());
    };
    // While a job forbids it for a moment, only what comes afterwards changes.
    match (paused(&off), on) {
        (Some(_), true) => return write(&off, FOR_A_MOMENT),
        (Some(_), false) => return write(&off, THEN_OFF),
        (None, false) => return write(&off, ""),
        (None, true) => {}
    }
    match std::fs::remove_file(off) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The file that forbids the measuring (`None` = the folder is unknown).
fn off_file(dirs: &UserDirs) -> Option<PathBuf> {
    Some(folder(dirs)?.join("collect.off"))
}

/// Writes `file` and its folder.
fn write(file: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(file, text)
}

/// What is in the file while the hub forbids the measuring only for a moment.
const FOR_A_MOMENT: &str = "Creative Hub is replacing Timesaver";

/// The same once the user has switched the measuring off meanwhile.
const THEN_OFF: &str = "Creative Hub is replacing Timesaver; off afterwards too";

/// Whether the user wants the measuring after the [`pause`] that the file `off` comes from
/// (`None` = it comes from no pause).
fn paused(off: &Path) -> Option<bool> {
    match std::fs::read_to_string(off).ok()?.as_str() {
        FOR_A_MOMENT => Some(true),
        THEN_OFF => Some(false),
        _ => None,
    }
}

/// Nothing starts the measuring until this is dropped. Needed while Timesaver's files are
/// replaced: every measured app starts it by itself when it opens, and Windows cannot replace a
/// running program.
#[derive(Debug)]
pub struct Paused(UserDirs);

/// Forbids the measuring for a moment. A file that is there already stays as it is, also
/// afterwards: then the user does not want it.
pub fn pause(dirs: &UserDirs) -> Paused {
    let _alone = alone();
    if let Some(off) = off_file(dirs).filter(|off| !off.exists()) {
        // Without it an app that opens at the wrong moment can only make the update fail.
        if write(&off, FOR_A_MOMENT).is_err() {
            // Half written it would count as the user's choice.
            let _ = std::fs::remove_file(off);
        }
    }
    Paused(dirs.clone())
}

impl Drop for Paused {
    fn drop(&mut self) {
        end_pause(&self.0);
    }
}

/// Allows the measuring again if only a [`pause`] forbade it, also one of a hub that was killed.
pub fn end_pause(dirs: &UserDirs) {
    let _alone = alone();
    let Some(off) = off_file(dirs) else {
        return;
    };
    let _ = match paused(&off) {
        Some(true) => std::fs::remove_file(off),
        Some(false) => write(&off, ""),
        None => Ok(()),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::InstallKind;

    #[test]
    fn only_builds_that_know_it_measure() {
        let program = |build| {
            let installed = Installed::Installed {
                dir: PathBuf::from("T"),
                build,
                kind: InstallKind::Setup,
            };
            program(&installed, Platform::Windows)
        };
        assert_eq!(
            program(Some(SINCE)),
            Some(Path::new("T").join("Timesaver.exe"))
        );
        assert_eq!(program(Some(SINCE - 1)), None);
        assert_eq!(program(None), None);
        assert_eq!(
            super::program(&Installed::NotInstalled, Platform::Linux),
            None
        );
    }

    #[test]
    fn the_summary_lies_beside_the_recordings() {
        for (platform, file) in [
            (Platform::Windows, "s/TimesaverRecordings/summary.md"),
            (Platform::Linux, "s/timesaver/recordings/summary.md"),
        ] {
            let mut dirs = UserDirs::none(platform);
            assert_eq!(summary(&dirs), None);
            dirs.state = Some(PathBuf::from("s"));
            assert_eq!(summary(&dirs), Some(PathBuf::from(file)));
        }
    }

    #[test]
    fn a_pause_ends_by_itself_but_not_the_choice_of_the_user() {
        let tmp = tempfile::tempdir().unwrap();
        let mut dirs = UserDirs::none(Platform::Linux);
        drop(pause(&dirs));
        dirs.state = Some(tmp.path().to_owned());
        let off = tmp.path().join("timesaver/recordings/collect.off");

        let paused = pause(&dirs);
        assert!(off.exists());
        drop(paused);
        assert!(!off.exists());

        // Switched off before, or meanwhile.
        allow(&dirs, false).unwrap();
        drop(pause(&dirs));
        assert!(off.exists());
        allow(&dirs, true).unwrap();
        let paused = pause(&dirs);
        allow(&dirs, true).unwrap();
        assert!(off.exists(), "switching it on does not end the pause");
        allow(&dirs, false).unwrap();
        allow(&dirs, true).unwrap();
        assert!(off.exists(), "nor does switching it off and on again");
        allow(&dirs, false).unwrap();
        drop(paused);
        assert!(off.exists());
        allow(&dirs, true).unwrap();
        assert!(!off.exists());

        // The hub was killed.
        std::mem::forget(pause(&dirs));
        assert!(off.exists());
        end_pause(&dirs);
        assert!(!off.exists());
    }
}
