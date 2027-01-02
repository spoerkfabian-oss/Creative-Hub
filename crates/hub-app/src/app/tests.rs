use hub_core::backup::{Contents, UserDirs};
use hub_core::catalog::AppInfo;
use hub_core::install::{Env, InstallKind};
use hub_core::prefs::{CheckEvery, Mode};

use super::*;
use crate::computer::OwnCopy;
use crate::job::JobError;
use crate::view::tests::{env, portable, release, APP};

/// Never answers with anything but "no release yet"; installs nothing.
struct Nothing;

impl ReleaseSource for Nothing {
    fn latest(&self, _repo: &str) -> Result<Release, FetchError> {
        Err(FetchError::NoRelease)
    }

    fn all(&self, _repo: &str) -> Result<Vec<Release>, FetchError> {
        Ok([42, 41, 40].map(|b| release(Some(b), None)).to_vec())
    }
}

impl Installer for Nothing {
    fn install(
        &self,
        _: &Computer,
        app: &'static AppInfo,
        _: &Release,
        progress: &Progress,
    ) -> Result<(), JobError> {
        progress.begin_install(false)?;
        if app.id == AppId::Hub {
            return Ok(());
        }
        Err(JobError::Running("Musiton.exe".to_owned()))
    }

    fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
        Ok(())
    }

    fn start(&self, program: &Path) -> std::io::Result<()> {
        if program.ends_with("creative-hub.exe") {
            return Ok(());
        }
        Err(std::io::Error::other("no"))
    }

    fn run_app(&self, program: &Path, _: &[OsString], _: Option<&Path>) -> std::io::Result<bool> {
        self.start(program).map(|()| false)
    }

    fn system_name(&self) -> String {
        "Test OS".to_owned()
    }

    fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
        true
    }

    fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn tell(&self, _: &str, _: &str) {}
}

/// Installs without a problem.
struct Works;

impl Installer for Works {
    fn install(
        &self,
        _: &Computer,
        _: &'static AppInfo,
        _: &Release,
        _: &Progress,
    ) -> Result<(), JobError> {
        Ok(())
    }

    fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
        Ok(())
    }

    fn start(&self, _: &Path) -> std::io::Result<()> {
        Ok(())
    }

    fn run_app(&self, program: &Path, _: &[OsString], _: Option<&Path>) -> std::io::Result<bool> {
        self.start(program).map(|()| false)
    }

    fn system_name(&self) -> String {
        "Test OS".to_owned()
    }

    fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
        true
    }

    fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn tell(&self, _: &str, _: &str) {}
}

/// Hands on what is told on the desktop.
struct Teller(mpsc::Sender<String>);

impl Installer for Teller {
    fn install(
        &self,
        _: &Computer,
        _: &'static AppInfo,
        _: &Release,
        _: &Progress,
    ) -> Result<(), JobError> {
        Err(JobError::Cancelled)
    }

    fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
        Ok(())
    }

    fn start(&self, _: &Path) -> std::io::Result<()> {
        Ok(())
    }

    fn run_app(&self, program: &Path, _: &[OsString], _: Option<&Path>) -> std::io::Result<bool> {
        self.start(program).map(|()| false)
    }

    fn system_name(&self) -> String {
        "Test OS".to_owned()
    }

    fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
        true
    }

    fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn tell(&self, title: &str, _: &str) {
        self.0.send(title.to_owned()).unwrap();
    }
}

/// A window with one card, Musiton, installed with build 41 while 42 is out.
fn app(tmp: &tempfile::TempDir) -> HubApp {
    let settings = tmp.path().join("settings.json");
    let services = Services {
        source: Arc::new(Nothing),
        computer: Arc::new(Computer::new(env(), None, settings)),
        installer: Arc::new(Nothing),
        pick_folder: Arc::new(|_| None),
    };
    let mut app = HubApp::new(services, egui::Context::default());
    app.cards = vec![AppCard {
        info: &APP,
        installed: Some(portable(Some(41))),
        latest: Some(Ok(release(Some(42), None))),
        message: Some("old".to_owned()),
        asking: None,
        builds: None,
        skipped: None,
        closing: None,
        report: None,
        auto: false,
    }];
    // The results of the first check are not wanted here.
    let (tx, rx) = mpsc::channel();
    app.reply.tx = tx;
    app.rx = rx;
    app.unanswered = 0;
    app
}

/// Waits for the next result and takes it in.
fn take_next(app: &mut HubApp) {
    let msg = app.rx.recv().unwrap();
    app.reply.tx.send(msg).unwrap();
    app.drain();
}

#[test]
fn refresh_sets_every_card_back_to_checking() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.notice = Some("old".to_owned());
    app.execute(Action::Refresh);
    let card = &app.cards[0];
    assert!(card.installed.is_none() && card.latest.is_none());
    assert_eq!((&card.message, &app.notice), (&None, &None));
}

#[test]
fn a_job_runs_alone_and_its_problem_lands_on_the_card() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.execute(Action::Update(AppId::Musiton));
    assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Musiton));
    assert_eq!(app.cards[0].message, None);
    // Neither a check nor a second job starts meanwhile.
    let progress = app.job.as_ref().unwrap().1.clone();
    app.execute(Action::Refresh);
    app.execute(Action::Install(AppId::Musiton));
    assert!(app.cards[0].latest.is_some());
    assert!(Arc::ptr_eq(&progress, &app.job.as_ref().unwrap().1));
    while app.job.is_some() {
        take_next(&mut app);
    }
    assert_eq!(app.cards[0].closing.as_deref(), Some("Musiton.exe"));
}

#[test]
fn a_program_that_does_not_start_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.execute(Action::Start(AppId::Musiton));
    take_next(&mut app);
    let message = app.cards[0].message.as_deref();
    assert_eq!(message, Some("The app could not be started: no"));
}

