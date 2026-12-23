//! Drawing the app cards. Pure: returns what the user asked for, changes nothing.

use std::path::Path;

use hub_core::catalog::{AppId, AppInfo};
use hub_core::install::{Env, InstallKind, Installed};
use hub_core::release::{Asset, Release};
use hub_core::source::FetchError;
use hub_core::status::{compare, pick_asset, Status};

use crate::job::Stage;

/// What the user asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Check all apps again.
    Refresh,
    /// Start the app.
    Start(AppId),
    /// Install the app.
    Install(AppId),
    /// Update the app.
    Update(AppId),
    /// Update the app and allow the hub to replace the files in its chosen folder.
    ConfirmUpdate(AppId),
    /// Do not update the app in its chosen folder now.
    Decline(AppId),
    /// Stop the download of the app, or take it out of the waiting updates.
    Cancel(AppId),
    /// Choose by hand the folder the app is installed in.
    Locate(AppId),
    /// Open the app's install folder.
    OpenFolder(AppId),
    /// Update every app that has an update.
    UpdateAll,
}

/// One card's data.
#[derive(Debug, Clone)]
pub struct AppCard {
    /// The app.
    pub info: &'static AppInfo,
    /// Local status (`None` = still looking).
    pub installed: Option<Installed>,
    /// Newest release (`None` = still checking).
    pub latest: Option<Result<Release, FetchError>>,
    /// What went wrong last (or "Cancelled").
    pub message: Option<String>,
    /// The card asks whether the files in the chosen folder may be replaced.
    pub asking: bool,
}

/// The running install or update; there is at most one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobView {
    /// Which app.
    pub id: AppId,
    /// What it is doing.
    pub stage: Stage,
    /// Bytes that have arrived, and all bytes (0 = unknown).
    pub bytes: (u64, u64),
    /// The system asks the user for permission.
    pub prompt: bool,
}

impl AppCard {
    /// A card that is still looking and checking.
    pub fn checking(info: &'static AppInfo) -> Self {
        AppCard {
            info,
            installed: None,
            latest: None,
            message: None,
            asking: false,
        }
    }

    /// The newest release, once it is known.
    fn release(&self) -> Option<&Release> {
        self.latest.as_ref().and_then(|r| r.as_ref().ok())
    }

    /// The release file that fits this install and computer; only of apps whose facts were
    /// checked.
    fn fitting_asset(&self, env: &Env) -> Option<&Asset> {
        pick_asset(self.info, self.installed.as_ref()?, env, self.release()?)
            .filter(|_| self.info.verified)
    }

    /// Whether the newest release replaces the installed one: a newer build, or an installed
    /// build that is unknown. A release without a build number (`v<semver>` only) never does.
    fn wants_update(&self) -> bool {
        matches!(
            self.status(),
            Some(Status::UpdateAvailable | Status::BuildUnknown)
        )
    }

    /// The comparison of installed and newest build, once both are known (`None` while
    /// checking, when not installed, or when the newest release has no build number).
    fn status(&self) -> Option<Status> {
        let installed = self.installed.as_ref()?;
        let build = self.release()?.version.build?;
        match compare(installed, Some(build)) {
            Status::NotInstalled | Status::NewestUnknown => None,
            status => Some(status),
        }
    }

    /// Whether the card offers "Update".
    pub fn can_update(&self, env: &Env) -> bool {
        self.wants_update() && self.fitting_asset(env).is_some()
    }

    /// The chosen folder whose files the hub may replace only after asking (`None` = no need
    /// to ask).
    pub fn folder_to_ask_for(&self) -> Option<&Path> {
        match &self.installed {
            Some(Installed::Installed {
                kind: InstallKind::ChosenFolder,
                dir,
                ..
            }) => Some(dir),
            _ => None,
        }
    }

    /// Whether "Update all" updates this app: only to a build that is surely newer, and never
    /// where the user has to be asked first.
    pub fn in_update_all(&self, env: &Env) -> bool {
        self.status() == Some(Status::UpdateAvailable)
            && self.can_update(env)
            && self.folder_to_ask_for().is_none()
    }
}

