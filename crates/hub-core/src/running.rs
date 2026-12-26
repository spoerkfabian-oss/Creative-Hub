//! Whether an app runs, judged from the list of running programs.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::catalog::{AppId, AppInfo, Platform};
use crate::swap::STAGE;

/// A running program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Process {
    /// Its name, e.g. `Musiton.exe`.
    pub name: String,
    /// Its program file (`None` if the system does not tell).
    pub program: Option<PathBuf>,
    /// What it was started with, without its own name.
    pub args: Vec<OsString>,
}

/// A path as text that can be compared: on Windows upper and lower case and both kinds of
/// slashes are the same.
fn comparable(path: &Path, platform: Platform) -> String {
    let text = path.to_string_lossy();
    match platform {
        Platform::Windows => {
            let text = text.replace('/', "\\").to_lowercase();
            text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
        }
        // Linux marks a program whose file was replaced while it runs.
        Platform::Linux => text.strip_suffix(" (deleted)").unwrap_or(&text).to_owned(),
    }
}

/// The file name of the program of `app`.
fn program_name(app: &AppInfo, platform: Platform) -> &'static str {
    app.program(platform).rsplit('/').next().unwrap_or_default()
}

/// The name of a running program that must be closed before a Windows setup of `app` runs. The
/// setups end every program of the app's name without asking, whatever folder it is in, and
/// they may replace a copy the hub does not know. Its helper programs are not ended, but their files
/// are locked while they run, so the setup would fail halfway.
pub fn blocking_setup<'p>(app: &AppInfo, processes: &'p [Process]) -> Option<&'p str> {
    let main = program_name(app, Platform::Windows);
    processes.iter().map(|p| p.name.as_str()).find(|name| {
        let mut names = app.helpers_windows.iter().chain([&main]);
        names.any(|n| n.eq_ignore_ascii_case(name))
    })
}