#[test]
fn a_chosen_folder_is_updated_only_after_the_answer() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    let dir = tmp.path().join("own");
    let chosen = Installed::Installed {
        dir: dir.clone(),
        build: Some(41),
        kind: InstallKind::ChosenFolder,
    };
    app.cards[0].installed = Some(chosen);
    let computer = app.services.computer.clone();
    computer.store().change(|s| s.set_folder(id, dir)).unwrap();

    app.execute(Action::UpdateAll);
    app.execute(Action::Update(id));
    assert!(app.job.is_none() && app.cards[0].asking == Some(Question::Replace));
    app.execute(Action::Decline(id));
    assert_eq!(app.cards[0].asking, None);

    app.execute(Action::Update(id));
    app.execute(Action::ConfirmUpdate(id));
    assert_eq!(app.cards[0].asking, None);
    while app.job.is_some() {
        take_next(&mut app);
    }
    assert!(computer.store().settings().folder_agreed(id));
}

#[test]
fn an_app_is_removed_only_after_the_answer() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    let remove = [Action::Remove(id), Action::ConfirmRemove(id)];
    // A portable copy is not removed at all.
    remove.iter().for_each(|action| app.execute(action.clone()));
    assert!(app.job.is_none());
    app.cards[0].asking = None;
    app.cards[0].installed = Some(Installed::Installed {
        dir: tmp.path().to_path_buf(),
        build: Some(41),
        kind: InstallKind::Setup,
    });
    app.execute(Action::ConfirmRemove(id));
    assert!(app.job.is_none(), "nobody asked");
    remove.iter().for_each(|action| app.execute(action.clone()));
    assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Removing));
    // The window stays open, and nothing else starts. The answer waits until then.
    let answers = std::mem::replace(&mut app.rx, mpsc::channel().1);
    let commands = minimized_round(&mut app, true);
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    app.rx = answers;
    while app.job.is_some() {
        take_next(&mut app);
    }
    assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
    assert_eq!(app.cards[0].message, None);
}

/// Runs what waits for the background until no job runs.
fn finish(app: &mut HubApp) {
    while app.job.is_some() {
        take_next(app);
    }
}

#[test]
fn an_install_goes_on_when_the_app_is_closed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    for older in [false, true] {
        app.services.installer = Arc::new(Nothing);
        if older {
            app.execute(Action::ShowOlder(id));
            take_next(&mut app);
            app.execute(Action::InstallOlder(id, 40));
        } else {
            app.execute(Action::Update(id));
        }
        finish(&mut app);
        assert_eq!(app.cards[0].closing.as_deref(), Some("Musiton.exe"));
        assert_eq!(app.cards[0].message, None);
        app.cards[0].installed = Some(portable(Some(41)));

        app.services.installer = Arc::new(Works);
        app.reply.tx.send(Msg::Closed(id, false)).unwrap();
        app.drain();
        assert!(app.job.is_none(), "still open");
        // "Update all" does not take the place of what waits.
        app.execute(Action::UpdateAll);
        assert!(app.job.is_none());
        // Nor does an open question count as a yes.
        app.cards[0].asking = Some(Question::Replace);
        app.reply.tx.send(Msg::Closed(id, true)).unwrap();
        app.drain();
        assert!(app.job.is_none() && app.pending.len() == 1);
        app.cards[0].asking = None;
        app.reply.tx.send(Msg::Closed(id, true)).unwrap();
        app.drain();
        assert!(app.pending.is_empty() && app.cards[0].closing.is_none());
        finish(&mut app);
        // The job looked at the computer again, so it ran.
        assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
        assert_eq!(app.cards[0].message, None);
        assert_eq!(app.cards[0].skipped, older.then_some(42));
        app.cards[0].installed = Some(portable(Some(41)));
    }
}

#[test]
fn a_waiting_install_can_be_cancelled() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    app.execute(Action::Update(id));
    finish(&mut app);
    assert_eq!(app.pending.len(), 1);
    // The look finds the app gone: there is nothing left to update.
    app.look_for_closed(app.next_look);
    while !app.pending.is_empty() {
        take_next(&mut app);
    }
    assert!(app.job.is_none() && app.cards[0].closing.is_none());

    app.cards[0].installed = Some(portable(Some(41)));
    app.execute(Action::Update(id));
    finish(&mut app);
    app.execute(Action::Cancel(id));
    assert!(app.pending.is_empty() && app.cards[0].closing.is_none());
    app.reply.tx.send(Msg::Closed(id, true)).unwrap();
    app.drain();
    assert!(app.job.is_none());
}

#[test]
fn a_report_is_shown_and_copied() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    app.services.installer = Arc::new(Works);
    // It ends with an error; the card says so.
    app.execute(Action::Start(id));
    take_next(&mut app);
    let message = "Musiton ended with an error";
    assert_eq!(app.cards[0].message.as_deref(), Some(message));
    app.execute(Action::ShowReport(id));
    assert_eq!(app.cards[0].asking, Some(Question::Report));
    take_next(&mut app);
    let report = app.cards[0].report.clone().unwrap();
    assert!(report.contains(message) && report.contains("System: Test OS"));
    app.execute(Action::CopyReport(id));
    assert_eq!((app.cards[0].asking, &app.cards[0].report), (None, &None));
    assert!(app.notice.is_some());
}

#[test]
fn a_build_is_installed_by_itself_only_once() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    app.unanswered = 0;
    app.update_by_itself();
    assert!(app.job.is_none(), "not chosen");
    app.execute(Action::ChangeAuto(id));
    app.update_by_itself();
    assert!(app.job.is_some());
    finish(&mut app);
    app.cards[0].installed = Some(portable(Some(41)));
    app.execute(Action::Cancel(id));
    app.update_by_itself();
    assert!(app.job.is_none(), "the user cancelled it");
    app.cards[0].latest = Some(Ok(release(Some(43), None)));
    app.update_by_itself();
    assert!(app.job.is_some(), "a newer build");
    finish(&mut app);
    while !app.services.computer.store().settings().auto(id) {
        std::thread::yield_now();
    }
}

#[test]
fn a_removed_app_does_not_come_back_by_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.cards[0].auto = true;
    // Nothing is installed on this computer any more, although the card still says so.
    let next = app.next_check().unwrap();
    app.check_again(next);
    let source = crate::view::tests::release(Some(43), None);
    let id = AppId::Musiton;
    while app.unanswered > 0 {
        take_next(&mut app);
    }
    assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
    app.cards[0].latest = Some(Ok(source));
    app.update_by_itself();
    assert!(app.job.is_none() && !app.tried.contains_key(&id));
}

