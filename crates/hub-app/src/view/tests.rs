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
    helpers_windows: &[],
    background: None,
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
        size: Some(43_000_000),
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
        asking: None,
        builds: None,
        skipped: None,
        closing: None,
        report: None,
        auto: false,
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
    let env = env();
    let mut harness = Harness::new_ui_state(
        move |ui, actions: &mut Vec<Action>| {
            let jobs = Jobs {
                running,
                waiting,
                chosen: None,
            };
            actions.extend(header_ui(ui, &cards, &env, jobs, false, Place::Apps, false));
            actions.extend(hub_ui(ui, &cards, &env, jobs, Prefs::default()));
        },
        Vec::new(),
    );
    // A fixed number of frames: a spinner never comes to rest.
    harness.run_steps(3);
    if let Some(label) = click {
        if [
            "Copy measurements",
            "Open measurements",
            "Open terrain",
            "Open folder",
            "Locate…",
            "Older builds…",
            "All versions",
            "Update automatically",
            "Do not update automatically",
            "Report a problem…",
            "Remove…",
        ]
        .contains(&label)
        {
            harness.get_by_label(MORE).click();
            harness.run_steps(3);
        }
        harness.get_by_label(label).click();
        harness.run_steps(3);
    }
    harness
}

#[test]
fn a_new_enough_ungine_opens_its_terrain() {
    let ungine = |build| AppCard {
        info: hub_core::catalog::app(AppId::Ungine).unwrap(),
        ..card(Some(portable(Some(build))), None)
    };
    let harness = run(vec![ungine(77)], Some("Open terrain"));
    assert_eq!(harness.state(), &vec![Action::OpenTerrain]);
    for other in [ungine(76), card(Some(portable(Some(77))), None)] {
        let mut harness = run(vec![other], None);
        harness.get_by_label(MORE).click();
        harness.run_steps(3);
        harness.get_by_label("Open folder");
        assert!(harness.query_by_label("Open terrain").is_none());
    }
}

#[test]
fn installed_apps_come_first() {
    let cards = vec![
        card(Some(Installed::NotInstalled), None),
        card(Some(portable(Some(41))), None),
    ];
    let harness = run(cards, None);
    let top = |label| harness.get_by_label(label).rect().top();
    let labels = [
        "Installed",
        "Installed: build 41",
        "Available",
        "Not installed",
    ];
    assert!(labels.map(top).is_sorted());
}

#[test]
fn apps_can_be_searched() {
    let of = |id, installed| AppCard {
        info: hub_core::catalog::app(id).unwrap(),
        ..card(Some(installed), None)
    };
    let cards = vec![
        of(AppId::Musiton, portable(Some(41))),
        of(AppId::Ungine, Installed::NotInstalled),
    ];
    let mut harness = run(cards, None);
    let shown = |h: &Harness<'_, Vec<Action>>, name| h.query_by_label(name).is_some();
    let both = |h: &Harness<'_, Vec<Action>>| (shown(h, "Musiton"), shown(h, "Ungine"));
    assert_eq!(both(&harness), (true, true));
    let mut enter = |text: &str| {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
        harness.run_steps(3);
        let field = harness.get_by_role(egui::accesskit::Role::TextInput);
        field.type_text(text);
        harness.run_steps(3);
        let found = (both(&harness), shown(&harness, "No app found"));
        harness.key_press(egui::Key::Escape);
        harness.run_steps(3);
        assert_eq!(both(&harness), (true, true), "Escape shows all again");
        found
    };
    assert_eq!(enter("uNGi"), ((false, true), false));
    assert_eq!(enter("nothing like this"), ((false, false), true));
}

#[test]
fn an_older_build_can_be_chosen() {
    let id = AppId::Musiton;
    let mut card = card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
    let harness = run(vec![card.clone()], Some("Older builds…"));
    assert_eq!(harness.state(), &vec![Action::ShowOlder(id)]);
    card.asking = Some(Question::Older);
    run(vec![card.clone()], None).get_by_label("Looking for older builds…");
    card.builds = Some([42, 41, 40].map(|b| release(Some(b), None)).to_vec());
    let harness = run(vec![card.clone()], Some("Install build 40"));
    assert_eq!(harness.state(), &vec![Action::InstallOlder(id, 40)]);
    // Neither the installed build nor a newer one.
    assert!(harness.query_by_label("Install build 41").is_none());
    assert!(harness.query_by_label("Install build 42").is_none());
    card.builds = Some(Vec::new());
    let harness = run(vec![card], Some("Close"));
    assert_eq!(harness.state(), &vec![Action::Decline(id)]);
}

