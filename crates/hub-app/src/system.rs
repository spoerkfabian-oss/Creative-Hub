//! The real system: downloads, running programs, installers.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use hub_core::catalog::{AppInfo, HUB};
use hub_core::command::CommandLine;
use hub_core::release::Release;
use hub_core::running::Process;

use crate::computer::Computer;
use crate::job::{install, Installer, JobError, Progress, System};
use crate::own_update;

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
        let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::Always);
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

    fn launch(&self, program: &Path, args: &[OsString]) -> std::io::Result<()> {
        let mut run = Command::new(program);
        run.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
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
        let mut child = run.spawn()?;
        // Waited for, so no finished process is left behind.
        std::thread::spawn(move || child.wait());
        Ok(())
    }
}

impl Installer for RealSystem {
    fn install(
        &self,
        computer: &Computer,
        app: &'static AppInfo,
        release: &Release,
        progress: &Progress,
    ) -> Result<(), JobError> {
        if app.id == HUB.id {
            let exe = std::env::current_exe()
                .map_err(|e| JobError::Other(format!("The program file is unknown: {e}")))?;
            return own_update::prepare(self, computer, release, progress, &exe);
        }
        install(self, computer, app, release, progress)
    }

    fn start(&self, program: &Path) -> std::io::Result<()> {
        self.launch(program, &[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut child = Command::new(&cat).stdin(Stdio::piped()).spawn().unwrap();
        let list = RealSystem::default().processes().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(list.iter().any(|p| p.program.as_ref() == Some(&cat)));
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
}
