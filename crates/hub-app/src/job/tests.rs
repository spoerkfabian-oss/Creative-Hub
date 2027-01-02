use std::io::Write;
use std::sync::Mutex;

use hub_core::catalog::{app, AppId, HUB};
use hub_core::install::{Env, PackageSystem};
use hub_core::release::ReleaseVersion;
use sha2::{Digest, Sha256};

use super::*;
use crate::computer::OwnCopy;

/// A made-up system: `file` is what every download gives.
#[derive(Default)]
struct Fake {
    file: Vec<u8>,
    /// One list of running programs per question; the last one stays.
    running: Mutex<Vec<Vec<Process>>>,
    /// Files a setup writes.
    writes: Vec<(PathBuf, &'static str)>,
    /// Files an uninstaller deletes.
    deletes: Vec<PathBuf>,
    code: Option<i32>,
    cancel: bool,
    /// How much each download could bring at most.
    allowed: Mutex<Vec<u64>>,
    commands: Mutex<Vec<CommandLine>>,
    /// A file, and whether it was there at each command.
    watched: PathBuf,
    seen: Mutex<Vec<bool>>,
}

impl System for Fake {
    fn processes(&self) -> std::io::Result<Vec<Process>> {
        let mut lists = self.running.lock().unwrap();
        Ok(if lists.len() > 1 {
            lists.remove(0)
        } else {
            lists.first().cloned().unwrap_or_default()
        })
    }

    fn download(
        &self,
        _: &str,
        file: &Path,
        most: u64,
        progress: &Progress,
    ) -> Result<(), JobError> {
        if self.cancel {
            progress.cancel();
        }
        self.allowed.lock().unwrap().push(most);
        std::fs::write(file, &self.file).unwrap();
        progress.check()
    }

    fn run(&self, command: &CommandLine) -> std::io::Result<Option<i32>> {
        assert!(command.program.is_file(), "the setup was not downloaded");
        self.commands.lock().unwrap().push(command.clone());
        self.seen.lock().unwrap().push(self.watched.exists());
        for (file, content) in &self.writes {
            std::fs::create_dir_all(file.parent().unwrap())?;
            std::fs::write(file, content)?;
        }
        for file in &self.deletes {
            std::fs::remove_file(file)?;
        }
        Ok(self.code)
    }

    fn pause(&self) {}
}

fn sha256(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|b| format!("{b:02x}")).collect()
}

fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

struct Bench {
    tmp: tempfile::TempDir,
    computer: Computer,
    progress: Progress,
}

impl Bench {
    /// A made-up Windows computer.
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let env = Env {
            platform: Platform::Windows,
            local_app_data: Some(tmp.path().join("local")),
            program_files: None,
            package_system: PackageSystem::None,
        };
        let computer = Computer::new(
            env,
            Some(tmp.path().join("work")),
            tmp.path().join("settings.json"),
        );
        Bench {
            tmp,
            computer,
            progress: Progress::default(),
        }
    }

    fn musiton(&self, file: &str) -> PathBuf {
        self.tmp.path().join("local").join("Musiton").join(file)
    }

    fn put(&self, file: &str, content: &str) {
        let file = self.musiton(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.musiton(file)).unwrap()
    }

    fn build(&self) -> Option<u64> {
        match self.computer.detect(app(AppId::Musiton).unwrap()) {
            Installed::Installed { build, .. } => build,
            Installed::NotInstalled => panic!("not installed"),
        }
    }

    fn install(&self, fake: &Fake, release: &Release) -> Result<(), String> {
        let musiton = app(AppId::Musiton).unwrap();
        let result = install(fake, &self.computer, musiton, release, &self.progress);
        // Nothing stays behind.
        assert!(!self.tmp.path().join("work").join("musiton").exists());
        result.map_err(|e| e.to_string())
    }
}

/// Musiton build 42; every file has the checksum of `file`.
fn release(file: &[u8]) -> Release {
    let asset = |name: &str| Asset {
        name: name.to_owned(),
        url: format!(
            "https://github.com/spoerkfabian-oss/Musiton/releases/download/build-42/{name}"
        ),
        sha256: Some(sha256(file)),
        size: Some(43_000_000),
    };
    Release {
        version: ReleaseVersion {
            build: Some(42),
            semver: None,
        },
        notes: String::new(),
        assets: vec![asset("Musiton-setup.exe"), asset("Musiton-portable.zip")],
    }
}