/// What is being installed, and what comes after it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Jobs<'a> {
    /// The running job.
    pub running: Option<JobView>,
    /// Apps that are updated after it.
    pub waiting: &'a [AppId],
}

/// Draws the header, the hub's `own` update and all cards; returns the actions the user
/// triggered this frame.
pub fn hub_ui(
    ui: &mut egui::Ui,
    cards: &[AppCard],
    own: &AppCard,
    env: &Env,
    jobs: Jobs<'_>,
) -> Vec<Action> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        ui.heading("Creative Hub");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if cards.iter().any(|c| c.in_update_all(env))
                && ui
                    .add_enabled(jobs.running.is_none(), egui::Button::new("Update all"))
                    .clicked()
            {
                actions.push(Action::UpdateAll);
            }
            // A second check while the first still runs would only cost GitHub requests.
            let busy = jobs.running.is_some() || cards.iter().any(|c| c.latest.is_none());
            if ui
                .add_enabled(!busy, egui::Button::new("Refresh"))
                .clicked()
            {
                actions.push(Action::Refresh);
            }
        });
    });
    ui.add_space(6.0);
    own_ui(ui, own, env, jobs, &mut actions);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for card in cards {
            card_ui(ui, card, env, jobs, &mut actions);
            ui.add_space(4.0);
        }
    });
    actions
}

/// The hub's own update; draws nothing while there is nothing to say.
fn own_ui(ui: &mut egui::Ui, own: &AppCard, env: &Env, jobs: Jobs<'_>, actions: &mut Vec<Action>) {
    let id = own.info.id;
    let running = jobs.running.filter(|job| job.id == id);
    let newer = own
        .release()
        .filter(|_| own.status() == Some(Status::UpdateAvailable));
    if running.is_none() && newer.is_none() && own.message.is_none() {
        return;
    }
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(release) = newer {
            let text = format!("Creative Hub {} is out", release.version.label());
            ui.label(egui::RichText::new(text).strong());
            if !release.notes.is_empty() {
                ui.weak(&release.notes);
            }
        }
        ui.horizontal(|ui| {
            if let Some(job) = running {
                job_ui(ui, job, actions);
            } else if own.can_update(env) {
                let button = egui::Button::new("Update and restart");
                if ui.add_enabled(jobs.running.is_none(), button).clicked() {
                    actions.push(Action::Update(id));
                }
            } else if newer.is_some() {
                ui.weak("This copy cannot update itself: install the new one from GitHub");
            }
        });
        if let Some(message) = &own.message {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }
    });
    ui.add_space(4.0);
}

/// One app's card.
fn card_ui(
    ui: &mut egui::Ui,
    card: &AppCard,
    env: &Env,
    jobs: Jobs<'_>,
    actions: &mut Vec<Action>,
) {
    let id = card.info.id;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(egui::RichText::new(card.info.name).strong().size(16.0));
        ui.label(card.info.description);
        ui.horizontal(|ui| {
            ui.label(installed_text(card.installed.as_ref()));
            ui.separator();
            ui.label(latest_text(card.latest.as_ref()));
            if let Some(status) = card.status() {
                ui.separator();
                ui.label(status_text(status));
            }
        });
        let free = jobs.running.is_none_or(|job| job.id != id) && !jobs.waiting.contains(&id);
        let asking = card.asking && free && card.can_update(env);
        if let (true, Some(dir)) = (asking, card.folder_to_ask_for()) {
            ui.label(format!(
                "You chose this folder yourself: {}. The update replaces the program files in \
                 it. Do not update a program you built yourself.",
                dir.display()
            ));
            ui.horizontal(|ui| question_ui(ui, id, jobs.running.is_some(), actions));
            return;
        }
        ui.horizontal(|ui| match jobs.running {
            Some(job) if job.id == id => job_ui(ui, job, actions),
            _ if jobs.waiting.contains(&id) => {
                ui.label("Waiting for its turn…");
                if ui.button("Cancel").clicked() {
                    actions.push(Action::Cancel(id));
                }
            }
            running => buttons_ui(ui, card, env, running.is_some(), actions),
        });
        let installable =
            card.installed == Some(Installed::NotInstalled) && card.fitting_asset(env).is_some();
        if let (Some(hint), true) = (card.info.hint, installable || card.can_update(env)) {
            ui.weak(hint);
        }
        if let Some(message) = &card.message {
            ui.colored_label(ui.visuals().warn_fg_color, message);
        }
    });
}

