//! The real system: downloads, running programs, installers.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

use hub_core::backup::UserDirs;
use hub_core::catalog::{AppId, AppInfo, Platform};
use hub_core::command::{
    desktop_message, linux_autostart, windows_autostart, AtLogin, CommandLine, HUB_AT_LOGIN,
    MEASURING_AT_LOGIN,
};
use hub_core::measure::{program, stop, START};
use hub_core::release::Release;
use hub_core::running::Process;

use crate::computer::Computer;
use crate::job::{closed, install, remove, system_root, Installer, JobError, Progress, System};
use crate::worker::end_of;

/// How long the server may stay silent.
const SILENCE: Duration = Duration::from_secs(30);

/// Installs and starts apps for real.
#[derive(Debug)]
pub struct RealSystem {
    /// Follows redirects (GitHub hands downloads to another host), but only over HTTPS. What
    /// arrives is trusted only after its checksum was checked.
    agent: ureq::Agent,
}

impl Default for RealSystem {
    fn default() -> Self {
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_connect(Some(SILENCE))
            .timeout_recv_response(Some(SILENCE))
            .timeout_per_read(Some(SILENCE))
            .http_status_as_error(false)
            .user_agent("creative-hub")
            .build()
            .into();
        RealSystem { agent }
    }
}

/// Text for a failed download.
fn failed(e: impl std::fmt::Display) -> JobError {
    JobError::Other(format!("The download failed: {e}"))
}

impl System for RealSystem {
    fn processes(&self) -> std::io::Result<Vec<Process>> {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        let mut system = sysinfo::System::new().map_err(std::io::Error::other)?;
        let kind = ProcessRefreshKind::nothing()
            .with_exe(UpdateKind::Always)
            .with_cmd(UpdateKind::Always);
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        // The hub itself runs, so an empty list means that it could not be read.
        if system.processes().is_empty() {
            return Err(std::io::Error::other("the list is empty"));
        }
        let own = std::process::id();
        Ok(system
            .processes()
            .values()
            // The hub may lie in the same folder as an app; it does not block itself.
            // Linux also lists the threads of every program.
            .filter(|p| p.pid().as_u32() != own && p.thread_kind().is_none())
            .map(|p| Process {
                name: p.name().to_string_lossy().into_owned(),
                program: p.exe().map(PathBuf::from),
                args: p.cmd().iter().skip(1).cloned().collect(),
            })
            .collect())
    }

    fn download(&self, url: &str, file: &Path, progress: &Progress) -> Result<(), JobError> {
        let response = self.agent.get(url).call().map_err(failed)?;
        match response.status().as_u16() {
            200 => {}
            // The apps delete their old releases.
            404 => {
                return Err(JobError::Other(
                    "This build is no longer offered: press Refresh and try again".to_owned(),
                ))
            }
            status => return Err(failed(format!("GitHub answered with status {status}"))),
        }
        let total = response.body().content_length().unwrap_or(0);
        let mut reader = response.into_body().into_reader();
        let mut out = std::fs::File::create(file).map_err(failed)?;
        let mut buffer = vec![0; 1 << 16];
        let mut done = 0;
        loop {
            progress.check()?;
            progress.set(done, total);
            match reader.read(&mut buffer).map_err(failed)? {
                0 => return out.flush().map_err(failed),
                n => {
                    out.write_all(&buffer[..n]).map_err(failed)?;
                    done += n as u64;
                }
            }
        }
    }

    fn run(&self, command: &CommandLine) -> std::io::Result<Option<i32>> {
        let mut run = Command::new(&command.program);
        run.args(&command.args)
            .envs(command.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window for PowerShell.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            run.creation_flags(CREATE_NO_WINDOW);
            if let Some(arg) = &command.raw_arg {
                run.raw_arg(arg);
            }
        }
        Ok(run.status()?.code())
    }

