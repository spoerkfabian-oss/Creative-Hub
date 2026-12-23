# Architecture

## Crates

```
crates/
├─ hub-core/   # data and rules, no window, no network
│  ├─ catalog.rs   # the five apps: repo, exe names, install folders, release file patterns
│  ├─ release.rs   # GitHub release JSON, tags (build-<n>, v<semver>[-build.<n>]), checksums
│  ├─ install.rs   # is an app installed, where, which build (build.txt), how (setup/portable/package)
│  ├─ status.rs    # installed vs newest; which release file fits this install
│  └─ source.rs    # ReleaseSource trait, MockSource for tests and the demo
└─ hub-app/    # the window (egui/eframe), binary `creative-hub`
   ├─ app.rs       # HubApp (eframe::App): holds the cards, drains the channel, execute(Action)
   ├─ view.rs      # cards; pure drawing that returns Actions
   ├─ worker.rs    # background checks, results over a channel
   ├─ github.rs    # GithubSource (api.github.com, one ureq agent, 10 s timeout)
   ├─ demo.rs      # --demo: made-up installs in a private cache folder + MockSource::demo()
   └─ main.rs      # command line (--demo, --screenshot <png>), window
```

Dependencies point one way: `hub-app` → `hub-core`. `hub-core` never depends on egui or network code.

## Rules

1. The UI never changes state: `view::hub_ui` returns `Action`s; `HubApp::execute` is the only
   place that acts on them.
2. Network and disk checks run on worker threads (`worker::refresh`), one per app; each sends
   `Msg::Local` then `Msg::Latest` and asks egui to repaint. The UI drains the channel every frame.
3. Requests only on start and "Refresh", which is disabled while a check runs (GitHub allows 60
   per hour without login). A 403 counts as the rate limit only when `x-ratelimit-remaining` is 0.
4. Installed build: `build.txt` next to the program, holding only the build number (contract
   with the app projects). Missing program = not installed; missing `build.txt` = build unknown.
5. Release files are matched by pattern (prefix + suffix), because some apps put a version in
   the name.
