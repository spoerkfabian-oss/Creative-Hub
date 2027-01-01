//! The commands that run installers, and what their exit codes mean.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::catalog::{Platform, SetupKind};
use crate::install::PackageSystem;

/// Exit code of a command as administrator that did not start, mostly because the user declined
/// the prompt.
const DECLINED: i32 = -1;

/// The name Windows knows the hub by: the `identifier` of its setup, which the Start menu entry
/// carries. Without that entry (a portable copy) Windows shows no messages of the hub.
const WINDOWS_ID: &str = "io.github.spoerkfabian-oss.creative-hub";

/// Shows a message on the Windows desktop. Its texts come in through the environment.
const TOAST: &str = "\
$ErrorActionPreference = 'Stop'; \
$m = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]; \
$t = [Windows.UI.Notifications.ToastNotification, Windows.UI.Notifications, ContentType = WindowsRuntime]; \
$x = $m::GetTemplateContent('ToastText02'); \
$n = $x.GetElementsByTagName('text'); \
[void]$n.Item(0).AppendChild($x.CreateTextNode($env:HUB_TITLE)); \
[void]$n.Item(1).AppendChild($x.CreateTextNode($env:HUB_TEXT)); \
$m::CreateToastNotifier($env:HUB_ID).Show($t::new($x))";

/// A program to run, with its arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLine {
    /// The program.
    pub program: PathBuf,
    /// Arguments, quoted as needed when run.
    pub args: Vec<OsString>,
    /// Last argument on Windows, passed on exactly as it is.
    pub raw_arg: Option<OsString>,
    /// Additional environment variables.
    pub env: Vec<(&'static str, OsString)>,
    /// Windows asks the user for the administrator first. `env` is not passed on then.
    pub administrator: bool,
}

impl CommandLine {
    /// All arguments for a program that quotes each one with a space in it: the last one must
    /// arrive without quotes, so it is taken apart and only joined again on the way. `None` if
    /// that would change it.
    pub fn words(&self) -> Option<Vec<OsString>> {
        let mut words = self.args.clone();
        if let Some(last) = &self.raw_arg {
            let last = last.to_str()?;
            for word in last.split(' ') {
                if word.is_empty() || word.contains(['"', '\t']) {
                    return None;
                }
                words.push(word.into());
            }
        }
        Some(words)
    }
}

/// Runs the Windows setup `file` without questions. `dir` is the present install folder;
/// without it the setup chooses its usual one.
pub fn setup(kind: SetupKind, file: &Path, dir: Option<&Path>) -> CommandLine {
    let (silent, administrator) = match kind {
        SetupKind::PerUser => ("/P", false),
        SetupKind::Administrator => ("/S", true),
    };
    CommandLine {
        program: file.to_path_buf(),
        args: vec![silent.into()],
        // NSIS wants it last and without quotes.
        raw_arg: dir.map(|d| {
            let mut arg = OsString::from("/D=");
            arg.push(d);
            arg
        }),
        env: Vec::new(),
        administrator,
    }
}

/// Windows' own PowerShell, which runs `script`.
fn powershell(system_root: &Path, script: &str, env: Vec<(&'static str, OsString)>) -> CommandLine {
    CommandLine {
        program: system_root
            .join("System32")
            .join("WindowsPowerShell")
            .join("v1.0")
            .join("powershell.exe"),
        args: ["-NoProfile", "-NonInteractive", "-Command", script]
            .map(OsString::from)
            .to_vec(),
        raw_arg: None,
        env,
        administrator: false,
    }
}

/// Shows a message on the desktop. `text` must not hold `<` or `&`: some Linux desktops read
/// them as formatting.
pub fn desktop_message(
    platform: Platform,
    title: &str,
    text: &str,
    system_root: &Path,
) -> CommandLine {
    match platform {
        Platform::Windows => powershell(
            system_root,
            TOAST,
            vec![
                ("HUB_ID", WINDOWS_ID.into()),
                ("HUB_TITLE", title.into()),
                ("HUB_TEXT", text.into()),
            ],
        ),
        Platform::Linux => CommandLine {
            program: "/usr/bin/notify-send".into(),
            args: [
                "--app-name=Creative Hub",
                "--icon=creative-hub",
                "--",
                title,
                text,
            ]
            .map(OsString::from)
            .to_vec(),
            raw_arg: None,
            env: Vec::new(),
            administrator: false,
        },
    }
}

/// The registry key of the programs that Windows starts when the user logs in.
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
/// The hub's name there.
const RUN_NAME: &str = "CreativeHub";

/// Makes Windows start `program` with `arg` when the user logs in, or (`None`) no longer.
pub fn windows_autostart(program: Option<(&Path, &str)>, system_root: &Path) -> CommandLine {
    let mut args: Vec<OsString> = vec![];
    match program {
        Some((program, arg)) => {
            let mut line = OsString::from("\"");
            line.push(program);
            line.push(format!("\" {arg}"));
            args.extend(["add", RUN_KEY, "/v", RUN_NAME, "/t", "REG_SZ", "/d"].map(Into::into));
            args.push(line);
        }
        None => args.extend(["delete", RUN_KEY, "/v", RUN_NAME].map(Into::into)),
    }
    args.push("/f".into());
    CommandLine {
        program: system_root.join("System32").join("reg.exe"),
        args,
        raw_arg: None,
        env: Vec::new(),
        administrator: false,
    }
}

/// The file `~/.config/autostart/creative-hub.desktop`, with which Linux desktops start
/// `program` with `arg` when the user logs in. `None` if the path cannot be written in it.
pub fn linux_autostart(program: &Path, arg: &str) -> Option<String> {
    let mut path = String::new();
    for c in program.to_str()?.chars() {
        match c {
            '\n' | '\r' => return None,
            // Read twice: as text of the file, then as a quoted argument.
            '\\' => path.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                path.push_str(r"\\");
                path.push(c);
            }
            '%' => path.push_str("%%"),
            c => path.push(c),
        }
    }
    Some(format!(
        "[Desktop Entry]\nType=Application\nName=Creative Hub\n\
         Comment=Looks for new builds without a window\nExec=\"{path}\" {arg}\n\
         Icon=creative-hub\nTerminal=false\n"
    ))
}

