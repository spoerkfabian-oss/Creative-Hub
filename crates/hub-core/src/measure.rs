//! Measuring in the background: Timesaver runs without a window and sums up how smoothly the
//! other apps run. Its side is described in `docs/MEASUREMENTS.md` of its repository.

use std::path::{Path, PathBuf};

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

/// Notes whether the user wants to be measured: while the file `collect.off` is there, neither
/// Timesaver's window nor `--collect` measures (from the build after 22 on).
pub fn allow(dirs: &UserDirs, on: bool) -> std::io::Result<()> {
    let Some(folder) = folder(dirs) else {
        return Ok(());
    };
    let off = folder.join("collect.off");
    if !on {
        std::fs::create_dir_all(folder)?;
        return std::fs::write(off, "");
    }
    match std::fs::remove_file(off) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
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
}