fn running(path: PathBuf) -> Vec<Process> {
    vec![Process {
        name: "Musiton.exe".to_owned(),
        program: Some(path),
        args: Vec::new(),
    }]
}

#[test]
fn a_fresh_install_runs_the_setup_and_remembers_the_build() {
    let bench = Bench::new();
    let fake = Fake {
        file: b"setup".to_vec(),
        writes: vec![(bench.musiton("Musiton.exe"), "new")],
        code: Some(0),
        ..Fake::default()
    };
    bench.install(&fake, &release(b"setup")).unwrap();
    let commands = fake.commands.lock().unwrap();
    assert_eq!(commands[0].args, ["/P"]);
    assert_eq!(commands[0].raw_arg, None);
    assert_eq!(bench.build(), Some(42));
    assert_eq!(bench.progress.stage(), Stage::Installing);
}

#[test]
fn an_older_build_without_a_build_file_is_recognised() {
    for setup in [false, true] {
        let bench = Bench::new();
        bench.put("Musiton.exe", "newer program");
        bench.put("build.txt", "43");
        if setup {
            bench.put("uninstall.exe", "x");
        }
        let file = zip_of(&[("Musiton.exe", "older")]);
        let release = release(&file);
        let mut fake = Fake {
            file,
            code: Some(0),
            ..Fake::default()
        };
        if setup {
            // A setup that says it worked but changed nothing is still noticed.
            let error = bench.install(&fake, &release).unwrap_err();
            assert!(error.contains("build 43 is still"), "{error}");
            fake.writes = vec![(bench.musiton("Musiton.exe"), "older")];
        }
        let again = Bench {
            progress: Progress::default(),
            ..bench
        };
        again.install(&fake, &release).unwrap();
        assert_eq!(again.build(), Some(42));
    }
}

#[test]
fn a_timesaver_that_only_measures_ends_before_its_files_are_replaced() {
    let mut bench = Bench::new();
    bench.computer.dirs.state = Some(bench.tmp.path().to_owned());
    let off = bench.tmp.path().join("TimesaverRecordings/collect.off");
    let timesaver = app(AppId::Timesaver).unwrap();
    let dir = bench.tmp.path().join("local").join("Timesaver");
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("Timesaver.exe");
    for file in ["Timesaver.exe", "uninstall.exe"] {
        std::fs::write(dir.join(file), "x").unwrap();
    }
    std::fs::write(dir.join("build.txt"), measure::SINCE.to_string()).unwrap();
    let process = |args: &[&str]| Process {
        name: "Timesaver.exe".to_owned(),
        program: Some(program.clone()),
        args: args.iter().map(Into::into).collect(),
    };
    let fake = |args: &[&str]| Fake {
        running: Mutex::new(vec![vec![process(args)]]),
        code: Some(0),
        ..Fake::default()
    };
    // Whoever waits for a closed window need not wait for the measuring.
    assert!(closed(&fake(&["--collect"]), &bench.computer, timesaver));
    assert!(!closed(&fake(&[]), &bench.computer, timesaver));

    // It did not end: nothing is changed, and nothing waits for a window to be closed.
    let stop = measure::stop(program.clone());
    let stuck = fake(&["--collect"]);
    let error = remove(&stuck, &bench.computer, timesaver).unwrap_err();
    assert!(error.to_string().contains("still measures"), "{error}");
    assert_eq!(*stuck.commands.lock().unwrap(), vec![stop.clone()]);

    // It ends a moment after the command.
    let ends = || Fake {
        file: b"setup".to_vec(),
        running: Mutex::new(vec![vec![process(&["--collect"])], Vec::new()]),
        code: Some(0),
        watched: off.clone(),
        ..Fake::default()
    };
    let fake = ends();
    let _ = remove(&fake, &bench.computer, timesaver);
    let commands = fake.commands.lock().unwrap();
    assert_eq!(commands[0], stop);
    assert!(commands[1].program.ends_with("uninstall.exe"));
    // Meanwhile no app that opens can start it again; afterwards it may go on.
    assert_eq!(*fake.seen.lock().unwrap(), [true, true]);
    assert!(!off.exists());

    let mut release = release(b"setup");
    release.assets[0].name = "Timesaver-setup.exe".to_owned();
    release.assets[0].url = release.assets[0].url.replace("Musiton", "Timesaver");
    let fake = ends();
    let _ = install(&fake, &bench.computer, timesaver, &release, &bench.progress);
    let commands = fake.commands.lock().unwrap();
    // Before the download, and again after it.
    assert_eq!(commands[..2], [stop.clone(), stop]);
    assert!(commands[2].program.ends_with("Timesaver-setup.exe"));
    assert_eq!(*fake.seen.lock().unwrap(), [false, true, true]);
    assert!(!off.exists());
}