#[test]
fn missed_builds_are_news_too() {
    let mut card = card(Some(portable(Some(41))), Some(Ok(release(Some(44), None))));
    card.builds = Some(
        [45, 44, 43, 42, 41, 40]
            .map(|b| release(Some(b), None))
            .to_vec(),
    );
    let harness = run(vec![card.clone()], None);
    let shown = |b: u64| {
        harness
            .query_by_label(&format!("New in build {b}:"))
            .is_some()
    };
    let shown: Vec<_> = (40..46).filter(|b| shown(*b)).collect();
    assert_eq!(shown, [42, 43, 44]);
    // Without a known build nobody can say what was missed.
    card.installed = Some(portable(None));
    assert_eq!(card.changes().len(), 1);
}

#[test]
fn a_wide_window_shows_the_cards_in_columns() {
    let tops = |width: f32| {
        let env = env();
        let mut musiton = card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
        let mut hub = musiton.clone();
        hub.info = &HUB;
        musiton.asking = Some(Question::Remove);
        let cards = [musiton, hub];
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width, 600.0))
            .build_ui(move |ui| {
                list_ui(
                    ui,
                    &[&cards[0], &cards[1]],
                    &env,
                    Jobs::default(),
                    &mut vec![],
                );
            });
        harness.run_steps(3);
        let last = harness.get_by_label(HUB.name).rect();
        assert!(last.right() < width);
        (harness.get_by_label(APP.name).rect().top(), last.top())
    };
    let (first, second) = tops(700.0);
    assert!(first < second);
    let (first, second) = tops(1200.0);
    assert_eq!(first, second);
}

#[test]
fn the_download_size_is_shown_only_before_a_download() {
    for (build, shown) in [(41, true), (42, false)] {
        let card = card(
            Some(portable(Some(build))),
            Some(Ok(release(Some(42), None))),
        );
        let harness = run(vec![card], None);
        assert_eq!(harness.query_by_label("Download: 43 MB").is_some(), shown);
    }
}

#[test]
fn a_fact_that_does_not_fit_goes_to_the_next_line_as_a_whole() {
    let env = env();
    for width in (260..700).step_by(20) {
        let card = card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
        let env = env.clone();
        let mut harness = Harness::builder()
            .with_size(egui::vec2(width as f32, 300.0))
            .build_ui(move |ui| facts_ui(ui, &card, &env));
        harness.run_steps(2);
        let first = harness.get_by_label("Installed: build 41").rect();
        let size = harness.get_by_label("Download: 43 MB").rect();
        assert_eq!(first.height(), size.height(), "{width}");
        assert!(size.right() <= width as f32, "{width}");
    }
}

#[test]
fn tiles_stand_side_by_side_and_a_question_gets_the_whole_width() {
    let env = env();
    let installed = || card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
    let mut asking = installed();
    asking.asking = Some(Question::Report);
    let cards = [installed(), asking, installed()];
    let prefs = Prefs {
        layout: Layout::Tiles,
        ..Prefs::default()
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(480.0, 600.0))
        .build_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                actions.extend(hub_ui(ui, &cards, &env, Jobs::default(), prefs));
            },
            Vec::new(),
        );
    harness.run_steps(3);
    let updates: Vec<_> = harness
        .get_all_by_label("Update")
        .map(|b| b.rect())
        .collect();
    assert_eq!(updates.len(), 2);
    assert_eq!(updates[0].top(), updates[1].top());
    assert!(updates[1].right() < 480.0);
    assert!(harness.get_by_label("Close").rect().top() > updates[0].bottom());
    harness.get_all_by_label("Update").next().unwrap().click();
    harness.run_steps(3);
    assert_eq!(*harness.state(), [Action::Update(AppId::Musiton)]);
}