/// The name of a running program that must be closed before the `app` installed in `dir` is
/// replaced: its program, or a helper program out of the same folder. A process that only works
/// in the background ([`AppInfo::background`]) need not be closed.
pub fn blocking<'p>(
    app: &AppInfo,
    platform: Platform,
    dir: &Path,
    processes: &'p [Process],
) -> Option<&'p str> {
    let program = comparable(&dir.join(app.program(platform)), platform);
    // In a folder shared by all programs only the app's own program counts. The hub may lie
    // beside anything (in Downloads), but a copy that was just replaced still runs from STAGE.
    let shared = platform == Platform::Linux && dir == Path::new("/usr/bin");
    let (dir, shared) = match app.id {
        AppId::Hub => (dir.join(STAGE), false),
        _ => (dir.to_path_buf(), shared),
    };
    let separator = match platform {
        Platform::Windows => '\\',
        Platform::Linux => '/',
    };
    let mut folder = comparable(&dir, platform);
    if !folder.ends_with(separator) {
        folder.push(separator);
    }
    let name = program_name(app, platform);
    let background = |p: &Process| app.background.is_some_and(|b| p.args == [b]);
    processes
        .iter()
        .filter(|p| !background(p))
        .find(|p| match &p.program {
            Some(path) => {
                let path = comparable(path, platform);
                path == program || (!shared && path.starts_with(&folder))
            }
            // On Linux only programs of other users hide their path, such as a system service
            // that happens to have the same name. The user could not close those.
            None => platform == Platform::Windows && p.name.eq_ignore_ascii_case(name),
        })
        .map(|p| p.name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::HUB;
    use crate::catalog::{app, AppId};

    fn process(name: &str, program: &str) -> Process {
        Process {
            name: name.to_owned(),
            program: (!program.is_empty()).then(|| PathBuf::from(program)),
            args: Vec::new(),
        }
    }

    fn blocks(id: AppId, platform: Platform, dir: &str, p: Process) -> bool {
        blocking(app(id).unwrap(), platform, Path::new(dir), &[p]).is_some()
    }

    #[test]
    fn windows_programs() {
        let dir = r"C:\Users\A\AppData\Local\Musiton";
        let check =
            |name, path| blocks(AppId::Musiton, Platform::Windows, dir, process(name, path));
        assert!(check(
            "musiton.exe",
            r"c:\users\a\appdata\local\musiton\musiton.exe"
        ));
        assert!(check(
            "m",
            r"\\?\C:\Users\A\AppData\Local\Musiton\Musiton.exe"
        ));
        assert!(check(
            "musiraw.exe",
            r"C:\Users\A\AppData\Local\Musiton\musiraw.exe"
        ));
        assert!(check("MUSITON.EXE", ""));
        assert!(!check("x.exe", r"C:\Users\A\AppData\Local\Musiton2\x.exe"));
        assert!(!check("Musiton.exe", r"D:\Other\Musiton.exe"));
        assert!(!check("x.exe", ""));
    }

    #[test]
    fn a_setup_is_blocked_by_the_apps_name_alone() {
        let ungine = app(AppId::Ungine).unwrap();
        let list = [process(
            "ungineeditor.exe",
            r"D:\Other\bin\UngineEditor.exe",
        )];
        assert_eq!(blocking_setup(ungine, &list), Some("ungineeditor.exe"));
        let musiton = app(AppId::Musiton).unwrap();
        assert_eq!(blocking_setup(musiton, &list), None);
    }

    #[test]
    fn a_setup_is_blocked_by_helper_programs() {
        let timesaver = app(AppId::Timesaver).unwrap();
        let helper = [process("Trace-App.exe", r"D:\Tools\trace-app.exe")];
        assert_eq!(blocking_setup(timesaver, &helper), Some("Trace-App.exe"));
        // These usually run from elsewhere: other programs and Claude's plugin have own copies.
        let copies = [
            process("ffmpeg.exe", r"D:\Video\ffmpeg.exe"),
            process("musiton-mcp.exe", r"D:\Plugins\musiton\musiton-mcp.exe"),
        ];
        assert_eq!(blocking_setup(app(AppId::Musiton).unwrap(), &copies), None);
    }

    #[test]
    fn linux_programs() {
        let linux = Platform::Linux;
        let ungine = |path| blocks(AppId::Ungine, linux, "/opt/ungine", process("x", path));
        assert!(ungine("/opt/ungine/bin/UngineEditor"));
        assert!(ungine("/opt/ungine/bin/UngineEditor (deleted)"));
        assert!(ungine("/opt/ungine/bin/UnginePlayer"));
        assert!(!ungine("/opt/ungine2/x"));
        // Microsoft's `sysmon` runs as a service of the system.
        let sysmon = |path| {
            let dir = "/opt/sysmon-desktop";
            blocks(AppId::SysMon, linux, dir, process("sysmon", path))
        };
        assert!(sysmon("/opt/sysmon-desktop/sysmon"));
        assert!(!sysmon(""));
        // SysMon's part without a window goes on as the new version by itself.
        let with = |args: &[&str]| {
            let mut process = process("sysmon", "/opt/sysmon-desktop/sysmon");
            process.args = args.iter().map(OsString::from).collect();
            blocks(AppId::SysMon, linux, "/opt/sysmon-desktop", process)
        };
        assert!(!with(&["--background"]));
        assert!(with(&["--tab", "hardware"]));
        assert!(with(&["--background", "/home"]));
        // Soundify's package shares its folder with the whole system.
        let soundify = |path| blocks(AppId::Soundify, linux, "/usr/bin", process("x", path));
        // Joined as `blocking` does it: on Windows, where this test runs too, with a `\`.
        let program = Path::new("/usr/bin").join("soundify");
        assert!(soundify(program.to_str().unwrap()));
        assert!(!soundify("/usr/bin/bash"));
    }

    #[test]
    fn the_blocking_program_is_named() {
        let list = [
            process("bash", "/usr/bin/bash"),
            process("musiraw", "/opt/musiton/musiraw"),
        ];
        let musiton = app(AppId::Musiton).unwrap();
        let dir = Path::new("/opt/musiton");
        assert_eq!(
            blocking(musiton, Platform::Linux, dir, &list),
            Some("musiraw")
        );
    }

    #[test]
    fn programs_beside_the_hub_do_not_block_it() {
        let blocks = |program: &str| {
            let processes = [Process {
                name: "x.exe".to_owned(),
                program: Some(program.into()),
                args: Vec::new(),
            }];
            let dir = Path::new(r"C:\Downloads");
            blocking(&HUB, Platform::Windows, dir, &processes).is_some()
        };
        assert!(!blocks(r"C:\Downloads\other.exe"));
        assert!(blocks(
            r"C:\Downloads\.creative-hub-update\old\creative-hub.exe"
        ));
    }
}