#[test]
fn a_cancelled_update_does_not_start_by_itself() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    app.execute(Action::Update(id));
    finish(&mut app);
    app.cards[0].installed = Some(portable(Some(41)));
    app.execute(Action::ChangeAuto(id));
    assert_eq!(
        app.pending.len(),
        1,
        "the user's own update goes on waiting"
    );
    app.execute(Action::Cancel(id));
    app.update_by_itself();
    assert!(app.job.is_none() && app.pending.is_empty());
}

#[test]
fn switching_automatic_updates_off_stops_the_waiting_one() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    app.execute(Action::ChangeAuto(id));
    app.tell_news(&egui::Context::default());
    assert!(app.known.is_empty(), "it will be updated without a click");
    app.update_by_itself();
    finish(&mut app);
    assert!(app.pending[0].auto);
    app.cards[0].installed = Some(portable(Some(41)));
    app.tell_news(&egui::Context::default());
    assert_eq!(app.known.get(&id), Some(&42), "it did not work: told");
    app.execute(Action::ChangeAuto(id));
    assert!(app.pending.is_empty() && app.cards[0].closing.is_none());
}

#[test]
fn a_refused_install_is_not_started_again_after_a_restart() {
    /// The user refuses the password.
    struct Refused;
    impl Installer for Refused {
        fn install(
            &self,
            _: &Computer,
            _: &'static AppInfo,
            _: &Release,
            progress: &Progress,
        ) -> Result<(), JobError> {
            progress.begin_install(true)?;
            Err(JobError::Other("refused".to_owned()))
        }
        fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
            Ok(())
        }
        fn start(&self, _: &Path) -> std::io::Result<()> {
            Ok(())
        }
        fn run_app(&self, _: &Path, _: &[OsString], _: Option<&Path>) -> std::io::Result<bool> {
            Ok(true)
        }
        fn system_name(&self) -> String {
            String::new()
        }
        fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
            true
        }
        fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn measure(&self, _: &Path, _: bool) -> std::io::Result<()> {
            Ok(())
        }

        fn tell(&self, _: &str, _: &str) {}
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut first = app(&tmp);
    first.services.installer = Arc::new(Refused);
    first.execute(Action::Update(AppId::Musiton));
    finish(&mut first);
    let again = app(&tmp);
    assert_eq!(again.tried.get(&AppId::Musiton), Some(&42));
}

#[test]
fn missed_builds_are_asked_for_once() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.ask_for_missed();
    assert!(app.listed.is_empty(), "41 to 42 misses nothing");
    app.cards[0].installed = Some(portable(Some(39)));
    app.ask_for_missed();
    take_next(&mut app);
    assert_eq!(app.cards[0].builds.as_ref().map(Vec::len), Some(3));
    let newest = || Msg::Latest(AppId::Musiton, Ok(release(Some(42), None)));
    app.reply.tx.send(newest()).unwrap();
    app.drain();
    assert_eq!(app.listed.len(), 1, "they are known");
    // After a failed answer only the next check asks again.
    app.cards[0].builds = None;
    app.ask_for_missed();
    assert!(app.rx.try_recv().is_err());
    app.reply.tx.send(newest()).unwrap();
    app.drain();
    assert!(app.listed.is_empty());
}

#[test]
fn the_chosen_apps_are_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    app.services.installer = Arc::new(Works);
    app.cards[0].installed = Some(Installed::NotInstalled);
    app.execute(Action::ChooseApps);
    assert_eq!(app.chosen.as_deref(), Some(&[id][..]));
    app.execute(Action::Choose(id));
    assert_eq!(app.chosen.as_deref(), Some(&[][..]));
    app.execute(Action::Choose(id));
    app.execute(Action::InstallChosen);
    assert!(app.chosen.is_none() && app.job.is_some());
    finish(&mut app);
    assert_eq!(app.notice.as_deref(), Some("1 app installed"));
}

#[test]
fn after_going_back_the_newest_build_is_left_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let id = AppId::Musiton;
    app.services.installer = Arc::new(Works);
    app.execute(Action::InstallOlder(id, 40));
    assert!(app.job.is_none(), "the builds are not known yet");
    app.execute(Action::ShowOlder(id));
    take_next(&mut app);
    app.execute(Action::InstallOlder(id, 42));
    assert!(app.job.is_none(), "not an older one");
    app.execute(Action::InstallOlder(id, 40));
    while app.job.is_some() {
        take_next(&mut app);
    }
    assert_eq!(app.cards[0].skipped, Some(42));
    app.cards[0].installed = Some(portable(Some(40)));
    app.execute(Action::UpdateAll);
    assert!(app.job.is_none());
    // It is remembered, and a click on the card's own button still updates.
    let settings = tmp.path().join("settings.json");
    let store = hub_core::settings::Store::load(settings);
    assert_eq!(store.settings().skipped(id), Some(42));
    app.execute(Action::Update(id));
    assert!(app.job.is_some());
}

#[test]
fn only_an_open_list_without_builds_can_fail() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let mut fail = |asking, builds: Option<Vec<Release>>| {
        app.cards[0].asking = asking;
        app.cards[0].builds = builds;
        app.cards[0].message = None;
        let msg = Msg::Builds(AppId::Musiton, Err(FetchError::RateLimited));
        app.reply.tx.send(msg).unwrap();
        app.drain();
        (app.cards[0].asking, app.cards[0].message.is_some())
    };
    let older = Some(Question::Older);
    assert_eq!(fail(older, None), (None, true));
    assert_eq!(fail(older, Some(Vec::new())), (older, false));
    assert_eq!(fail(None, None), (None, false));
}