#[test]
fn a_job_does_not_move_the_tiles_below() {
    let below = |stage: Option<Stage>| {
        let env = env();
        let mut other = card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
        other.info = &HUB;
        let app = card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
        let cards = [app, other];
        let prefs = Prefs {
            layout: Layout::Tiles,
            ..Prefs::default()
        };
        let jobs = Jobs {
            running: stage.and_then(|stage| job(AppId::Musiton, stage)),
            ..Jobs::default()
        };
        let mut harness = Harness::builder()
            .with_size(egui::vec2(300.0, 600.0))
            .build_ui(move |ui| {
                hub_ui(ui, &cards, &env, jobs, prefs);
            });
        crate::look::apply(&harness.ctx, &Prefs::default());
        harness.run_steps(3);
        harness.get_by_label(HUB.name).rect().top()
    };
    let free = below(None);
    for stage in [Stage::Downloading, Stage::Installing, Stage::Removing] {
        assert_eq!(below(Some(stage)), free, "{stage:?}");
    }
}

#[test]
fn several_apps_can_be_chosen() {
    let free = card(
        Some(Installed::NotInstalled),
        Some(Ok(release(Some(42), None))),
    );
    let harness = run(vec![free.clone(), free.clone()], Some("Install several…"));
    assert_eq!(harness.state(), &vec![Action::ChooseApps]);
    let single = run(vec![free.clone()], None);
    assert!(single.query_by_label("Install several…").is_none());

    let id = AppId::Musiton;
    for (label, action) in [
        ("Install", Action::Choose(id)),
        ("Install 1 app", Action::InstallChosen),
        ("Cancel", Action::StopChoosing),
    ] {
        let (free, env) = (free.clone(), env());
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                let jobs = Jobs {
                    chosen: Some(&[AppId::Musiton]),
                    ..Jobs::default()
                };
                actions.extend(hub_ui(
                    ui,
                    std::slice::from_ref(&free),
                    &env,
                    jobs,
                    Prefs::default(),
                ));
            },
            Vec::new(),
        );
        harness.get_by_label(label).click();
        harness.run_steps(3);
        assert_eq!(harness.state(), &vec![action]);
    }
}

#[test]
fn a_card_says_what_it_waits_for() {
    let mut card = card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
    card.closing = Some("Musiton.exe".to_owned());
    let harness = run(vec![card], Some("Cancel"));
    harness.get_by_label("Goes on as soon as you close Musiton.exe; keep Creative Hub open");
    assert_eq!(harness.state(), &vec![Action::Cancel(AppId::Musiton)]);
}

#[test]
fn a_problem_can_be_reported() {
    let id = AppId::Musiton;
    let mut card = card(Some(portable(Some(42))), Some(Ok(release(Some(42), None))));
    let harness = run(vec![card.clone()], Some("Report a problem…"));
    assert_eq!(harness.state(), &vec![Action::ShowReport(id)]);
    card.message = Some("Musiton ended with an error".to_owned());
    let harness = run(vec![card.clone()], Some("Report…"));
    assert_eq!(harness.state(), &vec![Action::ShowReport(id)]);
    card.message = Some("Cancelled".to_owned());
    assert!(run(vec![card.clone()], None)
        .query_by_label("Report…")
        .is_none());
    card.asking = Some(Question::Report);
    card.report = Some("Problem with Musiton".to_owned());
    let harness = run(vec![card], Some("Copy"));
    harness.get_by_label("Problem with Musiton");
    assert_eq!(harness.state(), &vec![Action::CopyReport(id)]);
}

#[test]
fn automatic_updates_are_chosen_per_app() {
    let mut card = card(Some(portable(Some(42))), Some(Ok(release(Some(42), None))));
    let harness = run(vec![card.clone()], Some("Update automatically"));
    assert_eq!(harness.state(), &vec![Action::ChangeAuto(AppId::Musiton)]);
    card.auto = true;
    run(vec![card.clone()], None).get_by_label("Updates by itself");
    // In a folder chosen by hand it does nothing, but it can still be switched off.
    if let Some(Installed::Installed { kind, .. }) = &mut card.installed {
        *kind = InstallKind::ChosenFolder;
    }
    let harness = run(vec![card], Some("Do not update automatically"));
    assert!(harness.query_by_label("Updates by itself").is_none());
    assert_eq!(harness.state(), &vec![Action::ChangeAuto(AppId::Musiton)]);
}

