//! Installs, updates, takes back and removes the published apps with the hub's own code, on this
//! computer. Runs only on GitHub's computers, which are thrown away afterwards: see
//! `.github/workflows/try-installs.yml`. Names of apps as arguments; without any, all apps.

use std::path::Path;
use std::process::Command;

use anyhow::{bail, ensure, Context};
use hub_app::computer::Computer;
use hub_app::github::GithubSource;
use hub_app::job::{Installer, Progress, System};
use hub_app::system::RealSystem;
use hub_core::catalog::{catalog, AppId, AppInfo, Platform};
use hub_core::install::{InstallKind, Installed};
use hub_core::measure;
use hub_core::release::Release;
use hub_core::source::ReleaseSource;

fn main() -> anyhow::Result<()> {
    ensure!(
        std::env::var_os("GITHUB_ACTIONS").is_some(),
        "this installs and removes real apps: it runs only on GitHub's computers"
    );
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let computer = Computer::real().context("the home folder is unknown")?;
    let platform = computer.env.platform;
    let mut failed = Vec::new();
    for app in catalog() {
        let asked = wanted.is_empty() || wanted.iter().any(|w| w == app.id.key());
        if !asked || (platform == Platform::Windows && app.assets.setup.is_none()) {
            continue;
        }
        println!("== {}", app.name);
        if let Err(e) = try_app(&computer, app) {
            println!("   FAILED: {e:#}");
            failed.push(app.name);
        }
    }
    ensure!(failed.is_empty(), "failed: {}", failed.join(", "));
    Ok(())
}

/// Installs the newest build of `app`, goes back, updates and removes it.
fn try_app(computer: &Computer, app: &'static AppInfo) -> anyhow::Result<()> {
    let found = computer.detect(app);
    ensure!(
        found == Installed::NotInstalled,
        "already there, so nothing was touched"
    );
    let releases = GithubSource::default().all(app.repo)?;
    let mut builds = releases.iter().filter(|r| r.version.build.is_some());
    let newest = builds.next().context("no build is published")?;
    let older = builds.next();
    install(computer, app, newest, "installed")?;
    if let Some(older) = older {
        install(computer, app, older, "went back")?;
        if app.id == AppId::Timesaver {
            start_measuring(computer, app)?;
        }
        install(computer, app, newest, "updated")?;
    }
    RealSystem::default().remove(computer, app)?;
    ensure!(
        computer.detect(app) == Installed::NotInstalled,
        "it is still there after the removal"
    );
    println!("   removed");
    match older {
        Some(older) if computer.env.platform == Platform::Windows => {
            try_portable(computer, app, older, newest)
        }
        _ => Ok(()),
    }
}

/// Installs `release` and checks that its build is found afterwards.
fn install(
    computer: &Computer,
    app: &'static AppInfo,
    release: &Release,
    what: &str,
) -> anyhow::Result<()> {
    RealSystem::default()
        .install(computer, app, release, &Progress::default())
        .with_context(|| format!("not {what}: build {:?}", release.version.build))?;
    match computer.detect(app) {
        Installed::Installed { build, kind, .. } if build == release.version.build => {
            println!("   {what}: build {build:?} ({kind:?})");
            Ok(())
        }
        other => bail!("not {what}: {other:?} was found"),
    }
}

/// Lets the installed Timesaver measure, so that the next install has to end it first.
fn start_measuring(computer: &Computer, app: &AppInfo) -> anyhow::Result<()> {
    let program = measure::program(&computer.detect(app), computer.env.platform);
    let program = program.context("this build cannot measure in the background")?;
    let system = RealSystem::default();
    system.measure(&program, true)?;
    for _ in 0..30 {
        if system.processes()?.iter().any(measure::is_measuring) {
            println!("   measures while it is updated");
            return Ok(());
        }
        system.pause();
    }
    bail!("the measuring did not start")
}

/// Updates the portable version of `app` in a folder of its own.
fn try_portable(
    computer: &Computer,
    app: &'static AppInfo,
    older: &Release,
    newest: &Release,
) -> anyhow::Result<()> {
    let Some(pattern) = app.assets.portable else {
        return Ok(());
    };
    let asset = older.assets.iter().find(|a| pattern.matches(&a.name));
    let asset = asset.context("the older build has no portable version")?;
    let dir = std::env::temp_dir().join("try installs").join(app.id.key());
    std::fs::create_dir_all(&dir)?;
    let file = dir.with_extension("zip");
    let system = RealSystem::default();
    system.download(&asset.url, &file, u64::MAX, &Progress::default())?;
    let status = Command::new("tar")
        .arg("-xf")
        .arg(&file)
        .arg("-C")
        .arg(&dir)
        .status()?;
    ensure!(status.success(), "the .zip could not be unpacked");
    let folder = folder_of_program(&dir, app, computer.env.platform)?;
    computer.store().change(|s| {
        s.set_folder(app.id, folder.clone());
        s.agree_to_folder(app.id, &folder);
    })?;
    let kind = match computer.detect(app) {
        Installed::Installed { kind, .. } => Some(kind),
        Installed::NotInstalled => None,
    };
    ensure!(
        kind == Some(InstallKind::Portable),
        "found as {kind:?}, not as a portable version"
    );
    install(computer, app, newest, "portable version updated")
}

/// The folder in `dir` that holds the program of `app`: a `.zip` may have one folder around all.
fn folder_of_program(
    dir: &Path,
    app: &AppInfo,
    platform: Platform,
) -> anyhow::Result<std::path::PathBuf> {
    let inner = std::fs::read_dir(dir)?.filter_map(|entry| Some(entry.ok()?.path()));
    std::iter::once(dir.to_owned())
        .chain(inner)
        .find(|d| d.join(app.program(platform)).is_file())
        .context("the program is not in the .zip")
}