#[test]
fn the_chosen_look_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    assert_eq!(app.reply.ctx.theme(), egui::Theme::Dark);
    let light = Prefs {
        mode: Mode::Light,
        ..Prefs::default()
    };
    app.execute(Action::SetPrefs(light));
    assert_eq!(app.reply.ctx.theme(), egui::Theme::Light);
    while app.services.computer.store().settings().prefs() != light {
        std::thread::yield_now();
    }

    let again = HubApp::new(app.services, egui::Context::default());
    assert_eq!(again.reply.ctx.theme(), egui::Theme::Light);
}

#[test]
fn the_settings_page_opens_counts_and_copies() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.execute(Action::OpenSettings(Page::Storage));
    assert_eq!(app.place, Place::Settings(Page::Storage));
    take_next(&mut app);
    assert_eq!(app.space.as_ref().map(|s| s.downloads), Some(0));
    app.execute(Action::DeleteDownloads);
    assert!(app.space.is_none());
    take_next(&mut app);
    assert!(app.space.is_some());
    app.execute(Action::CopyOverview);
    take_next(&mut app);
    assert_eq!(app.notice.as_deref(), Some(COPIED));
    app.execute(Action::GoBack);
    assert_eq!(app.place, Place::Apps);
}

/// Hands on what is started, and with what.
struct Starts(mpsc::Sender<(PathBuf, Vec<OsString>)>);

impl Installer for Starts {
    fn install(
        &self,
        _: &Computer,
        _: &'static AppInfo,
        _: &Release,
        _: &Progress,
    ) -> Result<(), JobError> {
        Ok(())
    }

    fn remove(&self, _: &Computer, _: &'static AppInfo) -> Result<(), JobError> {
        Ok(())
    }

    fn start(&self, _: &Path) -> std::io::Result<()> {
        Ok(())
    }

    fn run_app(
        &self,
        program: &Path,
        args: &[OsString],
        _: Option<&Path>,
    ) -> std::io::Result<bool> {
        self.0.send((program.to_owned(), args.to_vec())).unwrap();
        Ok(true)
    }

    fn system_name(&self) -> String {
        "Test OS".to_owned()
    }

    fn closed(&self, _: &Computer, _: &AppInfo) -> bool {
        true
    }

    fn start_with_computer(&self, _: &Path, _: bool) -> std::io::Result<()> {
        Ok(())
    }

    fn measure(&self, program: &Path, on: bool) -> std::io::Result<()> {
        let args = vec![on.to_string().into()];
        self.0.send((program.to_owned(), args)).unwrap();
        Ok(())
    }

    fn tell(&self, _: &str, _: &str) {}
}

#[test]
fn ungine_starts_with_its_terrain_window() {
    let tmp = tempfile::tempdir().unwrap();
    let (tx, started) = mpsc::channel();
    let mut app = app(&tmp);
    app.services.installer = Arc::new(Starts(tx));
    app.cards = vec![AppCard {
        installed: Some(portable(Some(77))),
        ..AppCard::checking(hub_core::catalog::app(AppId::Ungine).unwrap())
    }];
    app.execute(Action::OpenTerrain);
    let (program, args) = started.recv().unwrap();
    assert!(program.ends_with("UngineEditor.exe"), "{program:?}");
    assert_eq!(args, ["--window", "terrain"]);
}

#[test]
fn timesaver_measures_as_long_as_the_user_wants_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("Timesaver");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("Timesaver.exe"), "").unwrap();
    std::fs::write(dir.join("build.txt"), measure::SINCE.to_string()).unwrap();
    let env = Env {
        local_app_data: Some(tmp.path().to_owned()),
        ..env()
    };
    let mut dirs = UserDirs::none(Platform::Windows);
    dirs.state = Some(tmp.path().to_owned());
    let settings = tmp.path().join("settings.json");
    let computer = Computer::new(env, None, settings).with_user(dirs, || 0);
    let (tx, started) = mpsc::channel();
    let mut app = app(&tmp);
    app.services.computer = Arc::new(computer);
    app.services.installer = Arc::new(Starts(tx));
    let timesaver = hub_core::catalog::app(AppId::Timesaver).unwrap();
    app.cards = vec![AppCard::checking(timesaver)];
    let expect = |app: &mut HubApp, on: Option<&str>| {
        app.keep_measuring();
        match on {
            Some(on) => {
                let (program, args) = started.recv().unwrap();
                assert_eq!(
                    (program, args),
                    (dir.join("Timesaver.exe"), vec![on.into()])
                );
            }
            None => assert!(started.try_recv().is_err()),
        }
    };
    let on = Prefs {
        measure: true,
        ..Prefs::default()
    };
    app.set_prefs(on);
    assert!(!app.measuring, "nobody knows yet whether it is installed");
    app.cards[0].installed = Some(app.services.computer.detect(timesaver));
    // Not without a window: that hub starts with the computer.
    app.hidden = true;
    expect(&mut app, None);
    app.hidden = false;
    expect(&mut app, Some("true"));
    // Again with each app the user starts: the measuring may have been ended meanwhile.
    for _ in 0..2 {
        assert!(app.start_app(AppId::Timesaver, Vec::new()));
        // The app itself and the measuring, in any order.
        let both = [(); 2].map(|()| started.recv().unwrap().1);
        assert!(both.contains(&vec!["true".into()]), "{both:?}");
    }
    expect(&mut app, None);
    // The install ends the measuring; afterwards it goes on.
    // Not while the next app is installed: that holds the lock of the working folder.
    for id in [AppId::Timesaver, AppId::Musiton] {
        app.job = Some((id, Arc::new(Progress::default())));
        expect(&mut app, None);
        assert!(!app.measuring);
    }
    app.job = None;
    expect(&mut app, Some("true"));
    app.set_prefs(Prefs {
        measure: false,
        ..on
    });
    expect(&mut app, Some("false"));
    assert!(!app.measuring);
    // Timesaver's own window sees the choice, too.
    let off = tmp.path().join("TimesaverRecordings/collect.off");
    assert!(off.exists());
    app.set_prefs(on);
    expect(&mut app, Some("true"));
    while off.exists() {
        std::thread::yield_now();
    }

    // Nothing to copy yet; then what was measured is copied.
    for (text, notice) in [(None, NOT_MEASURED), (Some("fast"), COPIED)] {
        if let Some(text) = text {
            let folder = tmp.path().join("TimesaverRecordings");
            std::fs::write(folder.join("summary.md"), text).unwrap();
        }
        app.notice = None;
        app.execute(Action::CopyMeasurements);
        while app.notice.is_none() {
            app.drain();
            std::thread::yield_now();
        }
        assert_eq!(app.notice.as_deref(), Some(notice));
    }
}

