# Creative Hub

A tiny, fast launcher for the Creative suite: **Ungine** (game engine), **Musiton** (DAW),
**Ambiton** (foley and sound-effect synth), **Soundify** (wavetable synth), **Timesaver**
(profiler), **Knowlify** (notes and canvas), **SysMon** (system monitor) and **Vaultiton**
(archive for presets and assets). For Windows 10/11 and Linux.

It shows one card per app, the installed apps first, with the installed build and the newest build
on GitHub, and buttons to download and install, start and update. "•••" opens a menu with the rest:
open the app's folder, "Locate…", "Older builds…" (go back if a new build causes trouble), all versions on GitHub,
"Remove…". Each card says whether the app is up to
date or an update is available. An app installed somewhere else is found with "Locate…";
before the hub first replaces files in a Windows folder chosen that way, it asks. While the window
is open, the hub looks for new builds every 6 hours (see "Settings") and reports them on the desktop if you are
working in another window. A card with an update says what is new, also in builds you missed.
If an app is still open, its update waits and starts when you close it, as long as the hub stays open.
"Update automatically" in the "•••" menu installs new builds of that app without a click while the hub is open (Linux still asks for your password).
"Report a problem…" puts together app, build, system and the last error output, ready to paste into a chat; the hub sends nothing itself.
"Open terrain" in the "•••" menu of Ungine (from its build 77 on) starts the editor with the terrain window in front, after you chose a project.
"Projects" lists what you opened last in Ungine, Musiton and Knowlify and opens it in the right app. A collection keeps a game, its songs and its notes together: "Open all" opens everything in it.
Under "Settings" > "General", "Go on without a window" keeps the hub beside the clock when you close it, and "Start with the computer" starts it there. It looks for new builds and tells you about them; its menu has "Open Creative Hub", "Look for new builds" and "Quit". Both are off at first.
If Timesaver is installed, it measures in the background, without a window, how smoothly the open apps of the suite run, from the moment you open the window of Creative Hub (not when the hub starts with the computer, beside the clock). "Copy measurements" and "Open measurements" in the "•••" menu of Timesaver give you a short summary for a chat and all files. If Creative Hub itself crashes, Timesaver shows the last seconds before it, also what was being downloaded, installed or removed. Switch both off under "Settings" > "Advanced".
"Guide" is a small book about the hub, with a page for every app. In a narrow window it is under "Settings" > "General".
Moving to another computer: make a backup, install the hub there, choose the folder with the backup under "Settings" > "Backup", then "Show…": "Install" gets the missing apps, "Bring all back" the projects and settings.
"Settings" holds the language (English or German), the look (dark, light, like the system), six colours, the text size, list or tiles, how often to look for builds, desktop messages, and how much space the apps take.
"Settings" > "Backup" saves the settings of all apps, the projects that Ungine, Musiton and Knowlify opened last, and folders you add yourself into one `.zip` file; "Show…" brings single things or everything back, without overwriting anything. Sounds and presets of Ambiton and Soundify are only in it if you add their folder. Not in it: Ungine's keys for signing games, and sounds that a song only links to.
"Install several…" installs all the apps you tick, one after the other. "Remove…" removes an app again
after a question; your own files stay (portable copies are deleted by hand). "Look" changes between dark and light, and between
the hub's own window buttons and the system's title bar. Drag the top row to move the window, double-click it for full size.

Every download is checked against its SHA-256 before it is used, and an app that is running is
never replaced. SysMon is for Linux only (`.deb`). When a newer hub is out, a line at the top offers "Update the hub". "Update all" updates one app after the other; if one fails, the others go on. It leaves out
apps whose installed build is unknown and folders the hub has to ask about first. What is
planned: [ROADMAP.md](ROADMAP.md).

## Install

From the [newest release](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest):

- **Windows:** `CreativeHub-setup.exe`, or `CreativeHub-portable.zip` to unpack anywhere. The files
  are not signed, so Windows may warn: "More info", then "Run anyway".
- **Ubuntu, Zorin, Mint, Debian:** `CreativeHub-linux-amd64.deb`
- **Fedora:** `CreativeHub-linux-x86_64.rpm`
- **Other Linux:** `CreativeHub-linux-x86_64.tar.gz`; this copy does not update itself.

## Build

Install [Rust](https://rustup.rs) (on Windows with the Visual Studio C++ build tools), then:

```bash
cargo run --release -p hub-app
```

Try it without installing anything (made-up installs and downloads, stored release answers, no
network):

```bash
cargo run -p hub-app -- --demo
```

How it works: [ARCHITECTURE.md](ARCHITECTURE.md). Rules for contributors (and Claude):
[CLAUDE.md](CLAUDE.md).

## Licence

MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
