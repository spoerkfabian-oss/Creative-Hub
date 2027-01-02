# Roadmap

| Phase | Content | Status |
|---|---|---|
| 0 | Setup and CI | done |
| 1 | Cards, local status, release query | done |
| 2 | Start, install, update (one app) | built, trial on real computers open |
| 3 | Update all | done |
| 4 | Hub self-updater | built, trial on Windows and Fedora open |
| 5 | Installer workflows | done |
| 6 | News, desktop messages, removing apps | built, trial on real computers open |

A phase starts only when every box of the phase before it is ticked. (Phase 3 was started before
the trial of phase 2 on real computers, at the owner's request.)

## Phase 0 – Setup and CI
- [x] Workspace `hub-core` + `hub-app` (binary `creative-hub`), pinned Rust, licences
- [x] CI: format, clippy, tests on Windows and Linux
- [x] README, ARCHITECTURE, ROADMAP, NOTES; agents and skills in `.claude/`

## Phase 1 – Cards, local status, release query
- [x] Catalog with the five apps; Musiton's facts exact, the others marked unverified
- [x] Installed detection: no program = not installed; `build.txt` missing or damaged = build unknown
- [x] `releases/latest` read (`build-<n>`, `v<semver>[-build.<n>]`, digest, SHA256SUMS); bad JSON, no release yet, offline and rate limit each give a plain message on the card
- [x] Status comparison tested for every case
- [x] Checks run in the background; the window never freezes
- [x] Headless UI tests check the buttons and their actions; `--demo` and `--screenshot` work

## Phase 2 – Start, install, update (one app)
- [x] Download into a private temp folder (`%TEMP%`, `~/.cache/creative-hub-update` mode 700), SHA-256 check
- [x] Windows setup / portable, Linux `pkexec apt-get` / `pkexec dnf`
- [x] Refuse while the app runs; "Locate…" to choose an install folder by hand (saved)
- [ ] Tried on Windows: Musiton setup and portable, Ungine with the administrator prompt accepted and declined
- [x] Tried on Linux with a `.deb` (owner's laptop, Musiton, 2026-12-23)
- [x] Tried on Fedora with an `.rpm` (Fedora 45 without a desktop and without the password window)

## Phase 3 – Update all
- [x] One app after the other, progress on each card; one failure does not stop the rest

## Phase 4 – Hub self-updater
- [x] A line at the top offers a newer hub; one click updates it, closes the window and starts the new one
- [x] A copy that is renamed, unpacked by hand or built by hand is never replaced
- [x] Tried with two published hub builds: `.deb` (owner's laptop, build 2 to 3, 2026-12-23)
- [ ] The same on Windows (setup and portable) and Fedora (`.rpm`)

## Phase 5 – Installer workflows
- [x] `CreativeHub-setup.exe`, `CreativeHub-portable.zip`, `.deb`, `.rpm`, `.tar.gz`; `build.txt` next to the program
- [x] Published as `build-<n>` only when all tests pass and every package was built and installed once
- [x] First release published (`build-2`, 2026-12-23)

## Phase 6 – News, desktop messages, removing apps
- [x] A card with an update says what is new in the newer build
- [x] New builds are reported on the desktop while the window is not in front or minimized, each once
- [x] "Remove…" asks first, never touches a running app, and leaves the user's own files
- [x] Installed apps first, an icon on every card, a menu for what is needed less often
- [x] "Older builds…" installs an older build; "Update all" and the desktop messages then wait for the next new one
- [x] SysMon can be updated while only its background process runs
- [x] Tried on Linux with a `.deb`: message, removal, SysMon update, going back to an older build
- [ ] Tried on Windows: message, removal of Musiton and of Ungine (administrator prompt), going back
- [x] Tried on Fedora: going back (`dnf install` takes an older file; Fedora 45 without a desktop)

## Phase 7 – The suite's window buttons
- [x] Own minimize, full size and close buttons in the top row, as in Musiton; the row moves the window, the edges resize it
- [x] "Look" > "System title bar" brings the system's title bar back; the choice is kept
- [x] Tried on the owner's Linux laptop
- [x] Tried on Wayland
- [ ] Tried on Windows

## Phase 8 – Ideas picked on 2026-12-26
- [x] A card shows what is new in every missed build, not only in the newest
- [x] An update waits until the app is closed, then starts by itself
- [x] "Install several…": tick apps, they are installed one after the other
- [x] "Report a problem": app, build, system and error text, ready to paste
- [x] Back up and restore the projects and settings of all apps, on request before every update
- [x] A settings page: look, colour, text size, how often to look for builds, desktop messages, automatic updates, space, state of the hub to copy
- [x] Recently used projects of all apps, opened in the right app (Ungine, Musiton and Knowlify already write a list that `hub_core::backup` reads)
- [x] The apps as a list or as tiles, chosen under "Settings" > "Appearance"
- [x] German, chosen under "Settings" > "General"; English stays the default
- One look for the whole suite: dropped by the owner on 2026-12-27; the names in the settings file stay fixed in case it comes back
- [x] "Update automatically", chosen per app
- [x] Project folders: a game, its songs and notes together, opened with one click
- [x] Run in the background: start with the computer, sit beside the clock, report new builds without a window
- [x] Measure all apps in the background with Timesaver, with a button that copies the summary
- [x] Before the next hub build: check that `measure::SINCE` is the first released Timesaver with `--collect`
- [ ] Hand sounds over: "Send to Musiton" in Ambiton and Soundify (contract first; built in those apps)
- [x] Moving to another computer: install all apps of a backup (projects and settings can be brought back already)
- [x] "Open terrain" in Ungine's menu starts the editor with that window in front (from Ungine's build 77 on)
- [ ] Tried with a published Ungine on a real computer
- [x] Timesaver build-24: measuring starts with the hub's window, a crash of the hub leaves a recording
- [x] That recording shows downloads, installs and removals, step by step

## Phase 9 – Picked on 2027-01-01
- [x] README in the layout of the suite, with pictures and in German; details in `docs/GUIDE.md`
- [x] "Settings" > "Overview": is everything fine?
- [x] "As .zip…": a project as one file (only its own folder, owner's choice)
- [x] A card that is up to date shows its build once; lines between the groups of settings
- [x] "Search apps" above the cards (Ctrl+F)
- [x] Plan for a video and pictures (`docs/SHOWCASE.md`); nothing is published before the Windows tests
- [x] The button names the build, the card the size of the download; cards in columns in a wide window
- [x] Administrator setups on Windows without a hidden PowerShell
- [ ] Tried on Windows

## Phase 10 – After the code audit (2027-01-02)
- [x] A download stops when more arrives than announced
- [x] A backup's size is checked before anything is restored
- [x] Workflows use actions by commit id
- [ ] `main` protected on GitHub (owner, with instructions)
- [x] `app.rs` split into smaller files
- [x] Plan for own signatures (`docs/SIGNING.md`); the owner chooses where the key lies
- [x] Desktop messages on Windows without PowerShell
- [x] Switching the measuring off and on again while Timesaver is replaced no longer ends the pause

## Phase 11 – Signed releases (owner, 2027-01-02)
Only what the owner has approved on their own device is installed. Plan and format: `docs/SIGNING.md`.
- [x] Crate `suite-signing`: Ed25519 and ML-DSA-65 together, one exact text form, attack tests.
- [ ] Approval program for Linux: make keys, show waiting builds of all apps, approve them together.
- [ ] Approval on the owner's Android phone.
- [ ] The workflow publishes builds as pre-releases until they are approved.
- [ ] The hub refuses builds without a right signature, for itself and for apps that sign.
- [ ] The other apps check signatures in their own updaters.

## Later – to look at after phase 8 (passed on by the Musiton session as the owner's wish)
- [x] A well laid out guide inside the hub, like a small book: installing, updating, going back, removing, what to do when something fails, a short page per app with its main functions and shortcuts