#[test]
fn without_a_window_news_are_told_once_for_all() {
    let tmp = tempfile::tempdir().unwrap();
    let (tx, told) = mpsc::channel();
    let new = |tx: &mpsc::Sender<String>| {
        let mut app = app(&tmp).without_window();
        app.services.installer = Arc::new(Teller(tx.clone()));
        app
    };
    let mut first = new(&tx);
    first.step_without_window();
    assert_eq!(told.recv().unwrap(), "New: Musiton build 42");
    assert_eq!(first.news_text(), "New: Musiton build 42");
    // Saved by a thread of its own.
    let computer = first.services.computer.clone();
    while computer.store().settings().told(AppId::Musiton).is_none() {
        std::thread::yield_now();
    }
    let mut second = new(&tx);
    assert_eq!(second.known.get(&AppId::Musiton), Some(&42));
    second.step_without_window();
    assert!(told.try_recv().is_err());
}

#[test]
fn the_background_ends_only_after_the_install() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp).without_window();
    assert!(app.finish());
    app.closing = false;
    let progress = Arc::new(Progress::default());
    progress.begin_install(false).unwrap();
    app.job = Some((AppId::Musiton, progress));
    assert!(!app.finish());
    app.reply
        .tx
        .send(Msg::JobDone(AppId::Musiton, Ok(())))
        .unwrap();
    app.step_without_window();
    assert!(app.finish());
    assert!(app.job.is_none(), "nothing new was started");
}

#[test]
fn a_download_stopped_by_closing_is_tried_again() {
    let progress = Progress::default();
    progress.leave();
    assert!(progress.check().is_err() && progress.leaving());
}

#[test]
fn the_background_follows_only_if_wanted() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.own = Some(AppCard::checking(&HUB));
    let after = app.after_window();
    assert!(!after());
    app.set_prefs(Prefs {
        background: true,
        ..Prefs::default()
    });
    assert!(after());
    app.reply.tx.send(Msg::HubUpdated).unwrap();
    app.drain();
    assert!(!after(), "the new hub has a window");
}

#[test]
fn a_hub_built_by_hand_does_not_start_with_the_computer() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.set_prefs(Prefs {
        autostart: true,
        ..Prefs::default()
    });
    take_next(&mut app);
    assert!(!app.prefs().autostart);
    assert!(app.notice.is_some());
}

#[test]
fn a_collection_opens_its_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let root = tmp.path().join("demo");
    let demo = crate::demo::prepare(&root).unwrap();
    let computer = Computer::new(demo, None, root.join("settings.json"))
        .with_user(crate::demo::user_dirs(&root), || 1_000_000_000);
    app.services.computer = Arc::new(computer);
    let (tx, started) = mpsc::channel();
    app.services.installer = Arc::new(Starts(tx));
    app.execute(Action::OpenProjects);
    take_next(&mut app);
    let recent = app.projects.clone().unwrap().recent;
    assert_eq!(recent.len(), 2);
    let of = |id| recent.iter().find(|u| u.project.app == id).unwrap();
    let song = of(AppId::Musiton).project.clone();
    let game = of(AppId::Ungine).project.clone();

    app.execute(Action::NewCollection("Maze".to_owned()));
    take_next(&mut app);
    for project in [&song, &game] {
        app.execute(Action::ChangeCollection("Maze".to_owned(), project.clone()));
        take_next(&mut app);
    }
    app.execute(Action::OpenCollection("Maze".to_owned()));
    let (program, args) = started.recv().unwrap();
    assert!(program.ends_with(APP.exe_windows));
    assert_eq!(args, song.args());
    // There is no card for Ungine here.
    assert_eq!(app.notice.as_deref(), Some("Please install first: Ungine"));

    // What is gone is not opened.
    std::fs::remove_file(&song.path).unwrap();
    app.execute(Action::OpenProjects);
    take_next(&mut app);
    assert_eq!(
        app.projects.as_ref().unwrap().gone,
        std::slice::from_ref(&song)
    );
    app.execute(Action::OpenCollection("Maze".to_owned()));
    assert!(started.try_recv().is_err());
    app.execute(Action::RemoveCollection("Maze".to_owned()));
    take_next(&mut app);
    assert!(app.projects.unwrap().collections.is_empty());
}

#[test]
fn the_apps_of_a_backup_are_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.services.installer = Arc::new(Works);
    app.cards[0].installed = Some(Installed::NotInstalled);
    app.execute(Action::InstallFromBackup);
    assert!(app.job.is_none(), "no backup is shown");
    let contents = Contents {
        apps: vec![AppId::Musiton, AppId::Ungine],
        ..Contents::default()
    };
    app.open = Some(OpenBackup {
        file: "x.zip".into(),
        contents: Ok(contents),
    });
    app.place = Place::Settings(Page::Backup);
    app.execute(Action::InstallFromBackup);
    assert_eq!(app.place, Place::Apps);
    assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Musiton));
    finish(&mut app);
    assert_eq!(app.notice.as_deref(), Some("1 app installed"));
}