    fn pause(&self) {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Most bytes of an app's output that are kept while it runs.
const MOST_OUTPUT: u64 = 1_000_000;
/// How often the size of the output is looked at.
const OUTPUT_INTERVAL: Duration = Duration::from_secs(60);

/// Shortens `file` to its end once it is longer than `most` bytes. The app goes on writing at
/// the new end, because the file was opened for appending.
fn shorten(file: &Path, most: u64) -> std::io::Result<()> {
    if std::fs::metadata(file)?.len() > most {
        let end = end_of(file)?;
        let mut file = std::fs::OpenOptions::new().write(true).open(file)?;
        file.set_len(0)?;
        file.write_all(end.as_bytes())?;
    }
    Ok(())
}

/// Starts the program file `program`; its messages about problems go to `output`.
fn launch(program: &Path, args: &[OsString], output: Stdio) -> std::io::Result<Child> {
    let mut run = Command::new(program);
    run.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(output);
    #[cfg(windows)]
    if let Some(dir) = program.parent() {
        run.current_dir(dir);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Closing the terminal the hub was started from does not close the app.
        run.process_group(0);
    }
    run.spawn()
}

/// Writes or deletes the entry of `what` in `dir`, the folder of what a Linux desktop starts.
fn set_autostart(dir: &Path, what: &AtLogin, program: &Path, on: bool) -> std::io::Result<()> {
    let file = dir.join(what.file);
    if on {
        let text = linux_autostart(what, program);
        let text =
            text.ok_or_else(|| std::io::Error::other("the program's folder has an odd name"))?;
        std::fs::create_dir_all(dir)?;
        return std::fs::write(file, text);
    }
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

impl RealSystem {
    /// Starts `program` as `what` when the user logs in, or no longer.
    fn at_login(&self, what: &AtLogin, program: &Path, on: bool) -> std::io::Result<()> {
        let refused = |text: &str| std::io::Error::other(text);
        if Platform::current() == Platform::Windows {
            let command = windows_autostart(what, on.then_some(program), &system_root());
            // What is not there cannot be deleted, and that is fine.
            return match self.run(&command)? {
                Some(0) => Ok(()),
                _ if !on => Ok(()),
                _ => Err(refused("Windows refused it")),
            };
        }
        let dir = UserDirs::detect().config;
        let dir = dir.ok_or_else(|| refused("your home folder is unknown"))?;
        set_autostart(&dir.join("autostart"), what, program, on)
    }

    /// Takes the start of the measuring at login back if `app` can no longer do it.
    fn forget_measuring(&self, computer: &Computer, app: &AppInfo) {
        if cannot_measure(computer, app) {
            // An entry that stays without its program does nothing.
            let _ = self.at_login(&MEASURING_AT_LOGIN, Path::new(""), false);
        }
    }
}

/// `app` is a Timesaver that is gone, or an older one: that would open a window at login.
fn cannot_measure(computer: &Computer, app: &AppInfo) -> bool {
    app.id == AppId::Timesaver && program(&computer.detect(app), computer.env.platform).is_none()
}

impl Installer for RealSystem {
    fn install(
        &self,
        computer: &Computer,
        app: &'static AppInfo,
        release: &Release,
        progress: &Progress,
    ) -> Result<(), JobError> {
        let result = install(self, computer, app, release, progress);
        self.forget_measuring(computer, app);
        result
    }

    fn remove(&self, computer: &Computer, app: &'static AppInfo) -> Result<(), JobError> {
        let result = remove(self, computer, app);
        self.forget_measuring(computer, app);
        result
    }

    fn closed(&self, computer: &Computer, app: &AppInfo) -> bool {
        closed(self, computer, app)
    }

    fn start(&self, program: &Path) -> std::io::Result<()> {
        let mut child = launch(program, &[], Stdio::null())?;
        // Waited for, so no finished process is left behind.
        std::thread::spawn(move || child.wait());
        Ok(())
    }

    fn run_app(
        &self,
        program: &Path,
        args: &[OsString],
        output: Option<&Path>,
    ) -> std::io::Result<bool> {
        // A file and not a pipe: the app may outlive the hub. Without it only the report of a
        // problem says less.
        let file = output.and_then(|path| {
            std::fs::File::create(path).ok()?;
            let mut options = std::fs::OpenOptions::new();
            options.append(true).open(path).ok()
        });
        let stdio = file.map_or_else(Stdio::null, Stdio::from);
        let mut child = launch(program, args, stdio)?;
        std::thread::scope(|scope| {
            let (ended, end) = mpsc::channel::<()>();
            if let Some(file) = output {
                scope.spawn(move || {
                    while end.recv_timeout(OUTPUT_INTERVAL) == Err(RecvTimeoutError::Timeout) {
                        // Tried again the next time.
                        let _ = shorten(file, MOST_OUTPUT);
                    }
                });
            }
            let status = child.wait();
            drop(ended);
            Ok(status?.success())
        })
    }

    fn system_name(&self) -> String {
        let name = sysinfo::System::long_os_version().unwrap_or_else(|_| "unknown".to_owned());
        match std::env::var("XDG_SESSION_TYPE") {
            Ok(session) => format!("{name}, {session}"),
            Err(_) => name,
        }
    }

    fn start_with_computer(&self, program: &Path, on: bool) -> std::io::Result<()> {
        self.at_login(&HUB_AT_LOGIN, program, on)
    }

    fn measure(&self, program: Option<&Path>, on: bool) -> std::io::Result<()> {
        // Then also programs that start before the hub does are measured. Taken back even if
        // Timesaver was removed without the hub.
        let noted = match program {
            None if on => return Ok(()),
            program => self.at_login(&MEASURING_AT_LOGIN, program.unwrap_or(Path::new("")), on),
        };
        let Some(program) = program else {
            return noted;
        };
        if on {
            let mut child = launch(program, &[START.into()], Stdio::null())?;
            std::thread::spawn(move || child.wait());
            return noted;
        }
        match self.run(&stop(program.to_path_buf()))? {
            Some(0) => noted,
            _ => Err(std::io::Error::other("Timesaver reported a problem")),
        }
    }

    fn tell(&self, title: &str, text: &str) {
        let command = desktop_message(Platform::current(), title, text, &system_root());
        // Without it the user sees the news when they open the window.
        let _ = self.run(&command);
    }
}

#[cfg(test)]
mod tests {
    use hub_core::install::Env;
    use hub_core::measure::SINCE;

    use super::*;

    #[test]
    fn the_entry_for_the_start_is_written_and_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("autostart");
        let program = Path::new("/opt/creative-hub/creative-hub");
        set_autostart(&dir, &HUB_AT_LOGIN, program, false).unwrap();
        set_autostart(&dir, &HUB_AT_LOGIN, program, true).unwrap();
        let text = std::fs::read_to_string(dir.join("creative-hub.desktop")).unwrap();
        let arg = crate::background::ARG;
        assert!(text.contains(&format!("creative-hub\" {arg}\n")));
        set_autostart(&dir, &MEASURING_AT_LOGIN, program, true).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        for what in [&HUB_AT_LOGIN, &MEASURING_AT_LOGIN] {
            set_autostart(&dir, what, program, false).unwrap();
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn only_a_timesaver_that_can_do_it_measures_at_login() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("Timesaver");
        std::fs::create_dir(&dir).unwrap();
        let env = Env {
            platform: Platform::Windows,
            local_app_data: Some(tmp.path().to_owned()),
            ..Env::detect()
        };
        let computer = Computer::new(env, None, tmp.path().join("settings.json"));
        let app = |id| hub_core::catalog::app(id).unwrap();
        let timesaver = app(AppId::Timesaver);
        assert!(cannot_measure(&computer, timesaver), "not installed");
        std::fs::write(dir.join("Timesaver.exe"), "").unwrap();
        for (build, cannot) in [(SINCE - 1, true), (SINCE, false)] {
            std::fs::write(dir.join("build.txt"), build.to_string()).unwrap();
            assert_eq!(cannot_measure(&computer, timesaver), cannot);
        }
        assert!(!cannot_measure(&computer, app(AppId::Musiton)));
    }

    #[test]
    fn long_output_is_shortened_while_it_is_written() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("output.txt");
        let options = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .clone();
        let mut app = options.open(&path).unwrap();
        app.write_all(&[b'x'; 20_000]).unwrap();
        shorten(&path, 20_000).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 20_000);
        app.write_all(b"y").unwrap();
        shorten(&path, 20_000).unwrap();
        app.write_all(b"z").unwrap();
        let left = std::fs::read_to_string(&path).unwrap();
        assert!(left.len() < 20_000 && left.ends_with("xyz"));
    }

    #[test]
    fn the_hub_does_not_list_itself() {
        let own = std::env::current_exe().unwrap().canonicalize().unwrap();
        let list = RealSystem::default().processes().unwrap();
        assert!(!list.iter().any(|p| p.program.as_ref() == Some(&own)));
    }

    #[cfg(unix)]
    #[test]
    fn running_programs_are_listed_with_their_file() {
        let cat = Path::new("/bin/cat").canonicalize().unwrap();
        // Waits for input until it is killed.
        let mut child = Command::new(&cat)
            .arg("-u")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let list = RealSystem::default().processes().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        let found = |p: &&Process| p.program.as_ref() == Some(&cat) && p.args == ["-u"];
        assert!(list.iter().find(found).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn exit_codes_are_passed_on() {
        let command = CommandLine {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "exit $HUB_CODE".into()],
            raw_arg: None,
            env: vec![("HUB_CODE", "126".into())],
        };
        assert_eq!(RealSystem::default().run(&command).unwrap(), Some(126));
    }

    #[cfg(unix)]
    #[test]
    fn the_last_words_of_an_app_are_kept() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let output = tmp.path().join("output.txt");
        for (code, well) in [(0, true), (3, false)] {
            let program = tmp.path().join(format!("app{code}"));
            std::fs::write(
                &program,
                format!("#!/bin/sh\necho oh {code} >&2\nexit {code}\n"),
            )
            .unwrap();
            let mode = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&program, mode).unwrap();
            // Another test may be starting a program and still hold the new file open.
            let ended = loop {
                match RealSystem::default().run_app(&program, &[], Some(&output)) {
                    Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {}
                    ended => break ended.unwrap(),
                }
            };
            assert_eq!(ended, well);
            assert_eq!(
                std::fs::read_to_string(&output).unwrap(),
                format!("oh {code}\n")
            );
        }
        assert!(!RealSystem::default().system_name().is_empty());
    }
}
