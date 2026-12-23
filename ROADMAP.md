# Roadmap

| Phase | Content | Status |
|---|---|---|
| 0 | Setup and CI | in progress |
| 1 | Cards, local status, release query | open |
| 2 | Start, install, update (one app) | open |
| 3 | Update all | open |
| 4 | Hub self-updater | open |
| 5 | Installer workflows | open |

A phase starts only when every box of the phase before it is ticked.

## Phase 0 – Setup and CI
- [x] Workspace `hub-core` + `hub-app` (binary `creative-hub`), pinned Rust, licences
- [x] CI: format, clippy, tests on Windows and Linux
- [x] README, ARCHITECTURE, ROADMAP, NOTES; agents and skills in `.claude/`

## Phase 1 – Cards, local status, release query
- [ ] Catalog with the five apps; Musiton's facts exact, the others marked unverified
- [ ] Installed detection: no program = not installed; `build.txt` missing or damaged = build unknown
- [ ] `releases/latest` read (`build-<n>`, `v<semver>[-build.<n>]`, digest, SHA256SUMS); bad JSON, no release yet, offline and rate limit each give a plain message on the card
- [ ] Status comparison tested for every case
- [ ] Checks run in the background; the window never freezes
- [ ] Headless UI tests check the buttons and their actions; `--demo` and `--screenshot` work

## Phase 2 – Start, install, update (one app)
- [ ] Download into a private temp folder (`%TEMP%`, `~/.cache/creative-hub-update` mode 700), SHA-256 check
- [ ] Windows setup / portable, Linux `pkexec apt-get` / `pkexec dnf`
- [ ] Refuse while the app runs; "Locate…" to choose an install folder by hand (saved)

## Phase 3 – Update all
- [ ] One app after the other, progress on each card; one failure does not stop the rest

## Phase 4 – Hub self-updater
- [ ] The hub updates itself like Musiton does

## Phase 5 – Installer workflows
- [ ] `CreativeHub-setup.exe`, `CreativeHub-portable.zip`, `.deb`, `.rpm`, `.tar.gz`; releases `build-<n>`; `build.txt` next to the program
