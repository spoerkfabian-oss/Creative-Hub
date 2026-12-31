//! The commands that run installers, and what their exit codes mean.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::catalog::{Platform, SetupKind};
use crate::install::PackageSystem;

/// Exit code of [`setup`] when the user declined the administrator prompt.
const DECLINED: i32 = 1223;

/// Runs a setup as administrator and passes on its exit code. The paths come in through the
/// environment, so no character in them can be misread as part of the script. NSIS wants
/// `/D=` last and without quotes, which is how PowerShell passes it on.
const ELEVATED: &str = "\
$ErrorActionPreference = 'Stop'; \
$list = @('/S'); \
if ($env:HUB_DIR) { $list += '/D=' + $env:HUB_DIR }; \
try { $p = Start-Process -FilePath $env:HUB_SETUP -ArgumentList $list -Verb RunAs -Wait -PassThru } \
catch { exit 1223 }; \
exit $p.ExitCode";

/// Runs an uninstaller as administrator and passes on its exit code.
const ELEVATED_REMOVAL: &str = "\
$ErrorActionPreference = 'Stop'; \
$list = @('/S', ('_?=' + $env:HUB_DIR)); \
try { $p = Start-Process -FilePath $env:HUB_SETUP -ArgumentList $list -Verb RunAs -Wait -PassThru } \
catch { exit 1223 }; \
exit $p.ExitCode";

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
}

/// Runs the Windows setup `file` without questions. `dir` is the present install folder;
/// without it the setup chooses its usual one.
pub fn setup(kind: SetupKind, file: &Path, dir: Option<&Path>, system_root: &Path) -> CommandLine {
    match kind {
        SetupKind::PerUser => CommandLine {
            program: file.to_path_buf(),
            args: vec!["/P".into()],
            raw_arg: dir.map(|d| {
                let mut arg = OsString::from("/D=");
                arg.push(d);
                arg
            }),
            env: Vec::new(),
        },
        SetupKind::Administrator => powershell(
            system_root,
            ELEVATED,
            vec![
                ("HUB_SETUP", file.into()),
                ("HUB_DIR", dir.map(OsString::from).unwrap_or_default()),
            ],
        ),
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
        },
    }
}

/// The registry key of the programs that Windows starts when the user logs in.
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Something that starts without a window when the user logs in.
#[derive(Debug, Clone, Copy)]
pub struct AtLogin {
    /// Its name in Windows' registry; never changes.
    name: &'static str,
    /// Its file in `~/.config/autostart` on Linux; never changes.
    pub file: &'static str,
    title: &'static str,
    comment: &'static str,
    icon: &'static str,
    arg: &'static str,
}

/// The hub in the background.
pub const HUB_AT_LOGIN: AtLogin = AtLogin {
    name: "CreativeHub",
    file: "creative-hub.desktop",
    title: "Creative Hub",
    comment: "Looks for new builds without a window",
    icon: "creative-hub",
    arg: "--background",
};

/// Timesaver, measuring the other apps.
pub const MEASURING_AT_LOGIN: AtLogin = AtLogin {
    name: "CreativeHubMeasuring",
    file: "creative-hub-measuring.desktop",
    title: "Timesaver",
    comment: "Measures how smoothly the Creative apps run, without a window",
    icon: "timesaver",
    arg: crate::measure::START,
};

/// Makes Windows start `program` as `what` when the user logs in, or (`None`) no longer.
pub fn windows_autostart(
    what: &AtLogin,
    program: Option<&Path>,
    system_root: &Path,
) -> CommandLine {
    let AtLogin { name, arg, .. } = *what;
    let mut args: Vec<OsString> = vec![];
    match program {
        Some(program) => {
            let mut line = OsString::from("\"");
            line.push(program);
            line.push(format!("\" {arg}"));
            args.extend(["add", RUN_KEY, "/v", name, "/t", "REG_SZ", "/d"].map(Into::into));
            args.push(line);
        }
        None => args.extend(["delete", RUN_KEY, "/v", name].map(Into::into)),
    }
    args.push("/f".into());
    CommandLine {
        program: system_root.join("System32").join("reg.exe"),
        args,
        raw_arg: None,
        env: Vec::new(),
    }
}

/// The file [`AtLogin::file`], with which Linux desktops start `program` as `what` when the user
/// logs in. `None` if the path cannot be written in it.
pub fn linux_autostart(what: &AtLogin, program: &Path) -> Option<String> {
    let AtLogin {
        title,
        comment,
        icon,
        arg,
        ..
    } = what;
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
        "[Desktop Entry]\nType=Application\nName={title}\n\
         Comment={comment}\nExec=\"{path}\" {arg}\n\
         Icon={icon}\nTerminal=false\n"
    ))
}