#[test]
fn a_skipped_build_is_offered_only_on_its_card() {
    let mut card = card(Some(portable(Some(41))), Some(Ok(release(Some(42), None))));
    card.skipped = Some(42);
    let harness = run(vec![card.clone()], None);
    harness.get_by_label("Update to build 42");
    assert!(harness.query_by_label("Update all").is_none());
    card.latest = Some(Ok(release(Some(43), None)));
    run(vec![card], None).get_by_label("Update all");
}

#[test]
fn all_versions_can_be_shown() {
    for installed in [Installed::NotInstalled, portable(Some(41))] {
        let harness = run(vec![card(Some(installed), None)], Some("All versions"));
        assert_eq!(harness.state(), &vec![Action::ShowVersions(AppId::Musiton)]);
    }
}

#[test]
fn not_installed_with_a_fitting_file_offers_install() {
    let cards = vec![card(
        Some(Installed::NotInstalled),
        Some(Ok(release(Some(42), None))),
    )];
    let harness = run(cards, Some("Download & install"));
    assert_eq!(harness.state(), &vec![Action::Install(AppId::Musiton)]);
    harness.get_by_label("Not installed");
    assert!(harness.query_by_label("Start").is_none());
    assert!(harness.query_by_label("Update all").is_none());
}

#[test]
fn removing_is_asked_first_and_only_offered_with_an_uninstaller() {
    let setup = Installed::Installed {
        dir: PathBuf::from("Musiton"),
        build: Some(42),
        kind: InstallKind::Setup,
    };
    let newest = || Some(Err(FetchError::NoRelease));
    let mut card_ = card(Some(setup), newest());
    let harness = run(vec![card_.clone()], Some("Remove…"));
    assert_eq!(harness.state(), &vec![Action::Remove(AppId::Musiton)]);
    card_.asking = Some(Question::Remove);
    for (label, action) in [
        ("Yes, remove it", Action::ConfirmRemove(AppId::Musiton)),
        ("Keep it", Action::Decline(AppId::Musiton)),
    ] {
        let harness = run(vec![card_.clone()], Some(label));
        assert_eq!(harness.state(), &vec![action]);
    }
    let mut harness = run(vec![card(Some(portable(Some(42))), newest())], None);
    harness.get_by_label(MORE).click();
    harness.run_steps(3);
    harness.get_by_label("Open folder");
    assert!(harness.query_by_label("Remove…").is_none());
}

#[test]
fn an_update_says_what_is_new() {
    let newest = || Some(Ok(release(Some(42), None)));
    let harness = run(vec![card(Some(portable(Some(41))), newest())], None);
    harness.get_by_label("New in build 42:");
    harness.get_by_label("Notes");
    let harness = run(vec![card(Some(portable(Some(42))), newest())], None);
    assert!(harness.query_by_label("Notes").is_none());
}

#[test]
fn the_look_can_be_changed() {
    let harness = run(vec![], Some("Settings"));
    assert_eq!(harness.state(), &vec![Action::OpenSettings(Page::General)]);
}

#[test]
fn an_outdated_install_offers_update_and_update_all() {
    let cards = vec![card(
        Some(portable(Some(41))),
        Some(Ok(release(Some(42), None))),
    )];
    let harness = run(cards.clone(), Some("Update to build 42"));
    assert_eq!(harness.state(), &vec![Action::Update(AppId::Musiton)]);
    harness.get_by_label("Installed: build 41");
    harness.get_by_label("Start");
    let harness = run(cards.clone(), Some("Open folder"));
    assert_eq!(harness.state(), &vec![Action::OpenFolder(AppId::Musiton)]);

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
    harness.get_by_label("Update to build 42");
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
    let harness = run(vec![card.clone()], Some("Update to build 42"));
    assert_eq!(harness.state(), &vec![Action::Update(AppId::Musiton)]);
    assert!(harness.query_by_label("Update all").is_none());

    card.asking = Some(Question::Replace);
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
    harness.get_by_label("Build 42");
    assert!(harness.query_by_label("Update all").is_none());
    assert!(harness.query_by_label("Update to build 42").is_none());
}

