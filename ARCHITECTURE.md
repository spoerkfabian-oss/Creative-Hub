# Architecture

## Crates

```
crates/
├─ suite-signing/  # signed releases: the signed text, keys, the check; no window, no network
├─ hub-core/   # data and rules, no window, no network
│  ├─ catalog.rs   # the apps: repo, programs, install folders, release files, installer kind
│  ├─ release.rs   # GitHub release JSON, tags (build-<n>, v<semver>[-build.<n>]), checksums
│  ├─ install.rs   # is an app installed, where, which build, how (setup/portable/package)
│  ├─ status.rs    # installed vs newest; which release file fits this install
│  ├─ settings.rs  # chosen folders and installed builds, one JSON file
│  ├─ ungine.rs    # Ungine's terrain window: command line, first build
│  ├─ measure.rs   # Timesaver measuring without a window: command line, first build, files
│  ├─ prefs.rs     # the user's choices on the settings page
│  ├─ backup.rs    # where the apps keep settings and projects; writing and bringing back backups
│  ├─ projects.rs  # projects the apps remember, collections of them, how an app opens one
│  ├─ report.rs    # problem reports and the state of the hub as text
│  ├─ package.rs   # private download folder, address and SHA-256 check, unpacking
│  ├─ swap.rs      # replaces the files of a portable copy, all or none
│  ├─ command.rs   # the installer commands and their exit codes
│  ├─ running.rs   # which running program blocks an update
│  └─ source.rs    # ReleaseSource trait, MockSource for tests and the demo
└─ hub-app/    # the window (egui/eframe), binary `creative-hub`
   ├─ app.rs       # HubApp (eframe::App): holds the cards, drains the channel, execute(Action)
   ├─ app/         # its parts: install.rs (one app after the other), backup.rs, news.rs, tests.rs
   │               # (large files keep their tests beside them: view/tests.rs, job/tests.rs, backup/tests.rs)
   ├─ view.rs      # cards; pure drawing that returns Actions
   ├─ settings_view.rs # the settings page; pure drawing like view.rs
   ├─ health_view.rs # the overview on the settings page: is everything fine?
   ├─ background.rs # the hub without a window: symbol beside the clock, one at a time
   ├─ language.rs    # English to German, when a text is shown
   ├─ projects_view.rs # the page with projects and collections; pure drawing
   ├─ guide.rs     # the guide: its text and pages
   ├─ worker.rs    # background checks, installs, start, locate; results over a channel
   ├─ job.rs       # one install or update from download to result; System and Installer traits
   ├─ activity.rs  # shows the threads of jobs in the recordings of Timesaver
   ├─ look.rs      # colours, shapes and font of the suite, dark and light
   ├─ window_bar.rs # own window buttons, moving and resizing the window (from Musiton)
   ├─ icons.rs     # the app icons on the cards
   ├─ system.rs    # RealSystem: download, process list, running installers
   ├─ computer.rs  # Computer: environment, settings and download folder for the workers
   ├─ github.rs    # GithubSource (api.github.com, one ureq agent, 10 s timeout)
   ├─ demo.rs      # --demo: made-up installs and DemoInstaller in a private cache folder
   └─ main.rs      # command line (--demo, --screenshot <png>), window
```

`packaging/` and `scripts/` make the Linux packages, `crates/hub-app/Cargo.toml` describes the Windows
setup, and `.github/workflows/installer.yml` builds, tries and publishes all of it.

Dependencies point one way: `hub-app` → `hub-core`. `hub-core` never depends on egui or network code.

## Rules

1. The UI never changes state: `view::hub_ui` returns `Action`s; `HubApp::execute` is the only
   place that acts on them.
2. Everything slow runs on worker threads (`worker.rs`) and answers with a `Msg` over one
   channel, then asks egui to repaint. The window drains the channel every frame, in
   `App::logic`: eframe calls that also while the window is minimized, but not `App::ui`. A check sends
   `Msg::Local` then `Msg::Latest` per app.