#[test]
fn everything_is_backed_up_and_brought_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let root = tmp.path().join("demo");
    let demo = crate::demo::prepare(&root).unwrap();
    let work = Some(root.join("work"));
    let computer = Computer::new(demo, work, root.join("settings.json"))
        .with_user(crate::demo::user_dirs(&root), || 1_000_000_000);
    app.services.computer = Arc::new(computer);
    let picked = root.clone();
    let pick = move |wanted| Some(crate::demo::picked_folder(&picked, wanted));
    app.services.pick_folder = Arc::new(pick);
    app.execute(Action::OpenSettings(Page::Backup));
    take_next(&mut app);
    for action in [Action::ChooseBackupFolder, Action::AddBackupFolder] {
        app.execute(action);
        take_next(&mut app);
    }
    let backups = app.backups.clone().unwrap();
    assert!(backups.folder.is_some() && backups.extra.len() == 1);

    app.execute(Action::BackUp);
    assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Saving));
    app.execute(Action::Update(AppId::Musiton));
    assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Hub), "alone");
    finish(&mut app);
    assert!(app
        .backup_result
        .as_ref()
        .unwrap()
        .starts_with("Backed up: "));
    let file = app.backups.as_ref().unwrap().found[0].file.clone();

    let song = root.join("Home/Music/First song/First song.musiton");
    std::fs::remove_file(&song).unwrap();
    app.execute(Action::ShowBackup(file));
    take_next(&mut app);
    let other = std::fs::File::open(root.join("work/lock")).unwrap();
    other.lock().unwrap();
    app.execute(Action::BringBack(None));
    finish(&mut app);
    let notice = app.backup_result.clone().unwrap();
    assert!(notice.starts_with("Not brought back: another"), "{notice}");
    assert!(!song.exists());
    other.unlock().unwrap();
    app.execute(Action::BringBack(None));
    assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Restoring));
    finish(&mut app);
    assert!(song.is_file());
    let notice = app.backup_result.clone().unwrap();
    assert!(!notice.contains("Not brought back"), "{notice}");
    app.execute(Action::CloseBackup);
    assert!(app.open.is_none());
}

#[test]
fn a_project_is_packed_into_the_chosen_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let song = tmp.path().join("songs/First.musiton");
    std::fs::create_dir(tmp.path().join("songs")).unwrap();
    std::fs::write(&song, "song").unwrap();
    let target = tmp.path().join("usb");
    std::fs::create_dir(&target).unwrap();
    let picked = target.clone();
    app.services.pick_folder = Arc::new(move |_| Some(picked.clone()));
    let project = Project {
        app: AppId::Musiton,
        path: song,
    };
    app.execute(Action::PackProject(project.clone()));
    take_next(&mut app);
    assert_eq!(app.job_view().map(|j| j.stage), Some(Stage::Saving));
    app.pack_into(project.clone(), target.clone());
    assert!(app.notice.is_some(), "one after the other");
    finish(&mut app);
    let result = app.backup_result.clone().unwrap();
    assert!(result.starts_with("Packed: "), "{result}");
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 1);

    std::fs::remove_file(&project.path).unwrap();
    app.pack_into(project, target);
    finish(&mut app);
    let result = app.backup_result.clone().unwrap();
    assert!(result.starts_with("The project was not packed: "));
}

#[test]
fn an_app_is_backed_up_before_its_update() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let root = tmp.path().join("demo");
    let demo = crate::demo::prepare(&root).unwrap();
    let work = Some(root.join("work"));
    let computer = Computer::new(demo, work, root.join("settings.json"))
        .with_user(crate::demo::user_dirs(&root), || 1_000_000_000);
    let folder = root.join("Backups");
    let change = computer.store().change(|s| {
        s.set_backup_folder(folder.clone());
        s.set_prefs(Prefs {
            save_first: true,
            ..Prefs::default()
        });
    });
    change.unwrap();
    app.services.computer = Arc::new(computer);
    app.services.installer = Arc::new(Works);
    app.execute(Action::Update(AppId::Musiton));
    finish(&mut app);
    assert_eq!(app.cards[0].message, None);
    let found = hub_core::backup::list(&folder);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].app, Some(AppId::Musiton));
    let contents = hub_core::backup::contents(&found[0].file).unwrap();
    assert_eq!(contents.apps, [AppId::Musiton]);
    // The next one lacks the song: the card says so.
    std::fs::remove_file(&found[0].file).unwrap();
    std::fs::remove_dir_all(root.join("Home/Music")).unwrap();
    app.execute(Action::Update(AppId::Musiton));
    while app.cards[0].message.is_none() {
        take_next(&mut app);
    }
    let message = app.cards[0].message.clone().unwrap();
    assert!(message.contains("without: ") && message.contains("First song"));
    // The folder cannot be written to: a backup with this name is there already.
    app.execute(Action::Update(AppId::Musiton));
    finish(&mut app);
    let message = app.cards[0].message.clone().unwrap();
    assert!(message.starts_with("Nothing was updated"), "{message}");
}

#[test]
fn another_folder_takes_the_question_away() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.cards[0].asking = Some(Question::Remove);
    for (installed, asking) in [(portable(Some(41)), true), (portable(Some(40)), false)] {
        let msg = Msg::Local(AppId::Musiton, installed);
        app.reply.tx.send(msg).unwrap();
        app.drain();
        assert_eq!(app.cards[0].asking.is_some(), asking);
    }
}

#[test]
fn new_releases_are_asked_for_as_often_as_chosen() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let six = 6.0 * 3600.0;
    assert_eq!(app.next_check(), Some(six));
    app.check_again(six - 1.0);
    assert_eq!(app.last_check, 0.0);
    app.check_again(six + 5.0);
    assert_eq!(app.next_check(), Some(2.0 * six + 5.0));
    app.execute(Action::SetPrefs(Prefs {
        check: CheckEvery::Start,
        ..Prefs::default()
    }));
    assert_eq!(app.next_check(), None);
    // The card stays as it is until the answer arrives.
    assert!(app.cards[0].installed.is_some() && app.cards[0].latest.is_some());
    while app.cards[0].latest != Some(Err(FetchError::NoRelease)) {
        take_next(&mut app);
    }
}

