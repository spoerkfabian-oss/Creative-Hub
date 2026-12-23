# Creative Hub

A tiny, fast launcher for the Creative suite: **Ungine** (game engine), **Musiton** (DAW),
**Ambiton** (foley and sound-effect synth), **Soundify** (wavetable synth), **Timesaver**
(profiler), **Knowlify** (notes and canvas) and **SysMon** (system monitor). For Windows 10/11 and Linux.

It shows one card per app with the installed build and the newest build on GitHub, and buttons
to start, install, update and open the app's folder. Each card says whether the app is up to
date or an update is available. An app installed somewhere else is found with "Locate…";
before the hub first replaces files in a Windows folder chosen that way, it asks. While the window
is open, the hub looks for new builds every hour. The hub also updates itself: when a new
version of it is out, "Update and restart" appears at the top (only in released builds; the first
release comes with phase 5).

Every download is checked against its SHA-256 before it is used, and an app that is running is
never replaced. Timesaver, Knowlify and SysMon have no releases yet, so the hub does not install
them yet. "Update all" updates one app after the other; if one fails, the others go on. It leaves out
apps whose installed build is unknown and folders the hub has to ask about first. What is
planned: [ROADMAP.md](ROADMAP.md).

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