/// Runs the Windows uninstaller `file` of the app in `dir` without questions. `_?=` makes it
/// work in place, so that its end is the end of the removal; it then cannot delete itself.
pub fn uninstall(kind: SetupKind, file: &Path, dir: &Path) -> CommandLine {
    let mut arg = OsString::from("_?=");
    arg.push(dir);
    CommandLine {
        program: file.to_path_buf(),
        args: vec!["/S".into()],
        raw_arg: Some(arg),
        env: Vec::new(),
        administrator: kind == SetupKind::Administrator,
    }
}

/// Removes the Linux package `name`, and nothing else but what needs it (`None` without a
/// package manager).
pub fn remove_package(system: PackageSystem, name: &str) -> Option<CommandLine> {
    let args: &[&str] = match system {
        PackageSystem::Deb => &[
            "/usr/bin/apt-get",
            "-o",
            "DPkg::Lock::Timeout=300",
            "remove",
            "-y",
        ],
        // Else dnf also removes what the app had brought along.
        PackageSystem::Rpm => &[
            "/usr/bin/dnf",
            "--setopt=clean_requirements_on_remove=False",
            "remove",
            "-y",
        ],
        PackageSystem::None => return None,
    };
    let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
    args.push(name.into());
    Some(CommandLine {
        program: "/usr/bin/pkexec".into(),
        args,
        raw_arg: None,
        env: Vec::new(),
        administrator: false,
    })
}

/// Installs the Linux package `file`; `pkexec` shows the desktop's password window (`None`
/// without a package manager).
pub fn linux_package(system: PackageSystem, file: &Path) -> Option<CommandLine> {
    let args: &[&str] = match system {
        // Waits for a running system update; Ungine's builds can sort below its named
        // versions, which apt takes for a downgrade.
        PackageSystem::Deb => &[
            "/usr/bin/apt-get",
            "-o",
            "DPkg::Lock::Timeout=300",
            "install",
            "-y",
            "--no-install-recommends",
            "--allow-downgrades",
        ],
        PackageSystem::Rpm => &["/usr/bin/dnf", "install", "-y"],
        PackageSystem::None => return None,
    };
    let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
    args.push(file.into());
    Some(CommandLine {
        program: "/usr/bin/pkexec".into(),
        args,
        raw_arg: None,
        env: Vec::new(),
        administrator: false,
    })
}

