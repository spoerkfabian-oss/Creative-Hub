# Architecture

## Crates

```
crates/
├─ hub-core/   # data and rules, no window, no network
│  ├─ catalog.rs   # the apps: repo, programs, install folders, release files, installer kind
│  ├─ release.rs   # GitHub release JSON, tags (build-<n>, v<semver>[-build.<n>]), checksums
│  ├─ install.rs   # is an app installed, where, which build, how (setup/portable/package)
│  ├─ status.rs    # installed vs newest; which release file fits this install
│  ├─ settings.rs  # chosen folders and installed builds, one JSON file
│  ├─ package.rs   # private download folder, address and SHA-256 check, unpacking
│  ├─ swap.rs      # replaces the files of a portable copy, all or none
│  ├─ command.rs   # the installer commands and their exit codes
│  ├─ running.rs   # which running program blocks an update
│  └─ source.rs    # ReleaseSource trait, MockSource for tests and the demo
└─ hub-app/    # the window (egui/eframe), binary `creative-hub`
   ├─ app.rs       # HubApp (eframe::App): holds the cards, drains the channel, execute(Action)
   ├─ view.rs      # cards; pure drawing that returns Actions
   ├─ worker.rs    # background checks, installs, start, locate; results over a channel
   ├─ job.rs       # one install or update from download to result; System and Installer traits
   ├─ system.rs    # RealSystem: download, process list, running installers
   ├─ computer.rs  # Computer: environment, settings and download folder for the workers
   ├─ github.rs    # GithubSource (api.github.com, one ureq agent, 10 s timeout)
   ├─ demo.rs      # --demo: made-up installs and DemoInstaller in a private cache folder
   └─ main.rs      # command line (--demo, --screenshot <png>), window
```

Dependencies point one way: `hub-app` → `hub-core`. `hub-core` never depends on egui or network code.

## Rules

1. The UI never changes state: `view::hub_ui` returns `Action`s; `HubApp::execute` is the only
   place that acts on them.
2. Everything slow runs on worker threads (`worker.rs`) and answers with a `Msg` over one
   channel, then asks egui to repaint. The UI drains the channel every frame. A check sends
   `Msg::Local` then `Msg::Latest` per app.
3. Requests only on start and "Refresh", which is disabled while a check runs (GitHub allows 60
   per hour without login). A 403 counts as the rate limit only when `x-ratelimit-remaining` is 0.
4. Installed build, first answer wins: `build.txt` in the install folder or next to the program
   (contract with the app projects); the Linux package's version; the hub's own record of what it
   installed, valid only while the program file is unchanged. Otherwise the build is unknown.
5. Release files are matched by pattern (prefix + suffix), because some apps put a version in
   the name.
6. One job at a time, in this order: pick the file, check its address, is the app closed?,
   download, SHA-256, is the app still closed?, install, look whether the new build is there. A
   job can be cancelled until it installs; from then on the window cannot be closed. "Update
   all" (`Batch` in `app.rs`) is a list of waiting jobs; each starts when the one before it
   ended, however it ended.
7. Portable copies: the new files are copied into `.creative-hub-update` inside the install
   folder, then exchanged by renaming. Replaced files are kept until the end; on an error, or at
   the next check after a crash, they are put back and added files removed. Files that are not in the archive stay.
8. Apps with `verified: false` are shown but never installed or updated.
9. Tests use a fake `System`; the demo uses `DemoInstaller`. Neither touches real installs.