#[test]
fn new_builds_are_told_once_and_only_in_the_background() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let (tx, told) = mpsc::channel();
    app.services.installer = Arc::new(Teller(tx));
    let ctx = app.reply.ctx.clone();
    // Not before every app has answered.
    app.unanswered = 1;
    assert!(minimized_round(&mut app, false).is_empty());
    let answer = |app: &mut HubApp, build| {
        let latest = Ok(release(Some(build), None));
        let msg = Msg::Latest(AppId::Musiton, latest);
        app.reply.tx.send(msg).unwrap();
    };
    answer(&mut app, 42);
    assert_eq!(minimized_round(&mut app, false).len(), 1);
    assert_eq!(told.recv().unwrap(), "New: Musiton build 42");
    assert!(minimized_round(&mut app, false).is_empty());
    // What came while the window was in front is not told later.
    answer(&mut app, 43);
    let _ = ctx.run_logic(&egui::RawInput::default(), |ctx| app.step(ctx));
    assert!(minimized_round(&mut app, false).is_empty());
    answer(&mut app, 44);
    minimized_round(&mut app, false);
    assert_eq!(told.recv().unwrap(), "New: Musiton build 44");
}

#[test]
fn a_check_without_connection_keeps_the_known_release() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    let known = app.cards[0].latest.clone();
    for error in [
        FetchError::RateLimited,
        FetchError::Offline("dns".to_owned()),
    ] {
        let msg = Msg::Latest(AppId::Musiton, Err(error));
        app.reply.tx.send(msg).unwrap();
        app.drain();
        assert_eq!(app.cards[0].latest, known);
    }
}

/// Three apps with an update, and one that is up to date.
fn app_with_updates(tmp: &tempfile::TempDir) -> HubApp {
    let mut app = app(tmp);
    let card = app.cards[0].clone();
    let with_id = |id| {
        // Leaked: tests only.
        let info: &'static AppInfo = Box::leak(Box::new(AppInfo { id, ..APP }));
        AppCard {
            info,
            ..card.clone()
        }
    };
    app.cards = [AppId::Ungine, AppId::Musiton, AppId::Ambiton]
        .map(with_id)
        .to_vec();
    app.cards.push(AppCard {
        latest: Some(Ok(release(Some(41), None))),
        ..with_id(AppId::Soundify)
    });
    // The workers' own answers go nowhere: the test decides how a job ends.
    app.reply.tx = mpsc::channel().0;
    app
}

/// The app being updated now, and the ones that wait.
fn order(app: &HubApp) -> (Option<AppId>, &[AppId]) {
    (app.job.as_ref().map(|j| j.0), app.jobs().waiting)
}

/// Ends the running job with `result`, as its worker would.
fn end_job(app: &mut HubApp, result: Result<(), JobError>) {
    let id = app.job.as_ref().unwrap().0;
    let (tx, rx) = mpsc::channel();
    app.rx = rx;
    tx.send(Msg::JobDone(id, result)).unwrap();
    app.drain();
}

/// One round of a minimized window; the commands it sends.
fn minimized_round(app: &mut HubApp, close: bool) -> Vec<egui::ViewportCommand> {
    let mut input = egui::RawInput::default();
    let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
    window.minimized = Some(true);
    if close {
        window.events.push(egui::ViewportEvent::Close);
    }
    let ctx = app.reply.ctx.clone();
    let mut output = ctx.run_logic(&input, |ctx| app.step(ctx));
    output
        .viewport_commands
        .remove(&egui::ViewportId::ROOT)
        .unwrap_or_default()
}

/// [`app`] in the hub `program` of build 41 while 42 is out.
fn app_with_hub(tmp: &tempfile::TempDir, program: &str) -> HubApp {
    let mut app = app(tmp);
    let hub = OwnCopy {
        program: tmp.path().join(program),
        build: 41,
    };
    let settings = tmp.path().join("settings.json");
    let computer = Computer::new(env(), None, settings).with_hub(Some(hub));
    app.services.computer = Arc::new(computer);
    let mut new = release(Some(42), None);
    for asset in &mut new.assets {
        asset.name = "CreativeHub-portable.zip".to_owned();
    }
    app.own = Some(AppCard {
        info: &HUB,
        installed: Some(portable(Some(41))),
        latest: Some(Ok(new)),
        message: None,
        asking: None,
        builds: None,
        skipped: None,
        closing: None,
        report: None,
        auto: false,
    });
    app
}

#[test]
fn the_window_closes_after_the_hub_was_updated() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_hub(&tmp, "creative-hub.exe");
    app.execute(Action::Update(AppId::Hub));
    // No app is installed meanwhile.
    app.execute(Action::Update(AppId::Musiton));
    assert_eq!(app.job_view().map(|j| j.id), Some(AppId::Hub));
    let msg = app.rx.recv().unwrap();
    assert!(matches!(msg, Msg::HubInstalled));
    app.reply.tx.send(msg).unwrap();
    app.drain();
    let msg = app.rx.recv().unwrap();
    assert!(matches!(msg, Msg::HubUpdated));
    app.reply.tx.send(msg).unwrap();
    // The closing window is not held open.
    let commands = minimized_round(&mut app, true);
    assert!(app.job.is_none());
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(commands.contains(&egui::ViewportCommand::Close));
    app.execute(Action::Update(AppId::Musiton));
    assert!(app.job.is_none(), "nothing starts in a closing window");
}

#[test]
fn a_hub_that_does_not_start_again_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_hub(&tmp, "broken.exe");
    app.execute(Action::Update(AppId::Hub));
    while app.job.is_some() {
        take_next(&mut app);
    }
    let message = app.own.unwrap().message.unwrap();
    assert!(message.contains("could not start again"), "{message}");
}

#[test]
fn update_all_starts_with_the_hub_and_the_new_one_goes_on() {
    let tmp = tempfile::tempdir().unwrap();
    let mut old = app_with_hub(&tmp, "creative-hub.exe");
    old.execute(Action::UpdateAll);
    assert_eq!(order(&old), (Some(AppId::Hub), &[AppId::Musiton][..]));
    // The files were replaced; the new hub has started.
    take_next(&mut old);
    take_next(&mut old);
    assert!(old.closing);
    let settings = tmp.path().join("settings.json");
    let saved = || hub_core::settings::Store::load(settings.clone());
    assert!(saved().settings().waiting(AppId::Musiton));

    let services = Services {
        computer: Arc::new(Computer::new(env(), None, settings.clone())),
        ..old.services.clone()
    };
    let mut new = HubApp::new(services, egui::Context::default());
    assert_eq!(new.left, [AppId::Musiton]);
    new.cards = app(&tmp).cards;
    new.go_on_with_left();
    assert!(new.job.is_none(), "not before all answers are there");
    new.unanswered = 0;
    let known = new.cards[0].latest.replace(Err(FetchError::RateLimited));
    new.go_on_with_left();
    assert_eq!(new.notice.as_deref(), Some(NOT_ALL));
    new.cards[0].latest = known;
    new.left = vec![AppId::Musiton];
    new.go_on_with_left();
    assert_eq!(order(&new), (Some(AppId::Musiton), &[][..]));
    assert!(new.left.is_empty(), "only once");
}