3. Requests only on start, on "Refresh" (disabled while a check runs) and as often as chosen while
   the window is open: every hour, 6 hours (at first) or day, or never (GitHub allows 60 per hour
   without login). That check asks only for the
   releases and leaves the cards as they are; without an answer the known release stays. A 403 counts as the rate limit only when `x-ratelimit-remaining` is 0.
4. Installed build, first answer wins: `build.txt` in the install folder or next to the program
   (contract with the app projects); the Linux package's version; the hub's own record of what it
   installed, valid only while the program file is unchanged. Otherwise the build is unknown.
5. Release files are matched by pattern (prefix + suffix), because some apps put a version in
   the name.
6. One job at a time, in this order: pick the file, check its address, is the app closed?,
   download, SHA-256, is the app still closed?, install, look whether the new build is there. A
   job can be cancelled until it installs; from then on the window cannot be closed. "Update
   all" (`Batch` in `app.rs`, `app/install.rs`) is a list of waiting jobs; each starts when the one before it
   ended, however it ended.
7. Portable copies: the new files are copied into `.creative-hub-update` inside the install
   folder, then exchanged by renaming. Replaced files are kept until the end; on an error, or at
   the next check after a crash, they are put back and added files removed. Files that are not in the archive stay.
   If a folder inside the install folder is a link, the update is refused: it leads outside.
8. A Windows folder without an uninstaller that was chosen with "Locate…" is a `ChosenFolder`: it
   could be the user's own build. Its card asks before the first update; the answer is saved and
   holds until another folder is chosen. The job itself refuses such a folder too.
9. The package manager is found per app: the one that lists the app updates it. A fresh install
   uses the system's own (Debian-like only if dpkg lists `base-files`).
10. Apps with `verified: false` are shown but never installed or updated.
11. The hub itself is `catalog::HUB`, not in the catalog. `Computer::hub` is the running copy; only
    its own folder is looked at. Its update is a normal job that runs while the hub runs; then the
    new program is started and the window closes. If it does not start, the window stays open and
    says so.
12. An app is never replaced while it runs. The one exception is a process that works without a window
    and goes on as the new version by itself (`AppInfo::background`, SysMon; owner decision 2026-12-26).
    It does not block a removal either: it ends by itself within seconds when its program is gone,
    and the user has no window to close.
13. Removing is a job too: only setup and package installs, after a question on the card, with the
    app's own uninstaller or the package manager. A folder without an uninstaller is left alone.
14. New builds are told on the desktop once every answer of a check is there, each build once, and
    not while the window is in front.
15. Going back to an older build is the normal install job with an older release (`releases?per_page=30`,
    asked for only when the user opens the list). The newest build at that time is saved as `skipped`;
    "Update all" and the desktop messages leave it out, the card's own "Update" does not. "Update all"
    starts with the hub: once its files are replaced (`Msg::HubInstalled`), the apps still waiting are
    saved as `waiting`, and the new hub goes on with them after its first check
    (`HubApp::go_on_with_left`). If the hub cannot be updated, the running one goes on with them.
16. An install that finds the app running becomes `Pending`: every 5 seconds a worker looks whether the
    app is closed (`Installer::closed`), then the normal job starts, with all its checks. It is kept in
    memory only: closing the hub forgets it.
17. When an update skips builds, the list of builds is asked for once per newest build, so that the
    card also shows what was new in the missed ones. A full check costs at most two requests per app.
18. "Start" keeps what the app writes to its error output in the private download folder
    (`output-<app>.txt`, replaced at every start). A problem report is built from it on a worker
    (`hub_core::report`), with the home folder shown as `~`. Nothing is sent. While the hub is open
    it shortens the file to its end once it is longer than 1 MB.
19. Automatic updates go through the normal batch. No build is started by itself after somebody or
    something started it before in this run; one that was cancelled or whose installer failed is
    remembered (`stopped` in the settings) and not tried again after a restart either. A failed or
    waiting automatic update is reported like any new build.
