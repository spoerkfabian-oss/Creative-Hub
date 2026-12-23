//! The commands that run installers, and what their exit codes mean.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::catalog::SetupKind;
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
        SetupKind::Administrator => CommandLine {
            program: system_root
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe"),
            args: ["-NoProfile", "-NonInteractive", "-Command", ELEVATED]
                .map(OsString::from)
                .to_vec(),
            raw_arg: None,
            env: vec![
                ("HUB_SETUP", file.into()),
                ("HUB_DIR", dir.map(OsString::from).unwrap_or_default()),
            ],
        },
    }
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

/// What went wrong, by the exit code of [`setup`] or [`linux_package`] (`None` = nothing;
/// `code` is `None` if the program was stopped).
pub fn problem(linux: bool, code: Option<i32>) -> Option<String> {
    let text = match code {
        Some(0) => return None,
        Some(126) if linux => "The password window was closed; nothing was installed",
        Some(127) if linux => "The system did not allow the installation",
        Some(DECLINED) if !linux => "Windows was not allowed to install; nothing was changed",
        Some(code) => return Some(format!("The installer reported an error (code {code})")),
        None => "The installer was stopped",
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
    fn exit_codes() {
        assert_eq!(problem(true, Some(0)), None);
        assert!(problem(true, Some(126)).unwrap().contains("password"));
        assert!(problem(false, Some(1223)).unwrap().contains("not allowed"));
        assert!(problem(true, Some(100)).unwrap().contains("100"));
        assert!(problem(false, Some(126)).unwrap().contains("126"));
        assert!(problem(true, None).is_some());
    }
}
