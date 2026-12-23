# Creative Hub

A tiny, fast launcher for the Creative suite: **Ungine** (game engine), **Musiton** (DAW),
**Ambiton** (foley and sound-effect synth), **Soundify** (wavetable synth) and **Timesaver**
(profiler). For Windows 10/11 and Linux.

It shows one card per app with the installed build and the newest build on GitHub, and buttons
to start, install, update and open the app's folder. Each card says whether the app is up to
date or an update is available. Starting, installing and updating come in phase 2; see
[ROADMAP.md](ROADMAP.md).

## Build

Install [Rust](https://rustup.rs) (on Windows with the Visual Studio C++ build tools), then:

```bash
cargo run --release -p hub-app
```

Try it without installing anything (made-up installs, stored release answers, no network):

```bash
cargo run -p hub-app -- --demo
```

How it works: [ARCHITECTURE.md](ARCHITECTURE.md). Rules for contributors (and Claude):
[CLAUDE.md](CLAUDE.md).

## Licence

MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