20. A backup is a plain zip file, `creative-hub[-<app>]-<UTC time>.zip`, with `backup.json` as its
    list of contents (version 1). It is written as `.part`, read back completely, then renamed. Per
    kind (everything, or one app) the chosen number stays; only files with exactly such a name are
    ever deleted. `PLACES` in `backup.rs` says where each app keeps settings; caches, logs, session
    files and Ungine's signing keys stay out, links are not followed.
21. Bringing back overwrites nothing. Settings go only to the places in `PLACES`, never to a path from
    the backup; what they replace is moved into `before restore <time>` in the same folder. Projects
    go to where they were below the home folder, or beside it if something is there; never into
    hidden folders or `AppData`. The hub's own settings are in the backup, but are not brought back.
22. A backup of everything is a job of the hub itself (`AppId::Hub`, `Stage::Saving` or `Restoring`),
    so nothing is installed at the same time. "Back up an app before its update" runs in the
    worker right before the install, once the app is closed; if it fails, nothing is updated.
23. Projects come from the lists that Ungine, Musiton and Knowlify write themselves; the hub never
    changes those lists. An app opens a project from its command line: Ungine and Musiton
    `<file>`, Knowlify `--vault <folder>`. A collection (`collections` in the settings file) only
    remembers places, and its projects go into every backup.
    "As .zip…" packs one project with the same code (`backup::pack`): `<name> <UTC time>.zip` with one
    folder and no list, never into the project itself. It is a job of the hub like a backup.
24. `backup.json` also names the installed apps (`apps`). "Install" on the page of a backup installs
    those that this computer lacks, exactly like "Install several…".
25. `--background` runs the same `HubApp` without a window (`step_without_window`), with a symbol
    from `tray-icon` (Linux over D-Bus with `ksni`, no GTK). It holds `background.lock` in the
    settings folder. A window that opens writes `background.stop` and waits up to 3 seconds; the
    background finishes an install, stops a download and ends. A closed window starts it again if
    that is switched on. `Store::change` reads the file again first, so two hubs never undo each
    other's changes. Which builds the user was told of is in the settings file (`told`).
26. Starting with the computer: `~/.config/autostart/creative-hub.desktop`, or on Windows the value
    `CreativeHub` under `HKCU\...\CurrentVersion\Run`. Off at first.
27. The code writes every text in English, in background threads too. `language::tr` translates it
    where it is drawn, from a table whose `{}` stand for anything (`"Newest: {}"`). An unknown
    text stays English. Names and paths go through `plain_row`, not `row`. A new visible text needs
    a line in the table, a new chapter of the guide a German one. Reports for Claude and what the
    apps' releases say stay English.
28. One look for the suite: other apps may read `look`, `text` and `language` from the hub's
    settings file (never write it). These names and their values stay as they are; new values may
    be added, so an unknown one counts as not chosen. The accent colour is not shared: every app
    has its own on purpose.
29. Measuring in the background (`hub_core::measure`, `Prefs::measure`, on at first): the hub starts
    `timesaver --collect`, which goes on without the hub; its files and rules are in Timesaver's
    `docs/MEASUREMENTS.md`. Only a Timesaver from `measure::SINCE` on is started that way: older ones
    open a window. Installing or removing Timesaver first runs `--collect-stop`, because Windows
    cannot replace a running program. `measure::pause` keeps the apps, which start it by themselves,
    from doing so meanwhile; `HubApp::keep_measuring` starts it again once the job is over. It starts with the hub's window, never with the hub beside the clock, which
    may start with the computer (owner). `measure::allow` writes `collect.off` into the folder of the
    results while the user does not want it; Timesaver's own window respects that. The
    hub's own window is measured with `trace-client` (`zone!`, `frame_mark!`), whose crash memory
    keeps the last seconds on the disk until the window closes normally. Every install and removal is
    a thread of its own there ("Install Musiton"; `activity.rs`), with a zone per step (`job.rs`).
30. Tests use a fake `System`; the demo uses `DemoInstaller`. Neither touches real installs:
    in the demo "Locate…" gives a made-up folder without asking.
