//! Drawing the app cards. Pure: returns what the user asked for, changes nothing.

use hub_core::catalog::{AppId, AppInfo};
use hub_core::install::{Env, InstallKind, Installed};
use hub_core::release::{Asset, Release};
use hub_core::source::FetchError;
use hub_core::status::{compare, pick_asset, Status};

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
}

impl AppCard {
    /// A card that is still looking and checking.
    pub fn checking(info: &'static AppInfo) -> Self {
        AppCard {
            info,
            installed: None,
            latest: None,
        }
    }

    /// The newest release, once it is known.
    fn release(&self) -> Option<&Release> {
        self.latest.as_ref().and_then(|r| r.as_ref().ok())
    }

    /// The release file that fits this install and computer.
    fn fitting_asset(&self, env: &Env) -> Option<&Asset> {
        pick_asset(self.info, self.installed.as_ref()?, env, self.release()?)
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
    fn can_update(&self, env: &Env) -> bool {
        self.wants_update() && self.fitting_asset(env).is_some()
    }
}

/// Draws the header and all cards; returns the actions the user triggered this frame.
pub fn hub_ui(ui: &mut egui::Ui, cards: &[AppCard], env: &Env) -> Vec<Action> {
    let mut actions = Vec::new();
    ui.horizontal(|ui| {
        ui.heading("Creative Hub");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if cards.iter().any(|c| c.can_update(env)) && ui.button("Update all").clicked() {
                actions.push(Action::UpdateAll);
            }
            // A second check while the first still runs would only cost GitHub requests.
            let checking = cards.iter().any(|c| c.latest.is_none());
            if ui
                .add_enabled(!checking, egui::Button::new("Refresh"))
                .clicked()
            {
                actions.push(Action::Refresh);
            }
        });
    });
    ui.add_space(6.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        for card in cards {
            card_ui(ui, card, env, &mut actions);
            ui.add_space(4.0);
        }
    });
    actions
}

/// One app's card.
fn card_ui(ui: &mut egui::Ui, card: &AppCard, env: &Env, actions: &mut Vec<Action>) {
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
        ui.horizontal(|ui| match &card.installed {
            Some(Installed::Installed { kind, .. }) => {
                if ui.button("Start").clicked() {
                    actions.push(Action::Start(id));
                }
                if ui.button("Open folder").clicked() {
                    actions.push(Action::OpenFolder(id));
                }
                if card.can_update(env) {
                    if ui.button("Update").clicked() {
                        actions.push(Action::Update(id));
                    }
                } else if card.wants_update() {
                    ui.weak(if *kind == InstallKind::Unmanaged {
                        "Installed by hand – update it yourself"
                    } else {
                        "No download for this system"
                    });
                }
            }
            Some(Installed::NotInstalled) => {
                if card.fitting_asset(env).is_some() {
                    if ui.button("Install").clicked() {
                        actions.push(Action::Install(id));
                    }
                } else if card.release().is_some() {
                    ui.weak("No download for this system");
                }
            }
            None => {}
        });
    });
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
    use hub_core::catalog::{AssetPattern, AssetPatterns, DirTemplate, Platform};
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
        assets: AssetPatterns {
            setup: pattern("Musiton-setup", ".exe"),
            portable: pattern("Musiton-portable", ".zip"),
            deb: pattern("musiton_", "_amd64.deb"),
            rpm: pattern("musiton-", ".x86_64.rpm"),
            tar_gz: pattern("musiton-linux", ".tar.gz"),
        },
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
        }
    }

    /// Draws `cards`, clicks the button labelled `click` (if given) and collects the actions.
    fn run(cards: Vec<AppCard>, click: Option<&str>) -> Harness<'static, Vec<Action>> {
        let env = env();
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| actions.extend(hub_ui(ui, &cards, &env)),
            Vec::new(),
        );
        harness.run();
        if let Some(label) = click {
            harness.get_by_label(label).click();
            harness.run();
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
}