/// The answers to whether the files in the chosen folder may be replaced; `busy`: another app
/// is being installed.
fn question_ui(ui: &mut egui::Ui, id: AppId, busy: bool, actions: &mut Vec<Action>) {
    if ui
        .add_enabled(!busy, egui::Button::new("Replace the files"))
        .clicked()
    {
        actions.push(Action::ConfirmUpdate(id));
    }
    if ui.button("Do not update").clicked() {
        actions.push(Action::Decline(id));
    }
}

/// The progress of this card's install or update.
fn job_ui(ui: &mut egui::Ui, job: JobView, actions: &mut Vec<Action>) {
    match job.stage {
        Stage::Downloading => {
            let (done, total) = job.bytes;
            let part = if total == 0 {
                0.0
            } else {
                done as f32 / total as f32
            };
            let text = format!("Downloading… {} MB", done / 1_000_000);
            ui.add(egui::ProgressBar::new(part).text(text).desired_width(300.0));
            if ui.button("Cancel").clicked() {
                actions.push(Action::Cancel(job.id));
            }
        }
        Stage::Installing => {
            ui.spinner();
            ui.label(if job.prompt {
                "Installing… the system may ask for your permission"
            } else {
                "Installing…"
            });
        }
    }
}

/// The buttons of a card without a job; `busy`: another app is being installed.
fn buttons_ui(ui: &mut egui::Ui, card: &AppCard, env: &Env, busy: bool, actions: &mut Vec<Action>) {
    let id = card.info.id;
    let mut install_button = |ui: &mut egui::Ui, text: &str, action: Action| {
        if ui.add_enabled(!busy, egui::Button::new(text)).clicked() {
            actions.push(action);
        }
    };
    match &card.installed {
        Some(Installed::Installed { kind, .. }) => {
            if card.can_update(env) {
                install_button(ui, "Update", Action::Update(id));
            } else if card.wants_update() {
                ui.weak(if *kind == InstallKind::Unmanaged {
                    "Installed by hand – update it yourself"
                } else {
                    "No download for this system"
                });
            }
            if ui.button("Start").clicked() {
                actions.push(Action::Start(id));
            }
            if ui.button("Open folder").clicked() {
                actions.push(Action::OpenFolder(id));
            }
            locate_button(ui, id, busy, actions);
        }
        Some(Installed::NotInstalled) => {
            if card.fitting_asset(env).is_some() {
                install_button(ui, "Install", Action::Install(id));
            } else if card.release().is_some() {
                ui.weak("No download for this system");
            }
            locate_button(ui, id, busy, actions);
        }
        None => {}
    }
}

/// The button to choose the install folder by hand; `busy`: an app is being installed.
fn locate_button(ui: &mut egui::Ui, id: AppId, busy: bool, actions: &mut Vec<Action>) {
    if ui
        .add_enabled(!busy, egui::Button::new("Locate…"))
        .clicked()
    {
        actions.push(Action::Locate(id));
    }
}

/// The local status line.
fn installed_text(installed: Option<&Installed>) -> String {
    match installed {
        None => "Looking…".to_owned(),
        Some(Installed::NotInstalled) => "Not installed".to_owned(),
        Some(Installed::Installed {
            build: Some(build), ..
        }) => format!("Installed: build {build}"),
        Some(Installed::Installed { build: None, .. }) => "Installed (build unknown)".to_owned(),
    }
}

/// The comparison line.
fn status_text(status: Status) -> &'static str {
    match status {
        Status::UpToDate => "Up to date",
        Status::UpdateAvailable => "Update available",
        Status::Ahead => "Newer than the release",
        Status::BuildUnknown => "Build unknown",
        Status::NotInstalled | Status::NewestUnknown => "",
    }
}