/// Runs the Windows uninstaller `file` of the app in `dir` without questions. `_?=` makes it
/// work in place, so that its end is the end of the removal; it then cannot delete itself.
pub fn uninstall(kind: SetupKind, file: &Path, dir: &Path, system_root: &Path) -> CommandLine {
    match kind {
        SetupKind::PerUser => {
            let mut arg = OsString::from("_?=");
            arg.push(dir);
            CommandLine {
                program: file.to_path_buf(),
                args: vec!["/S".into()],
                raw_arg: Some(arg),
                env: Vec::new(),
            }
        }
        SetupKind::Administrator => powershell(
            system_root,
            ELEVATED_REMOVAL,
            vec![("HUB_SETUP", file.into()), ("HUB_DIR", dir.into())],
        ),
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
        let run = setup(SetupKind::PerUser, file, None, Path::new("C:/Windows"));
        assert_eq!(run.program, file);
        assert_eq!(run.args, ["/P"]);
        assert_eq!(run.raw_arg, None);
        let dir = Path::new("C:/Users/Jörg Test/Musiton");
        let run = setup(SetupKind::PerUser, file, Some(dir), Path::new("C:/Windows"));
        // Not quoted, although the path holds a space.
        assert_eq!(run.raw_arg, Some("/D=C:/Users/Jörg Test/Musiton".into()));
    }

    #[test]
    fn administrator_setup_gets_its_paths_from_the_environment() {
        let file = Path::new("C:/it's/Ungine.exe");
        let dir = Path::new("C:/Program Files/Ungine");
        let run = setup(SetupKind::Administrator, file, Some(dir), Path::new("W"));
        assert!(run.program.starts_with("W") && run.program.ends_with("powershell.exe"));
        assert!(run
            .args
            .iter()
            .all(|a| !a.to_string_lossy().contains("it's")));
        // A double quote would need quoting of its own.
        assert!(!ELEVATED.contains('"'));
        assert_eq!(
            run.env,
            [("HUB_SETUP", file.into()), ("HUB_DIR", dir.into())]
        );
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
        let run = uninstall(SetupKind::PerUser, &file, dir, Path::new("W"));
        assert_eq!(
            (run.program.as_path(), &run.args[..]),
            (&*file, &["/S".into()][..])
        );
        // Not quoted, although the path holds a space.
        assert_eq!(run.raw_arg, Some("_?=C:/Users/Jörg Test/Musiton".into()));
        let run = uninstall(SetupKind::Administrator, &file, dir, Path::new("W"));
        assert!(run.program.starts_with("W"));
        assert_eq!(
            run.env,
            [("HUB_SETUP", file.into()), ("HUB_DIR", dir.into())]
        );
        assert!(!ELEVATED_REMOVAL.contains('"'));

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
        let on = windows_autostart(&HUB_AT_LOGIN, Some(program), Path::new("W"));
        assert!(on.program.ends_with("reg.exe"));
        let line: OsString = "\"C:/My Hub/creative-hub.exe\" --background".into();
        assert_eq!(on.args[0], "add");
        assert!(on.args.contains(&line));
        assert_eq!(on.args.last().unwrap(), "/f");
        let off = windows_autostart(&HUB_AT_LOGIN, None, Path::new("W"));
        assert_eq!(off.args[0], "delete");
        assert_eq!(off.args[1..4], on.args[1..4]);

        let other = windows_autostart(&MEASURING_AT_LOGIN, Some(program), Path::new("W"));
        assert_ne!(other.args[3], on.args[3], "both can be there");

        let what = &MEASURING_AT_LOGIN;
        let entry = linux_autostart(what, Path::new("/opt/timesaver/timesaver")).unwrap();
        assert!(entry.contains("\nExec=\"/opt/timesaver/timesaver\" --collect\n"));
        let odd = linux_autostart(what, Path::new("/a $b/100%\\")).unwrap();
        assert!(
            odd.contains(r#"Exec="/a \\$b/100%%\\\\" --collect"#),
            "{odd}"
        );
        assert_eq!(linux_autostart(what, Path::new("/a\nExec=b")), None);
    }

    #[test]
    fn exit_codes() {
        assert_eq!(problem(true, Some(0)), None);
        assert!(problem(true, Some(126)).unwrap().contains("password"));
        assert!(problem(false, Some(1223)).unwrap().contains("not allowed"));
        assert!(problem(true, Some(100)).unwrap().contains("100"));
        assert!(problem(false, Some(126)).unwrap().contains("126"));
        assert!(problem(true, None).is_some());
    }
}