#[test]
fn a_removal_leaves_only_the_users_files() {
    for song in [None, Some("song.musiton")] {
        let bench = Bench::new();
        let files = ["Musiton.exe", "uninstall.exe"].into_iter().chain(song);
        files.for_each(|file| bench.put(file, "x"));
        let fake = Fake {
            deletes: vec![bench.musiton("Musiton.exe")],
            code: Some(0),
            ..Fake::default()
        };
        let musiton = app(AppId::Musiton).unwrap();
        remove(&fake, &bench.computer, musiton).unwrap();
        assert_eq!(bench.computer.detect(musiton), Installed::NotInstalled);
        assert!(!bench.musiton("uninstall.exe").exists());
        let dir = bench.musiton("");
        assert_eq!(dir.exists(), song.is_some());
        assert!(song.is_none_or(|song| dir.join(song).is_file()));
    }
}

#[test]
fn a_removal_that_may_not_or_does_not_happen_changes_nothing() {
    let bench = Bench::new();
    let musiton = app(AppId::Musiton).unwrap();
    let attempt = |fake: &Fake| {
        let result = remove(fake, &bench.computer, musiton);
        let ran = !fake.commands.lock().unwrap().is_empty();
        (result.unwrap_err().to_string(), ran)
    };
    bench.put("Musiton.exe", "x");
    // A portable copy has no uninstaller, and the user's files may lie in it.
    let (text, ran) = attempt(&Fake::default());
    assert!(text.contains("cannot remove") && !ran, "{text}");
    bench.put("uninstall.exe", "x");
    let (text, ran) = attempt(&Fake {
        running: Mutex::new(vec![running(bench.musiton("Musiton.exe"))]),
        ..Fake::default()
    });
    assert!(text.contains("close Musiton.exe") && !ran, "{text}");
    for (code, says) in [(Some(2), "code 2"), (Some(0), "still there")] {
        let (text, ran) = attempt(&Fake {
            code,
            ..Fake::default()
        });
        assert!(text.contains(says) && ran, "{text}");
    }
    assert!(bench.musiton("uninstall.exe").exists());
}

#[test]
fn a_portable_copy_gets_new_files_and_keeps_the_users() {
    let bench = Bench::new();
    bench.put("Musiton.exe", "old");
    bench.put("build.txt", "41");
    bench.put("song.musiton", "mine");
    let file = zip_of(&[("Musiton.exe", "new"), ("build.txt", "42\n")]);
    let release = release(&file);
    let fake = Fake {
        file,
        ..Fake::default()
    };
    bench.install(&fake, &release).unwrap();
    assert_eq!(bench.read("Musiton.exe"), "new");
    assert_eq!(bench.read("song.musiton"), "mine");
    assert_eq!(bench.build(), Some(42));
}

#[test]
fn a_chosen_folder_is_replaced_only_with_the_users_word() {
    let bench = Bench::new();
    bench.put("Musiton.exe", "own build");
    let file = zip_of(&[("Musiton.exe", "new")]);
    let release = release(&file);
    let fake = Fake {
        file,
        ..Fake::default()
    };
    let dir = bench.tmp.path().join("local").join("Musiton");
    let change = |f: &dyn Fn(&mut hub_core::settings::Settings)| {
        bench.computer.store().change(|s| f(s)).unwrap();
    };
    change(&|s| s.set_folder(AppId::Musiton, dir.clone()));
    let error = bench.install(&fake, &release).unwrap_err();
    assert!(error.contains("may not be replaced"), "{error}");
    assert_eq!(bench.read("Musiton.exe"), "own build");
    change(&|s| s.agree_to_folder(AppId::Musiton, &dir));
    bench.install(&fake, &release).unwrap();
    assert_eq!(bench.read("Musiton.exe"), "new");
}

#[test]
fn a_folder_chosen_during_the_job_gets_no_record() {
    let bench = Bench::new();
    bench.put("Musiton.exe", "own build");
    let dir = bench.tmp.path().join("local").join("Musiton");
    let mut store = bench.computer.store();
    store
        .change(|s| s.set_folder(AppId::Musiton, dir.clone()))
        .unwrap();
    drop(store);
    let musiton = app(AppId::Musiton).unwrap();
    confirm(&bench.computer, musiton, &release(b""), None).unwrap();
    assert_eq!(bench.build(), None);
    confirm(&bench.computer, musiton, &release(b""), Some(&dir)).unwrap();
    assert_eq!(bench.build(), Some(42));
}

