# Creative Hub

A tiny, fast launcher for the Creative suite: **Ungine** (game engine), **Musiton** (DAW),
**Ambiton** (foley and sound-effect synth), **Soundify** (wavetable synth) and **Timesaver**
(profiler). For Windows 10/11 and Linux.

It shows one card per app with the installed build and the newest build on GitHub, and buttons
to start, install, update and open the app's folder. Status: under construction, see
[ROADMAP.md](ROADMAP.md).

## Build

Install [Rust](https://rustup.rs) (on Windows with the Visual Studio C++ build tools), then:

```bash
cargo run --release -p hub-app
```

How it works: [ARCHITECTURE.md](ARCHITECTURE.md). Rules for contributors (and Claude):
[CLAUDE.md](CLAUDE.md).

## Licence

MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