#[test]
fn update_all_goes_on_with_the_apps_if_the_hub_cannot_be_updated() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_hub(&tmp, "creative-hub.exe");
    app.reply.tx = mpsc::channel().0;
    app.execute(Action::UpdateAll);
    // Its files were replaced, but it does not start.
    app.restart();
    assert_eq!(order(&app), (Some(AppId::Hub), &[][..]), "too late");
    end_job(&mut app, Err(JobError::Other("no".to_owned())));
    assert_eq!(order(&app), (Some(AppId::Musiton), &[][..]));
}

#[test]
fn an_update_that_waits_for_its_app_is_left_to_the_new_hub() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_hub(&tmp, "creative-hub.exe");
    app.pending.push(Pending {
        id: AppId::Musiton,
        new: false,
        older: None,
        auto: false,
    });
    app.execute(Action::Update(AppId::Hub));
    take_next(&mut app);
    take_next(&mut app);
    let store = app.services.computer.store();
    assert!(store.settings().waiting(AppId::Musiton));
}

#[test]
fn an_app_taken_out_is_not_left_to_the_new_hub() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_hub(&tmp, "creative-hub.exe");
    app.execute(Action::UpdateAll);
    app.execute(Action::Cancel(AppId::Musiton));
    take_next(&mut app);
    take_next(&mut app);
    assert!(app.closing);
    let store = app.services.computer.store();
    assert!(!store.settings().waiting(AppId::Musiton));
}

#[test]
fn update_all_goes_on_while_minimized() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_updates(&tmp);
    app.execute(Action::UpdateAll);
    let (tx, rx) = mpsc::channel();
    app.rx = rx;
    tx.send(Msg::JobDone(AppId::Ungine, Ok(()))).unwrap();
    minimized_round(&mut app, false);
    let next = (Some(AppId::Musiton), &[AppId::Ambiton][..]);
    assert_eq!(order(&app), next);
}

#[test]
fn a_minimized_window_stays_open_while_installing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_updates(&tmp);
    let progress = Arc::new(Progress::default());
    app.job = Some((AppId::Musiton, progress.clone()));
    progress.begin_install(false).unwrap();
    let commands = minimized_round(&mut app, true);
    assert!(commands.contains(&egui::ViewportCommand::CancelClose));
    // A download just stops, and the window closes.
    let progress = Arc::new(Progress::default());
    app.job = Some((AppId::Musiton, progress.clone()));
    let commands = minimized_round(&mut app, true);
    assert!(!commands.contains(&egui::ViewportCommand::CancelClose));
    assert!(progress.check().is_err());
}

#[test]
fn update_all_goes_on_after_a_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_updates(&tmp);
    let (ungine, musiton, ambiton) = (AppId::Ungine, AppId::Musiton, AppId::Ambiton);
    app.execute(Action::UpdateAll);
    assert_eq!(order(&app), (Some(ungine), &[musiton, ambiton][..]));
    // A second click changes nothing.
    app.execute(Action::UpdateAll);
    assert_eq!(order(&app), (Some(ungine), &[musiton, ambiton][..]));
    end_job(&mut app, Ok(()));
    assert_eq!(order(&app), (Some(musiton), &[ambiton][..]));
    end_job(&mut app, Err(JobError::Running("x".to_owned())));
    assert_eq!(order(&app), (Some(ambiton), &[][..]));
    assert!(app.cards[1].closing.is_some());
    end_job(&mut app, Ok(()));
    assert_eq!(order(&app), (None, &[][..]));
    let notice = app.notice.as_deref();
    assert_eq!(notice, Some("2 apps updated, 1 not (see the cards)"));
}

#[test]
fn a_release_that_vanished_counts_as_not_updated() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_updates(&tmp);
    app.execute(Action::UpdateAll);
    app.cards[1].latest = Some(Err(FetchError::NoRelease));
    end_job(&mut app, Ok(()));
    assert_eq!(order(&app), (Some(AppId::Ambiton), &[][..]));
    end_job(&mut app, Ok(()));
    let notice = app.notice.as_deref();
    assert_eq!(notice, Some("2 apps updated, 1 not (see the cards)"));
}

#[test]
fn a_waiting_update_can_be_taken_out() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_updates(&tmp);
    app.execute(Action::UpdateAll);
    app.execute(Action::Cancel(AppId::Musiton));
    assert_eq!(order(&app), (Some(AppId::Ungine), &[AppId::Ambiton][..]));
    // The running one is not affected.
    assert!(app.job.as_ref().unwrap().1.check().is_ok());
    end_job(&mut app, Ok(()));
    assert_eq!(order(&app), (Some(AppId::Ambiton), &[][..]));
}

#[test]
fn update_all_without_updates_does_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_updates(&tmp);
    app.cards.drain(..3);
    app.execute(Action::UpdateAll);
    assert!(app.job.is_none() && app.batch.is_none() && app.notice.is_none());
}

#[test]
fn results_land_on_their_card() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app(&tmp);
    app.cards[0].latest = None;
    for msg in [
        Msg::Local(AppId::Musiton, Installed::NotInstalled),
        Msg::Latest(AppId::Musiton, Err(FetchError::RateLimited)),
        Msg::Latest(AppId::Ungine, Err(FetchError::NoRelease)),
    ] {
        app.reply.tx.send(msg).unwrap();
    }
    app.drain();
    assert_eq!(app.cards[0].installed, Some(Installed::NotInstalled));
    assert_eq!(app.cards[0].latest, Some(Err(FetchError::RateLimited)));
}