/// The newest release line.
fn latest_text(latest: Option<&Result<Release, FetchError>>) -> String {
    match latest {
        None => "Checking…".to_owned(),
        Some(Ok(release)) => format!("Newest: {}", release.version.label()),
        Some(Err(FetchError::Offline(_))) => "No connection".to_owned(),
        Some(Err(FetchError::NoRelease)) => "No release yet".to_owned(),
        Some(Err(FetchError::RateLimited)) => "GitHub asks to wait a while".to_owned(),
        Some(Err(FetchError::BadAnswer(_))) => "Release information could not be read".to_owned(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::PathBuf;

    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use hub_core::catalog::{
        AssetPattern, AssetPatterns, DirTemplate, Platform, SetupKind, VersionRule, HUB,
    };
    use hub_core::install::PackageSystem;
    use hub_core::release::ReleaseVersion;

    use super::*;

    const fn pattern(prefix: &'static str, suffix: &'static str) -> Option<AssetPattern> {
        Some(AssetPattern { prefix, suffix })
    }

    /// A test app that publishes every kind of release file.
    pub(crate) static APP: AppInfo = AppInfo {
        id: AppId::Musiton,
        name: "Musiton",
        repo: "owner/musiton",
        description: "A DAW",
        exe_windows: "Musiton.exe",
        exe_linux: "musiton",
        dirs_windows: &[DirTemplate::LocalAppData("Musiton")],
        dirs_linux: &[DirTemplate::Absolute("/opt/musiton")],
        linux_package_dir: "/opt/musiton",
        linux_package: "musiton",
        version_rule: VersionRule::Part(3),
        setup_kind: SetupKind::PerUser,
        assets: AssetPatterns {
            setup: pattern("Musiton-setup", ".exe"),
            portable: pattern("Musiton-portable", ".zip"),
            deb: pattern("musiton_", "_amd64.deb"),
            rpm: pattern("musiton-", ".x86_64.rpm"),
            tar_gz: pattern("musiton-linux", ".tar.gz"),
        },
        hint: None,
        verified: true,
    };

    /// A fake Windows computer.
    pub(crate) fn env() -> Env {
        Env {
            platform: Platform::Windows,
            local_app_data: Some(PathBuf::from(r"C:\Users\Test\AppData\Local")),
            program_files: Some(PathBuf::from(r"C:\Program Files")),
            package_system: PackageSystem::None,
        }
    }

    fn asset(name: &str) -> Asset {
        Asset {
            name: name.to_owned(),
            url: format!("https://example.invalid/{name}"),
            sha256: Some("ab".repeat(32)),
        }
    }

    /// A release with every kind of file.
    pub(crate) fn release(build: Option<u64>, semver: Option<&str>) -> Release {
        Release {
            version: ReleaseVersion {
                build,
                semver: semver.map(str::to_owned),
            },
            notes: "Notes".to_owned(),
            assets: vec![
                asset("Musiton-setup.exe"),
                asset("Musiton-portable.zip"),
                asset("musiton_1.0_amd64.deb"),
                asset("musiton-1.0.x86_64.rpm"),
                asset("musiton-linux-x64.tar.gz"),
            ],
        }
    }

    /// A portable install with this build.
    pub(crate) fn portable(build: Option<u64>) -> Installed {
        Installed::Installed {
            dir: PathBuf::from(r"C:\Users\Test\AppData\Local\Musiton"),
            build,
            kind: InstallKind::Portable,
        }
    }

    fn card(installed: Option<Installed>, latest: Option<Result<Release, FetchError>>) -> AppCard {
        AppCard {
            info: &APP,
            installed,
            latest,
            message: None,
            asking: false,
        }
    }

    /// Draws `cards`, clicks the button labelled `click` (if given) and collects the actions.
    fn run(cards: Vec<AppCard>, click: Option<&str>) -> Harness<'static, Vec<Action>> {
        run_with_jobs(cards, None, &[], click)
    }

    /// [`run`] while `running` runs and `waiting` wait.
    fn run_with_jobs(
        cards: Vec<AppCard>,
        running: Option<JobView>,
        waiting: &'static [AppId],
        click: Option<&str>,
    ) -> Harness<'static, Vec<Action>> {
        run_with_own(cards, AppCard::checking(&HUB), running, waiting, click)
    }

    /// [`run_with_jobs`] with this card of the hub itself.
    fn run_with_own(
        cards: Vec<AppCard>,
        own: AppCard,
        running: Option<JobView>,
        waiting: &'static [AppId],
        click: Option<&str>,
    ) -> Harness<'static, Vec<Action>> {
        let env = env();
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                actions.extend(hub_ui(ui, &cards, &own, &env, Jobs { running, waiting }))
            },
            Vec::new(),
        );
        // A fixed number of frames: a spinner never comes to rest.
        harness.run_steps(3);
        if let Some(label) = click {
            harness.get_by_label(label).click();
            harness.run_steps(3);
        }
        harness
    }

    #[test]
    fn not_installed_with_a_fitting_file_offers_install() {
        let cards = vec![card(
            Some(Installed::NotInstalled),
            Some(Ok(release(Some(42), None))),
        )];
        let harness = run(cards, Some("Install"));
        assert_eq!(harness.state(), &vec![Action::Install(AppId::Musiton)]);
        harness.get_by_label("Not installed");
        assert!(harness.query_by_label("Start").is_none());
        assert!(harness.query_by_label("Update all").is_none());
    }

    #[test]
    fn an_outdated_install_offers_update_and_update_all() {
        let cards = vec![card(
            Some(portable(Some(41))),
            Some(Ok(release(Some(42), None))),
        )];
        let harness = run(cards.clone(), Some("Update"));
        assert_eq!(harness.state(), &vec![Action::Update(AppId::Musiton)]);
        harness.get_by_label("Installed: build 41");
        harness.get_by_label("Start");
        harness.get_by_label("Open folder");

        let harness = run(cards, Some("Update all"));
        assert_eq!(harness.state(), &vec![Action::UpdateAll]);
    }

    #[test]
    fn an_unknown_installed_build_offers_update() {
        let cards = vec![card(
            Some(portable(None)),
            Some(Ok(release(Some(42), None))),
        )];
        let harness = run(cards, None);
        harness.get_by_label("Installed (build unknown)");
        harness.get_by_label("Update");
        // It may be the newest already, so "Update all" leaves it alone.
        assert!(harness.query_by_label("Update all").is_none());
    }

    #[test]
    fn a_chosen_folder_is_asked_for_first() {
        let chosen = Installed::Installed {
            dir: PathBuf::from("Tools"),
            build: Some(41),
            kind: InstallKind::ChosenFolder,
        };
        let mut card = card(Some(chosen), Some(Ok(release(Some(42), None))));
        let harness = run(vec![card.clone()], Some("Update"));
        assert_eq!(harness.state(), &vec![Action::Update(AppId::Musiton)]);
        harness.get_by_label("Locate…");
        assert!(harness.query_by_label("Update all").is_none());

        card.asking = true;
        for (label, action) in [
            ("Replace the files", Action::ConfirmUpdate(AppId::Musiton)),
            ("Do not update", Action::Decline(AppId::Musiton)),
        ] {
            let harness = run(vec![card.clone()], Some(label));
            assert_eq!(harness.state(), &vec![action]);
        }
        // Without a release there is nothing to answer.
        let mut gone = card.clone();
        gone.latest = Some(Err(FetchError::NoRelease));
        let harness = run(vec![gone], None);
        assert!(harness.query_by_label("Replace the files").is_none());
        // Not while another app is being installed.
        let other = job(AppId::Ungine, Stage::Downloading);
        let harness = run_with_jobs(vec![card], other, &[], Some("Replace the files"));
        assert!(harness.state().is_empty());
    }

    #[test]
    fn update_all_only_when_an_update_exists() {
        let cards = vec![
            card(Some(portable(Some(42))), Some(Ok(release(Some(42), None)))),
            card(
                Some(Installed::NotInstalled),
                Some(Ok(release(Some(42), None))),
            ),
        ];
        let harness = run(cards, None);
        harness.get_by_label("Installed: build 42");
        assert!(harness.query_by_label("Update all").is_none());
        assert!(harness.query_by_label("Update").is_none());
    }

    #[test]
    fn a_card_still_checking_offers_no_update() {
        let harness = run(vec![card(Some(portable(Some(41))), None)], None);
        harness.get_by_label("Checking…");
        assert!(harness.query_by_label("Update").is_none());
        assert!(harness.query_by_label("Update all").is_none());

        let harness = run(vec![card(None, None)], None);
        harness.get_by_label("Looking…");
        assert!(harness.query_by_label("Install").is_none());
    }

    #[test]
    fn a_release_without_build_number_offers_no_update() {
        let cards = vec![card(
            Some(portable(Some(41))),
            Some(Ok(release(None, Some("1.2.0")))),
        )];
        let harness = run(cards, None);
        assert!(harness.query_by_label("Update").is_none());
        assert!(harness.query_by_label("Update all").is_none());
    }

    #[test]
    fn fetch_errors_show_plain_text() {
        let cases = [
            (FetchError::NoRelease, "No release yet"),
            (FetchError::Offline("dns".to_owned()), "No connection"),
            (FetchError::RateLimited, "GitHub asks to wait a while"),
            (
                FetchError::BadAnswer(hub_core::release::ReleaseError::BadJson),
                "Release information could not be read",
            ),
        ];
        for (error, text) in cases {
            let cards = vec![card(Some(Installed::NotInstalled), Some(Err(error)))];
            let harness = run(cards, None);
            harness.get_by_label(text);
            assert!(harness.query_by_label("Install").is_none());
        }
    }

    #[test]
    fn the_refresh_button_asks_for_refresh() {
        let cards = vec![card(
            Some(Installed::NotInstalled),
            Some(Err(FetchError::NoRelease)),
        )];
        let harness = run(cards, Some("Refresh"));
        assert_eq!(harness.state(), &vec![Action::Refresh]);
    }

    #[test]
    fn refresh_does_nothing_while_a_card_is_checking() {
        let cards = vec![
            card(
                Some(Installed::NotInstalled),
                Some(Err(FetchError::NoRelease)),
            ),
            card(Some(Installed::NotInstalled), None),
        ];
        let harness = run(cards, Some("Refresh"));
        assert!(harness.state().is_empty());
    }

    #[test]
    fn the_card_says_how_the_builds_compare() {
        let cases = [
            (Some(42), 42, "Up to date"),
            (Some(41), 42, "Update available"),
            (Some(43), 42, "Newer than the release"),
            (None, 42, "Build unknown"),
        ];
        for (have, newest, text) in cases {
            let cards = vec![card(
                Some(portable(have)),
                Some(Ok(release(Some(newest), None))),
            )];
            run(cards, None).get_by_label(text);
        }
    }

    #[test]
    fn a_hand_made_install_is_not_updated_by_the_hub() {
        let installed = Installed::Installed {
            dir: PathBuf::from(r"C:\Tools\Musiton"),
            build: Some(41),
            kind: InstallKind::Unmanaged,
        };
        let cards = vec![card(Some(installed), Some(Ok(release(Some(42), None))))];
        let harness = run(cards, None);
        harness.get_by_label("Installed by hand – update it yourself");
        assert!(harness.query_by_label("Update").is_none());
        assert!(harness.query_by_label("Update all").is_none());
    }

    fn job(id: AppId, stage: Stage) -> Option<JobView> {
        Some(JobView {
            id,
            stage,
            bytes: (5_000_000, 10_000_000),
            prompt: true,
        })
    }

    #[test]
    fn a_download_can_be_cancelled_an_installation_not() {
        let cards = vec![card(
            Some(portable(Some(41))),
            Some(Ok(release(Some(42), None))),
        )];
        let id = AppId::Musiton;
        let harness = run_with_jobs(
            cards.clone(),
            job(id, Stage::Downloading),
            &[],
            Some("Cancel"),
        );
        assert_eq!(harness.state(), &vec![Action::Cancel(id)]);
        for hidden in ["Update", "Start"] {
            assert!(harness.query_by_label(hidden).is_none(), "{hidden}");
        }
        let harness = run_with_jobs(cards, job(id, Stage::Installing), &[], None);
        harness.get_by_label("Installing… the system may ask for your permission");
        assert!(harness.query_by_label("Cancel").is_none());
    }

    #[test]
    fn one_job_at_a_time() {
        let cards = vec![card(
            Some(portable(Some(41))),
            Some(Ok(release(Some(42), None))),
        )];
        for label in ["Update", "Update all", "Refresh", "Locate…"] {
            let other = job(AppId::Ungine, Stage::Downloading);
            let harness = run_with_jobs(cards.clone(), other, &[], Some(label));
            assert!(harness.state().is_empty(), "{label}");
        }
        let other = job(AppId::Ungine, Stage::Downloading);
        let harness = run_with_jobs(cards, other, &[], Some("Start"));
        assert_eq!(harness.state(), &vec![Action::Start(AppId::Musiton)]);
    }

    #[test]
    fn a_waiting_app_can_be_taken_out() {
        let cards = vec![card(
            Some(portable(Some(41))),
            Some(Ok(release(Some(42), None))),
        )];
        let other = job(AppId::Ungine, Stage::Installing);
        let harness = run_with_jobs(cards, other, &[AppId::Musiton], Some("Cancel"));
        assert_eq!(harness.state(), &vec![Action::Cancel(AppId::Musiton)]);
        harness.get_by_label("Waiting for its turn…");
        for hidden in ["Update", "Start"] {
            assert!(harness.query_by_label(hidden).is_none(), "{hidden}");
        }
    }

    #[test]
    fn the_hub_offers_its_own_update() {
        let own = |kind, build| {
            let mut release = release(Some(build), None);
            release.assets = vec![asset("CreativeHub-portable.zip")];
            AppCard {
                installed: Some(Installed::Installed {
                    dir: PathBuf::from("hub"),
                    build: Some(1),
                    kind,
                }),
                latest: Some(Ok(release)),
                ..AppCard::checking(&HUB)
            }
        };
        let label = "Update and restart";
        let new = own(InstallKind::Portable, 2);
        let harness = run_with_own(Vec::new(), new.clone(), None, &[], Some(label));
        assert_eq!(harness.state(), &vec![Action::Update(HUB.id)]);
        harness.get_by_label("Creative Hub build 2 is out");
        // "Update all" is for the apps.
        assert!(harness.query_by_label("Update all").is_none());

        // Not while an app is being installed.
        let other = job(AppId::Ungine, Stage::Downloading);
        let harness = run_with_own(Vec::new(), new.clone(), other, &[], Some(label));
        assert!(harness.state().is_empty());
        let itself = job(HUB.id, Stage::Downloading);
        let harness = run_with_own(Vec::new(), new, itself, &[], Some("Cancel"));
        assert_eq!(harness.state(), &vec![Action::Cancel(HUB.id)]);

        let by_hand = own(InstallKind::Unmanaged, 2);
        let harness = run_with_own(Vec::new(), by_hand, None, &[], None);
        harness.get_by_label("This copy cannot update itself: install the new one from GitHub");
        assert!(harness.query_by_label(label).is_none());
        let same = own(InstallKind::Portable, 1);
        let harness = run_with_own(Vec::new(), same, None, &[], None);
        assert!(harness.query_by_label(label).is_none());
    }

    #[test]
    fn unverified_apps_are_not_installed() {
        static PLANNED: AppInfo = AppInfo {
            verified: false,
            ..APP
        };
        for installed in [Installed::NotInstalled, portable(Some(41))] {
            let mut card = card(Some(installed), Some(Ok(release(Some(42), None))));
            card.info = &PLANNED;
            let harness = run(vec![card], None);
            for hidden in ["Install", "Update", "Update all"] {
                assert!(harness.query_by_label(hidden).is_none(), "{hidden}");
            }
        }
    }

    #[test]
    fn a_missing_app_can_be_located_and_problems_are_shown() {
        let mut card = card(Some(Installed::NotInstalled), None);
        card.message = Some("Cancelled".to_owned());
        let harness = run(vec![card], Some("Locate…"));
        assert_eq!(harness.state(), &vec![Action::Locate(AppId::Musiton)]);
        harness.get_by_label("Cancelled");
    }
}
