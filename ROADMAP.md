# Roadmap

| Phase | Content | Status |
|---|---|---|
| 0 | Setup and CI | done |
| 1 | Cards, local status, release query | done |
| 2 | Start, install, update (one app) | built, trial on real computers open |
| 3 | Update all | done |
| 4 | Hub self-updater | built, trial with the first releases open |
| 5 | Installer workflows | open |

A phase starts only when every box of the phase before it is ticked. (Phase 3 was started before
the trial of phase 2 on real computers, at the owner's request; so was phase 4.)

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
- [ ] Tried on Linux: one `.deb`, one `.rpm`

## Phase 3 – Update all
- [x] One app after the other, progress on each card; one failure does not stop the rest

## Phase 4 – Hub self-updater
- [x] The hub updates itself like Musiton does: offer, download with SHA-256, close, install, start again
- [ ] Tried with two real releases (needs phase 5): Windows setup and portable, `.deb`, `.rpm`

## Phase 5 – Installer workflows
- [ ] `CreativeHub-setup.exe`, `CreativeHub-portable.zip`, `.deb`, `.rpm`, `.tar.gz`; releases `build-<n>`; `build.txt` next to the program