#[test]
fn a_card_still_checking_offers_no_update() {
    let harness = run(vec![card(Some(portable(Some(41))), None)], None);
    harness.get_by_label("Checking…");
    assert!(harness.query_by_label("Update to build 42").is_none());
    assert!(harness.query_by_label("Update all").is_none());

    let harness = run(vec![card(None, None)], None);
    harness.get_by_label("Looking…");
    assert!(harness.query_by_label("Download & install").is_none());
}

#[test]
fn a_release_without_build_number_offers_no_update() {
    let cards = vec![card(
        Some(portable(Some(41))),
        Some(Ok(release(None, Some("1.2.0")))),
    )];
    let harness = run(cards, None);
    assert!(harness.query_by_label("Update to build 42").is_none());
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
        assert!(harness.query_by_label("Download & install").is_none());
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
    assert!(harness.query_by_label("Update to build 42").is_none());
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
    for hidden in ["Update to build 42", "Start"] {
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
    for label in ["Update to build 42", "Update all", "Refresh", "Locate…"] {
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
    for hidden in ["Update to build 42", "Start"] {
        assert!(harness.query_by_label(hidden).is_none(), "{hidden}");
    }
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
        for hidden in ["Download & install", "Update to build 42", "Update all"] {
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

/// Draws the hub's own line for a hub of build 41; clicks `click`, if given.
fn run_own(own: AppCard, job: Option<Stage>, click: Option<&str>) -> Harness<'static, Vec<Action>> {
    let running = job.map(|stage| JobView {
        id: AppId::Hub,
        stage,
        bytes: (1, 2),
        prompt: false,
    });
    let jobs = Jobs {
        running,
        waiting: &[],
        chosen: None,
    };
    assert!(hub_has_news(&own, 41, jobs));
    let env = env();
    let mut harness = Harness::new_ui_state(
        move |ui, actions: &mut Vec<Action>| {
            actions.extend(hub_update_ui(ui, &own, 41, &env, jobs));
        },
        Vec::new(),
    );
    if let Some(label) = click {
        harness.get_by_label(label).click();
    }
    harness.run_steps(3);
    harness
}

/// The hub's own card.
fn own(installed: Installed, latest: Result<Release, FetchError>) -> AppCard {
    AppCard {
        info: &HUB,
        ..card(Some(installed), Some(latest))
    }
}

/// Creative Hub build 42.
fn hub_release() -> Release {
    Release {
        assets: vec![asset("CreativeHub-portable.zip")],
        ..release(Some(42), None)
    }
}

#[test]
fn a_newer_hub_is_offered() {
    let own = own(portable(Some(41)), Ok(hub_release()));
    let harness = run_own(own.clone(), None, Some("Update the hub"));
    assert_eq!(harness.state(), &[Action::Update(AppId::Hub)]);
    harness.get_by_label("Creative Hub build 42 is out (you have build 41)");
    // Only a download can be stopped.
    let loading = run_own(own.clone(), Some(Stage::Downloading), Some("Cancel"));
    assert_eq!(loading.state(), &[Action::Cancel(AppId::Hub)]);
    let installing = run_own(own, Some(Stage::Installing), None);
    assert!(installing.query_by_label("Cancel").is_none());
}

#[test]
fn a_hub_installed_by_hand_is_only_told() {
    let unmanaged = Installed::Installed {
        dir: PathBuf::from("/home/me/hub"),
        build: Some(41),
        kind: InstallKind::Unmanaged,
    };
    let harness = run_own(own(unmanaged, Ok(hub_release())), None, None);
    harness.get_by_label("Installed by hand – update it yourself");
    assert!(harness.query_by_label("Update the hub").is_none());
}

#[test]
fn an_updated_hub_asks_for_a_restart() {
    let mut newer = hub_release();
    newer.version.build = Some(43);
    let harness = run_own(own(portable(Some(42)), Ok(newer)), None, None);
    harness
        .get_by_label("Creative Hub build 42 is installed: close this window and start it again");
    assert!(harness.query_by_label("Update the hub").is_none());
}

#[test]
fn without_a_newer_hub_there_is_no_line() {
    for latest in [
        Err(FetchError::NoRelease),
        Ok(release(Some(41), None)),
        Ok(release(None, None)),
    ] {
        assert!(!hub_has_news(
            &own(portable(Some(41)), latest),
            41,
            Jobs::default()
        ));
    }
}