#[test]
fn a_running_app_is_never_replaced() {
    let bench = Bench::new();
    bench.put("Musiton.exe", "old");
    let file = zip_of(&[("Musiton.exe", "new")]);
    let release = release(&file);
    let open = || running(bench.musiton("Musiton.exe"));
    // Open from the start, and opened during the download.
    for lists in [vec![open()], vec![Vec::new(), open()]] {
        let fake = Fake {
            file: file.clone(),
            running: Mutex::new(lists),
            ..Fake::default()
        };
        let error = bench.install(&fake, &release).unwrap_err();
        assert!(error.contains("close Musiton.exe"), "{error}");
        assert_eq!(bench.read("Musiton.exe"), "old");
    }
}

#[test]
fn a_setup_never_meets_a_running_copy_elsewhere() {
    let bench = Bench::new();
    let fake = || Fake {
        file: b"setup".to_vec(),
        running: Mutex::new(vec![running(PathBuf::from("D:/Other/Musiton.exe"))]),
        ..Fake::default()
    };
    // Neither a fresh install nor the update of another copy.
    for _ in 0..2 {
        let fake = fake();
        let error = bench.install(&fake, &release(b"setup")).unwrap_err();
        assert!(error.contains("close Musiton.exe"), "{error}");
        assert!(fake.commands.lock().unwrap().is_empty());
        bench.put("Musiton.exe", "old");
        bench.put("uninstall.exe", "");
    }
}

#[cfg(unix)]
#[test]
fn a_running_app_behind_a_link_is_found() {
    let bench = Bench::new();
    let real = bench.tmp.path().join("real");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::write(real.join("Musiton.exe"), "old").unwrap();
    std::fs::create_dir_all(bench.tmp.path().join("local")).unwrap();
    let link = bench.tmp.path().join("local").join("Musiton");
    std::os::unix::fs::symlink(&real, link).unwrap();
    let real = real.canonicalize().unwrap();
    let fake = Fake {
        running: Mutex::new(vec![running(real.join("Musiton.exe"))]),
        ..Fake::default()
    };
    let error = bench.install(&fake, &release(b"zip")).unwrap_err();
    assert!(error.contains("close Musiton.exe"), "{error}");
}

/// A recording in memory.
#[derive(Clone, Default)]
struct Recording(std::sync::Arc<Mutex<Vec<u8>>>);

impl Write for Recording {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_steps_of_an_install_are_in_the_recording() {
    let bench = Bench::new();
    let fake = Fake {
        file: b"setup".to_vec(),
        writes: vec![
            (bench.musiton("Musiton.exe"), "new"),
            (bench.musiton("build.txt"), "42\n"),
        ],
        code: Some(0),
        ..Fake::default()
    };
    let recording = Recording::default();
    let session =
        trace_client::Session::start_with(recording.clone(), trace_client::Config::default())
            .unwrap();
    session.handle().register_thread("Install Musiton");
    bench.install(&fake, &release(b"setup")).unwrap();
    session.finish().unwrap();

