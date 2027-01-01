# Notes

## Owner decisions
- 2026-12-23: Creative Hub is written in Rust, Windows first, Linux too. Built with the agents (planner, coder-a + coder-b, code-reviewer).
- 2026-12-23: Licence MIT OR Apache-2.0 (like Musiton).
- 2026-12-23: Knowlify and SysMon join as sixth and seventh app.
- 2026-12-24: Vaultiton (archive for presets and assets) joins as eighth app. Its facts come from its own release workflow and first release.
- 2026-12-26: SysMon may be updated while only its background process (`--background`) runs. Next features: what is new, desktop messages, removing apps. Agents only for changes to installing, updating, removing and publishing.
- 2026-12-23: Phase 3 starts before the trial of phase 2 on real computers.
- 2026-12-23: The hub asks before it first updates a Windows folder chosen by hand; it looks for new builds by itself; "Update all" leaves out unknown builds.

- 2026-12-26: The hub takes ideas for its layout from ArtCraft and the ArtCraft Toolbox (sections "Installed" and "Available", icons, a menu per app). Ideas only: no code, pictures or icons are taken over. Corners stay square, colours and font stay the suite's. Only the hub for now, not the other apps.
- 2027-01-01: All READMEs of the suite get the same layout, with pictures and a German version (`README.de.md`, an exception to "documentation in English"). The layout is in the Knowledge repository, `Creative-Hub-Handover.md`. Each app's session changes its own; Vaultiton waits until the owner opens a session for it.
- 2027-01-01: Picked for the hub: overview, project as `.zip` (only the project's folder), tidier cards and settings. Not picked: last projects on the main page. Later that day: a search field for the apps. A draft of a web page for the suite stays outside this repository until the owner wants it public.

## Contracts with the app projects
- Each app writes `build.txt` (only the build number and a newline) next to its program, in every kind of install. Agreed with the Ambiton, Musiton and Knowlify sessions. Soundify ships it (setup and `.tar.gz`; its `.deb` has the build in the version); the other apps add it themselves (owner decision 2026-12-23).
- Releases are tagged `build-<n>`; Ungine also publishes `v<version>` releases. SHA-256 comes from GitHub's asset `digest`, or from a `SHA256SUMS`/`SHA256SUMS.txt` file.

- What phase 5 must deliver for the hub's own updater: the file names in `catalog::HUB`, program `creative-hub(.exe)` directly in the archive or install folder, `/opt/creative-hub` and package name `creative-hub` on Linux, `build.txt` next to the program in every package, package version `0.1.0.<n>`, and `CREATIVE_HUB_BUILD=<n>` set while building. The portable `.zip` holds only `creative-hub.exe` and `build.txt`: a hub in Downloads would otherwise replace the user's own files of the same name (`README.md`, …).

## Open issues
- Phase 4 was built twice by mistake. Branch `claude/ecstatic-hawking-a92f71` keeps the other version (a helper program that installs after the hub has closed) as a reference; it is not to be merged.
- The hub's own update was tried for real only with the `.deb`; Windows and Fedora are open.
- If the power fails in the instant between moving the old hub away and putting the new one in place, no hub program is left. The old one is in `.creative-hub-update\old` in the hub's folder and can be moved back by hand; a new download works too.
- A `build.txt` of something else beside a portable hub is taken for the hub's own: the hub then offers a wrong update or none.
- After an own update Windows' list of installed programs still shows the version of the last setup.
- Installing, updating and starting was tried on a real computer only with a `.deb`; Windows and Fedora are open (see ROADMAP).
- Knowlify's facts were checked against the files of its first release (`build-1`) and its release workflow on 2026-12-24. Claude Code can keep `knowlify-cli` running from the install folder; the hub then asks to close it, although Knowlify's own setup would end it. A `knowlify-cli` that runs from elsewhere (a portable copy) does not stop an installation, and the setup ends it unasked.
- Between the last "is it closed?" check and the setup an app could still be started; the cargo-packager setups then close it.

## Technical decisions
- The look (colours, shapes, the font Inter) is taken over from Musiton (`crates/musiton-ui/src/look.rs`) and kept in `look.rs`; dark is the default, the choice is saved as `light` in the settings. The setup and the Linux packages carry the font's licence as a file; the portable zip does not (only two files, see above), there it is in the font's own data fields.
- The app icons in `crates/hub-app/assets/apps/` are copies from the apps' own repositories; if an app gets a new icon, its copy must be replaced.
- The menu button is "•••", because the font Inter has no "⋮".
- Release files are matched by prefix + suffix; an empty suffix means the exact name (so `Musiton-setup.exe` does not match `Musiton-setup.exe.sig`).
- Tags: `build-<n>`, `v<major>.<minor>[.<patch>][-<prerelease>]`, optionally ending `-build.<n>`. Only a build number is compared; a semver-only release shows its version but offers no update.
- A fresh Windows install takes the setup file only.
- Facts of Ungine, Musiton, Ambiton and Soundify were read from their release workflows on 2026-12-23. Ungine's program is `bin/UngineEditor`, its setup needs the administrator; Soundify's `.deb` installs to `/usr/bin`.
- SysMon's facts were checked against the files of its first release (`build-1`) on 2026-12-24. It is for Linux only and has no `.rpm`, so on Windows and Fedora its card says that there is no download. Package and folder are `sysmon-desktop`, because Microsoft has a `sysmon` for Linux.
- Timesaver's facts were checked against the files of its first release (`build-4`) on 2026-12-23. Its folder also holds the command line tool `trace-app`; if that runs, it blocks an update too.
- What is new comes from the text of the release, at most six lines, without commit prefixes, merge lines and download lists. The apps put the first line of their commit or the title of the merged pull request there; the hub's own releases do the same. SysMon's releases carry a fixed text, which is not shown.
- Desktop messages go through `notify-send` (Linux) and a toast by PowerShell (Windows, untested; only with the setup's Start menu entry, so a portable copy only flashes in the task bar). They need the hub to be open; it does not run in the background.
- egui's clock stands still while the window is minimized, so the hourly check has its own.
- Only setup and package installs can be removed. Uninstallers run with `/S _?=<folder>`, so the hub can wait for them; they then cannot delete themselves, which the hub does. In `Program Files` (Ungine) `Uninstall.exe` stays behind, harmless.
- Setups run without questions: cargo-packager with `/P`, Ungine with `/S` through PowerShell (administrator prompt). `/D=` names the present folder on updates.
- No checksum (neither GitHub's digest nor a checksum list) = no installation.
- The Windows setups end every running program of the app's name, in any folder. So the hub refuses a setup while such a program runs anywhere, even for a fresh install. The same holds for helper programs such as `trace-app.exe` (`helpers_windows` in the catalog): their files are locked while they run. `ffmpeg.exe` and `musiton-mcp.exe` do not count: other programs and Claude's plugin run copies of their own.
- Linux `.tar.gz` files are not installed by the hub: they have no installer and no package manager to update or remove them. Use the `.deb` or `.rpm`.
- Settings: `%APPDATA%\CreativeHub\settings.json`, `~/.config/creative-hub/settings.json`, format version 1. A damaged file is kept as `settings.bad`; a file of a newer version is never overwritten.
- Exception to "temporary files live in `%TEMP%`": checked files of a portable update are staged inside the install folder, because renaming works only on one drive.
- CI: this repository uses SHA-256 commits; `actions/checkout@v5` needs `GIT_DEFAULT_HASH: sha256` for that.
- Installs on Linux that no package manager lists are "Unmanaged": shown, never updated by the hub. On Windows a portable folder chosen by hand is updated only after the user agreed (`folder_agreed` in the settings).
- The hourly check runs on egui's clock, so a minimized window may ask only when it is shown again.
- Own update on Windows: always file by file from the portable `.zip`, also for a setup install. Windows lets the file of a running program be moved; a setup would run after the hub has closed, so nobody could report a failure.
- A file exchange counts as finished only once the file `finished` is written in the staging folder; without it the old files are put back. The program goes last. The old hub program is deleted by the next check after it has ended.
- A hub in the same folder as an app is not updated: both would share one `build.txt`.
- Release builds have no console window on Windows, so a hub that cannot start says why in a message window (on Linux only where `zenity` is installed). Debug builds only print it.
- Releases: every push to `main` that changes more than texts publishes `build-<run number>`, but only if the tests pass and all packages were built and installed once. The five newest stay. The files are not signed (a certificate costs money).
- A hub built by hand (no `CREATIVE_HUB_BUILD`) never looks for its own updates.
- `build.txt` may start with a UTF-8 BOM (Notepad, PowerShell 5).

## History
- 2026-12-23: phase 0 (workspace, CI, docs, agents).
- 2026-12-23: phase 1 (coder-a: hub-core; coder-b: hub-app; cross-reviewed): cards, local status, release query, `--demo`, `--screenshot`. 45 + 20 tests.
- 2026-12-23: CI repaired (it had never got past the checkout). Phase 2 built: install, update, start, "Locate…", cancel, settings.
- 2026-12-23: Phase 3 built: "Update all" with waiting apps, cancel per app, a summary at the end.
- 2026-12-23: Hourly check, question before updating a chosen folder, "Locate…" also for installed apps, package manager per app; the demo can no longer write into a real app's folder.
- 2026-12-23: Phase 4 built before phase 5 (owner decision): the hub updates itself.
- 2026-12-23: Phase 5 built (owner decision, with the trials of phases 2 and 4 still open): app icon, setup, portable copy, Linux packages, release workflow.
- 2026-12-23: Timesaver can be installed and updated.
- 2026-12-24: SysMon can be installed and updated (`.deb`).
- 2026-12-24: new look like Musiton's, dark and light; the button of a missing app is now called "Download & install".
- 2026-12-24: Knowlify can be installed and updated; the blue buttons react to the mouse and the Tab key.
- 2026-12-26: phase 6: news on the cards, desktop messages, removing apps, SysMon's background process no longer blocks its update.
- 2026-12-26: "Older builds…" added (owner picked it from a list of ideas; the ideas for the other apps went to their sessions). The apps keep their five newest builds, so the hub can go back at most four.
- 2026-12-26: The owner tried `build-10` on their Linux laptop and reported that everything worked. Windows and Fedora are still untried.
- 2026-12-26: Window buttons from Musiton (owner: all apps of the suite get them). Copied, not shared as a crate: the apps are separate repositories. "Light look" moved into a "Look" menu, because the top row has to fit into the smallest window (520 points). Tried with a mouse under X11 (openbox) only.
- 2026-12-26: The lock on the download folder is released explicitly; a program started at the same moment could hold it an instant longer (a test failed now and then).
- 2026-12-26: The owner tried `build-11` on their Linux laptop (window buttons) and reported that everything worked. The laptop runs Wayland, which the hub uses directly.
- 2026-12-26: Phase 8 begun: missed builds, waiting for a closed app, installing several apps. A waiting update is not saved: an update that starts days later without a click would surprise. Quick start by typing was not picked.
- 2026-12-26: Problem reports and automatic updates. The error output goes into a file, not a pipe: an app that outlives the hub would crash when it writes into a closed pipe. Picked too: project folders, background, handing sounds over, short guides, moving; the idea pad and the disk space view were not picked.
- 2026-12-27: Review of problem reports and automatic updates, all six findings fixed: other spellings of the home folder in reports, automatic updates that could not be switched off, came back after "Cancel" or asked for the password at every start, and unlimited error output. Known limit: the output of an app that outlives the hub is shortened only at its next start.
- 2026-12-27: Settings page and backup, as the owner agreed ("alles wie empfohlen"): dark at first, six fixed colours, always square corners, English, check every 6 hours, automatic updates off until switched on, no search below about 12 apps, 5 backups stay, no backup before updates until switched on. The "Look" menu is gone; its entries are under "Appearance".
- 2026-12-27: Where the apps keep their data was read in their source code. Ungine (`recent_projects.json`), Musiton (`recent_projects` in `settings.json`) and Knowlify (`last-vault.txt`) already list their projects, so no contract was needed. If an app moves its files, `PLACES` in `backup.rs` must follow.
- 2026-12-27: Known limits of backups: Ungine's signing keys are left out, because a backup may lie in a cloud folder; Vaultiton's index is copied as it is, so close Vaultiton first; times in file names are UTC.
- 2026-12-27: Review of the backups, six findings fixed: other spellings of `AppData` in a backup made by someone else, the newest backup was deleted when the clock was wrong, an incomplete backup before an update was not mentioned, settings kept twice within a second, the result of a backup vanished when an automatic update began, left-out folders (keys) could be brought back.
- 2026-12-27: Projects, collections, guide and moving to another computer. No contract was needed: the apps already write lists of their projects and open one from the command line. The guide says only what stands in the apps' READMEs; a change there should be followed in `guide.rs`.
- 2026-12-27: "Back" is on the left, because "Update all" appears at the right end of the row and a double-click started updates.
- 2026-12-27: Build 12 was never published: on `main` a test clicked a button outside its window, because a longer random folder name on Windows took more lines. Tests of pages with paths need a high window.
- 2026-12-27: Known limits: collections are not brought back by a backup (the hub's own settings never are); the order of songs follows the time their file was changed, because Musiton's list has no times.
- 2026-12-27: Builds 12 and 13 do not exist as releases; the settings page and backups came out as build 14.
- 2026-12-27: Background: X closes the hub completely until "Go on without a window" is switched on (owner's choice). Tried on Linux with a stand-in for the symbol bar: symbol, menu, opening, closing, quitting. The Windows code only compiles and passes clippy; the symbol there and on real desktops is not tried. GNOME without an extension for such symbols shows none; messages come all the same.
- 2026-12-27: Agreed with Ungine's session: `UngineEditor [project] --window terrain` comes, the first build with it will stand in Knowledge (`Ungine.md`, "Contracts"); until then the hub must not pass it. Generated worlds lie in the project folder, so backups have them; `Saved/Cache` and `Saved/Trash` are left out.
- 2026-12-27: Review of the background, five findings fixed: every check looks at the computer first (a removed app came back as an automatic update), a new background waits for the old one that still installs, a backup of one app names that app, a settings file of a newer hub is never overwritten, no background beside a second window (`window.lock`).
- 2026-12-27: Tiles (`Layout`), list stays the default. A tile has a fixed height; what is new and hints are shown under the mouse, and a card with a question or a problem takes the whole width as in the list.
- 2026-12-27: The owner did not want the other apps' sessions asked about "Send to Musiton" now; that idea waits.
- 2026-12-27: German as a choice (agreed as "later"). The table was checked by letting all tests report texts without a translation; only names, paths and numbers were left. The system's own error texts come in the system's language.
- 2026-12-27: One look for the suite needs no file of its own: the hub's settings file already holds what is needed, and a test keeps the names. Proposed in Knowledge, not agreed with any app yet, so the hub shows no switch for it.
- 2026-12-27: The owner does not need one look for all apps. No app was asked; every app keeps its own.
- 2026-12-27: "Send to Musiton" started after all (owner): a shared folder, no program is started and no port is used, so it also works while Musiton is closed. The contract stands in Knowledge (`Creative-Hub.md`); the three apps build it, the hub only adds the folder for received sounds to its backups once Musiton names it.
- 2026-12-27: Measuring in the background (owner's wish): Timesaver collects and sums up, the hub starts and ends it. Off at first, because the cost was measured only for Musiton (4.4 % load without, 4.6 % with), not for Soundify's sound. `measure::SINCE` (22) is a guess until Timesaver has published it: check it before a hub build.
- 2026-12-27: Measuring was reviewed; fixed: a Timesaver that does not end gives a clear message instead of trying the update again every few seconds, and nothing starts measuring while another hub installs. Tried on Linux with the hub and Timesaver's unreleased branch: start, measuring a demo program, going on after the hub closed, ending. Not tried: Windows, updating Timesaver while it measures.
- 2026-12-27: Timesaver `build-22` is out and is the first with `--collect`, so `measure::SINCE` is right; tried on Linux with the published file.
- 2026-12-27: Soundify measured the cost of recording: 43.1 % audio load without, 43.8 % with (demanding sound, Linux, into a file), within the noise. The switch stays off at first until the owner decides otherwise.
- 2026-12-27: "Send to Musiton": Musiton and Soundify have built their parts, neither is published yet. Backups include Musiton's folder for received sounds (`received`).
- 2026-12-31: Measuring is on at first and starts when the user starts an app from the hub, not with the computer (owner: automatically, in the background, for as many programs as possible). After an update of Timesaver it goes on by itself only if an app was started since the hub opened. Build 18 had written its "off" as `measure`; the new name `measure_apps` ignores that. Tried on Linux with the published Musiton 215, Soundify 52, Knowlify 10 and SysMon 16 at once: all connect by themselves. Soundify and Knowlify do not tell their name. Ambiton and Vaultiton do not measure in their releases. Known: the hub draws only when something changes, so its longest frame time includes standing still; the work time counts. Not tried: Windows by hand, Ungine in this trial. Apps started without the hub are measured only if Timesaver already measures.
- 2026-12-31: "Open terrain" for Ungine (owner's wish). The hub passes `--window terrain` without a project, so Ungine first shows its project browser. Only for builds known to be 77 or newer: its tag `build-77` has the argument, `build-75` does not. Not tried with a running Ungine.
- 2027-01-01: `trace-client` raised to Timesaver's `build-24` (owner). Measuring now starts with the hub's window, still not with the computer. The hub uses `Session::connect`, not `Session::live`: that one starts any installed Timesaver, and builds before 22 would open a window. Crash memory is on while the switch for measuring is on; the hub without a window has none.
- 2027-01-01: Installs and removals are in the recordings of Timesaver (owner), with the steps "Back up", "List running programs", "Download checksums", "Download", "Check download", "Unpack", "Replace files", "Run installer" and "Run uninstaller". Tried on Linux: a program with the hub's job code was killed in the download and in the installer (network and installer made up); Timesaver 24 shows that step as the last one. Not recorded: version numbers, backups made by hand, and jobs of the hub without a window. The published hub 23, when killed, is listed by Timesaver 24 under "Recordings" and gets a report.
- 2027-01-01: Phase 9 built. The pictures in `docs/images/` come from `--demo` in a copy of the code with newer made-up builds; that change is not in the repository. Packing a project was tried in the running demo on Linux. Timesaver missing or switched off counts as fine in the overview, because the apps work without it. A backup older than 30 days is pointed out.
- 2027-01-01: Apps start Timesaver's collector by themselves when they open (client from build-24 on). While the hub replaces or removes Timesaver, `measure::pause` therefore writes `collect.off` with a text of its own and deletes it afterwards; an empty file is the user's choice and stays. Tried for real on Linux with the published `.deb` files and the hub's job code: Timesaver 24 to 28 while it measured; installing, updating, going back and removing Timesaver 27/28, Soundify 67/70, Knowlify 16/18, SysMon 19/20 and Musiton 221/222; installing and removing Ambiton 21 and Vaultiton 2. Only the password question (`pkexec`) was left out. The names of all files of the newest releases fit the catalogue, except Ungine's, which were not looked at. Soundify's `.rpm` was missing and is offered now.
- 2027-01-01: The same on Fedora 45 (the official container image, dnf5) with the published `.rpm` files and the hub's job code: installing, updating, going back and removing Timesaver 27/28, Soundify 67/70, Knowlify 16/18 and Musiton 221/222; installing and removing Ambiton 21 and Vaultiton 2. `dnf install` takes an older file without an extra option. Not checked there: the names of the needed libraries (Fedora's servers were out of reach, an empty package stood in for them), the password window, and a desktop.
- 2027-01-01: Ungine's published `.deb` files (builds 83, 86, 88) were installed, updated, taken back and removed the same way; their names fit the catalogue. Ungine has no `.rpm`.
- 2027-01-01: Owner: "Update all" updates the hub too, and first. It works from the first build that has this on: the hub that is replaced has to know it. Automatic updates still leave the hub out.