/// What went wrong, by the exit code of an installer or uninstaller (`None` = nothing;
/// `code` is `None` if the program was stopped).
pub fn problem(linux: bool, code: Option<i32>) -> Option<String> {
    let text = match code {
        Some(0) => return None,
        Some(126) if linux => "The password window was closed; nothing was changed",
        Some(127) if linux => "The system did not allow it; nothing was changed",
        Some(DECLINED) if !linux => "Windows was not allowed to do it; nothing was changed",
        Some(code) => return Some(format!("The system reported an error (code {code})")),
        None => "It was stopped before the end",
    };
    Some(text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_user_setup() {
        let file = Path::new("work/Musiton-setup.exe");
        let run = setup(SetupKind::PerUser, file, None);
        assert_eq!(run.program, file);
        assert_eq!(run.args, ["/P"]);
        assert_eq!(run.raw_arg, None);
        let dir = Path::new("C:/Users/Jörg Test/Musiton");
        let run = setup(SetupKind::PerUser, file, Some(dir));
        // Not quoted, although the path holds a space.
        assert_eq!(run.raw_arg, Some("/D=C:/Users/Jörg Test/Musiton".into()));
    }

    #[test]
    fn administrator_setup_runs_without_a_script() {
        let file = Path::new("C:/it's/Ungine.exe");
        let dir = Path::new("C:/Program Files/Ungine");
        let run = setup(SetupKind::Administrator, file, Some(dir));
        assert!(run.administrator);
        assert_eq!(run.program, file);
        let words = run.words().unwrap();
        assert_eq!(words, ["/S", "/D=C:/Program", "Files/Ungine"]);
        let odd = setup(SetupKind::Administrator, file, Some(Path::new("C:/a  b")));
        assert_eq!(odd.words(), None, "two spaces would not arrive");
    }

    #[test]
    fn linux_packages() {
        let file = Path::new("/home/a b/x.deb");
        let deb = linux_package(PackageSystem::Deb, file).unwrap();
        assert_eq!(deb.program, Path::new("/usr/bin/pkexec"));
        assert_eq!(deb.args.first(), Some(&"/usr/bin/apt-get".into()));
        assert_eq!(deb.args.last(), Some(&file.into()));
        let rpm = linux_package(PackageSystem::Rpm, file).unwrap();
        assert_eq!(
            rpm.args,
            ["/usr/bin/dnf", "install", "-y", "/home/a b/x.deb"]
        );
        assert_eq!(linux_package(PackageSystem::None, file), None);
    }

    #[test]
    fn removal() {
        let dir = Path::new("C:/Users/Jörg Test/Musiton");
        let file = dir.join("uninstall.exe");
        let run = uninstall(SetupKind::PerUser, &file, dir);
        assert_eq!(
            (run.program.as_path(), &run.args[..]),
            (&*file, &["/S".into()][..])
        );
        // Not quoted, although the path holds a space.
        assert_eq!(run.raw_arg, Some("_?=C:/Users/Jörg Test/Musiton".into()));
        assert!(!run.administrator);
        assert!(uninstall(SetupKind::Administrator, &file, dir).administrator);

        let deb = remove_package(PackageSystem::Deb, "musiton").unwrap();
        assert_eq!(deb.program, Path::new("/usr/bin/pkexec"));
        assert_eq!(deb.args[3..], ["remove", "-y", "musiton"]);
        let rpm = remove_package(PackageSystem::Rpm, "musiton").unwrap();
        assert_eq!(rpm.args[2..], ["remove", "-y", "musiton"]);
        assert_eq!(remove_package(PackageSystem::None, "musiton"), None);
    }

    #[test]
    fn desktop_messages() {
        let root = Path::new("W");
        let run = desktop_message(Platform::Linux, "-New", "it's out", root);
        assert_eq!(run.args[2..], ["--", "-New", "it's out"]);
        let run = desktop_message(Platform::Windows, "New", "it's out", root);
        assert!(run.args.iter().all(|a| a != "it's out"));
        assert!(run.env.contains(&("HUB_TEXT", "it's out".into())));
        assert!(!TOAST.contains('"'));
        // Windows shows the message only under the name the setup gave the hub.
        let setup = include_str!("../../hub-app/Cargo.toml");
        assert!(setup.contains(&format!("identifier = \"{WINDOWS_ID}\"")));
    }

    #[test]
    fn starting_with_the_computer() {
        let program = Path::new("C:/My Hub/creative-hub.exe");
        let on = windows_autostart(Some((program, "--background")), Path::new("W"));
        assert!(on.program.ends_with("reg.exe"));
        let line: OsString = "\"C:/My Hub/creative-hub.exe\" --background".into();
        assert_eq!(on.args[0], "add");
        assert!(on.args.contains(&line));
        assert_eq!(on.args.last().unwrap(), "/f");
        let off = windows_autostart(None, Path::new("W"));
        assert_eq!(off.args[0], "delete");
        assert_eq!(off.args[1..4], on.args[1..4]);

        let entry = linux_autostart(Path::new("/opt/creative-hub/creative-hub"), "--x").unwrap();
        assert!(entry.contains("\nExec=\"/opt/creative-hub/creative-hub\" --x\n"));
        let odd = linux_autostart(Path::new("/a $b/100%\\"), "--x").unwrap();
        assert!(odd.contains(r#"Exec="/a \\$b/100%%\\\\" --x"#), "{odd}");
        assert_eq!(linux_autostart(Path::new("/a\nExec=b"), "--x"), None);
    }

    #[test]
    fn exit_codes() {
        assert_eq!(problem(true, Some(0)), None);
        assert!(problem(true, Some(126)).unwrap().contains("password"));
        assert!(problem(false, Some(DECLINED))
            .unwrap()
            .contains("not allowed"));
        assert!(problem(true, Some(100)).unwrap().contains("100"));
        assert!(problem(false, Some(126)).unwrap().contains("126"));
        assert!(problem(true, None).is_some());
    }
}