    let bytes = recording.0.lock().unwrap();
    let mut reader = trace_format::TraceReader::new(bytes.as_slice()).unwrap();
    let (mut names, mut steps) = (std::collections::HashMap::new(), Vec::new());
    while let Some(chunk) = reader.next_chunk().unwrap() {
        match chunk {
            trace_format::Chunk::Strings(texts) => {
                names.extend(texts.into_iter().map(|t| (t.id, t.text)));
            }
            trace_format::Chunk::Events(block) => {
                for event in block.events {
                    if let trace_format::EventKind::ZoneBegin { name } = event.kind {
                        steps.push(names[&name].clone());
                    }
                }
            }
            _ => {}
        }
    }
    assert_eq!(
        steps,
        [
            "List running programs",
            "Download",
            "Check download",
            "List running programs",
            "Run installer",
        ]
    );
}

#[test]
fn a_damaged_download_changes_nothing() {
    let bench = Bench::new();
    bench.put("Musiton.exe", "old");
    let fake = Fake {
        file: b"something else".to_vec(),
        ..Fake::default()
    };
    let error = bench.install(&fake, &release(b"zip")).unwrap_err();
    assert!(error.contains("checksum"), "{error}");
    assert_eq!(bench.read("Musiton.exe"), "old");
}

#[test]
fn without_a_checksum_nothing_is_downloaded() {
    let bench = Bench::new();
    let mut release = release(b"setup");
    for asset in &mut release.assets {
        asset.sha256 = None;
    }
    let error = bench.install(&Fake::default(), &release).unwrap_err();
    assert!(error.contains("no checksum"), "{error}");
}

#[test]
fn cancelling_stops_before_the_installation() {
    let bench = Bench::new();
    let fake = Fake {
        file: b"setup".to_vec(),
        cancel: true,
        ..Fake::default()
    };
    let mut release = release(b"setup");
    for size in [Some(5), None] {
        release.assets.iter_mut().for_each(|a| a.size = size);
        let error = bench.install(&fake, &release).unwrap_err();
        assert_eq!(error, "Cancelled");
    }
    assert_eq!(*fake.allowed.lock().unwrap(), [5, MAX_DOWNLOAD]);
    assert!(fake.commands.lock().unwrap().is_empty());
}

#[test]
fn a_setup_that_did_not_do_its_work_is_reported() {
    let bench = Bench::new();
    let fake = |code| Fake {
        file: b"setup".to_vec(),
        code,
        ..Fake::default()
    };
    let run = |code| {
        let bench = Bench {
            progress: Progress::default(),
            ..Bench::new()
        };
        bench.install(&fake(code), &release(b"setup")).unwrap_err()
    };
    assert!(run(Some(2)).contains("code 2"));
    assert!(run(None).contains("stopped"));
    assert!(run(Some(0)).contains("not found"));

    bench.put("Musiton.exe", "old");
    bench.put("uninstall.exe", "");
    bench.put("build.txt", "41");
    let error = bench
        .install(&fake(Some(0)), &release(b"setup"))
        .unwrap_err();
    assert!(error.contains("build 41 is still"), "{error}");
}

/// Runs a Windows update of the hub `running` (a file name) in a folder of its own, which
/// also holds the uninstaller of something else; gives the folder too.
fn update_hub(running: &str, fake: &Fake) -> (Result<(), JobError>, String, bool) {
    let mut bench = Bench::new();
    let dir = bench.tmp.path().join("Downloads");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("creative-hub.exe"), "old").unwrap();
    std::fs::write(dir.join("uninstall.exe"), "").unwrap();
    let hub = OwnCopy {
        program: dir.join(running),
        build: 11,
    };
    bench.computer = bench.computer.with_hub(Some(hub));
    let mut release = release(&fake.file);
    for asset in &mut release.assets {
        asset.name = asset.name.replace("Musiton", "CreativeHub");
        asset.url = asset.url.replace("/Musiton/", "/Creative-Hub/");
    }
    let result = install(fake, &bench.computer, &HUB, &release, &bench.progress);
    let program = std::fs::read_to_string(dir.join("creative-hub.exe")).unwrap();
    (result, program, fake.commands.lock().unwrap().is_empty())
}

#[test]
fn the_hub_replaces_its_own_files_without_a_setup() {
    let fake = Fake {
        file: zip_of(&[("creative-hub.exe", "new"), ("build.txt", "42")]),
        ..Fake::default()
    };
    let (result, program, no_setup) = update_hub("creative-hub.exe", &fake);
    result.unwrap();
    assert_eq!((program.as_str(), no_setup), ("new", true));
}

#[test]
fn a_renamed_hub_is_left_alone() {
    let fake = Fake {
        file: zip_of(&[("creative-hub.exe", "new"), ("build.txt", "42")]),
        ..Fake::default()
    };
    let (result, program, no_setup) = update_hub("creative-hub (1).exe", &fake);
    assert!(result.is_err());
    assert_eq!((program.as_str(), no_setup), ("old", true));
}

#[test]
fn one_hub_installs_at_a_time() {
    let bench = Bench::new();
    drop(bench.computer.lock_work_dir().unwrap().unwrap());
    let other = std::fs::File::open(bench.tmp.path().join("work/lock")).unwrap();
    other.lock().unwrap();
    let error = bench
        .install(&Fake::default(), &release(b"setup"))
        .unwrap_err();
    assert!(error.contains("Another Creative Hub"), "{error}");
}

#[test]
fn a_job_is_cancelled_or_installs_never_both() {
    let progress = Progress::default();
    progress.begin_install(false).unwrap();
    progress.cancel();
    progress.check().unwrap();
    let progress = Progress::default();
    progress.cancel();
    assert!(progress.begin_install(false).is_err());
    assert_eq!(progress.stage(), Stage::Downloading);
}
