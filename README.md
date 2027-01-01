# Creative Hub

English · [Deutsch](README.de.md)

A tiny, fast launcher that installs, updates and starts a whole suite of creative apps: a game engine, a music studio,
synthesizers and the tools around them. Written in Rust, for Windows 10/11 and Linux.

![The apps in Creative Hub, one of them with an update](docs/images/apps.png)

*Installed apps come first; a card says what is new in an update.*

## Download

From the [newest release](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest):

| System | File |
|---|---|
| Windows 10/11 | [`CreativeHub-setup.exe`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-setup.exe) |
| Windows, without installing | [`CreativeHub-portable.zip`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-portable.zip) |
| Ubuntu, Zorin, Mint, Debian | [`CreativeHub-linux-amd64.deb`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-linux-amd64.deb) |
| Fedora | [`CreativeHub-linux-x86_64.rpm`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-linux-x86_64.rpm) |
| Other Linux (does not update itself) | [`CreativeHub-linux-x86_64.tar.gz`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-linux-x86_64.tar.gz) |

> The Windows files are not signed, so Windows may warn you: "More info", then "Run anyway". Only do this with files
> from this repository's Releases page. GitHub Actions builds them from the source code here; compare the SHA-256 on
> the release page if you want to be sure.

## Highlights

- **One click per app:** install, update and start, or "Update all". If a new build causes trouble, go back to an older one.
- **Safe or not at all:** every download is checked against its SHA-256, and a running app is never replaced.
- **Your projects in one place:** open what you used last, keep a game, its songs and its notes together, or pack a project into one `.zip` file.
- **Backups:** the settings and projects of all apps in one file, also for moving to another computer.
- **An overview:** whether the apps are up to date, when you backed up last and how much space everything takes.

![Two columns of apps in a wide window](docs/images/wide.png)

*In a wide window the cards stand side by side.*

| ![Projects](docs/images/projects.png) | ![Overview](docs/images/overview.png) |
|---|---|
| Projects of all apps | Is everything fine? |
| ![Backup](docs/images/backup.png) | ![Tiles](docs/images/tiles.png) |
| Backups | The apps as tiles |

The pictures show made-up data (`--demo`).

## Use

1. Open Creative Hub and click "Download & install" on the app you want.
2. Click "Start".
3. When a card says "Update available", click the blue "Update to build …".

Everything else is in the [guide](docs/GUIDE.md) and, as a small book, in the program itself ("Guide" at the top).
German is under "Settings" > "General".

## Build from source

Install [Rust](https://rustup.rs) (on Windows with the Visual Studio C++ build tools), then:

```bash
cargo run --release -p hub-app
```

Try it without installing anything (made-up installs and downloads, stored release answers, no network):

```bash
cargo run -p hub-app -- --demo
```

How it works: [ARCHITECTURE.md](ARCHITECTURE.md). What is planned: [ROADMAP.md](ROADMAP.md). Rules for contributors
(and Claude): [CLAUDE.md](CLAUDE.md).

## Timesaver

If [Timesaver](https://github.com/spoerkfabian-oss/Timesaver) is installed, it measures in the background how smoothly the open apps of the suite run,
and shows the last seconds before a crash of the hub. Creative Hub sends nothing itself. Switch it off under "Settings" >
"Advanced"; more in the [guide](docs/GUIDE.md#measuring-with-timesaver).

## The suite

| App | What it is | Systems |
|---|---|---|
| [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub) | Installs, updates and starts the suite | Windows, Linux |
| [Ungine](https://github.com/spoerkfabian-oss/Ungine) | Game engine with editor | Windows, Linux |
| [Musiton](https://github.com/spoerkfabian-oss/Musiton) | Digital audio workstation | Windows, Linux |
| [Soundify](https://github.com/spoerkfabian-oss/Soundify) | Wavetable synthesizer, app and plugin | Windows, Linux |
| [Ambiton](https://github.com/spoerkfabian-oss/Ambiton) | Foley and sound-effect synthesizer | Windows, Linux |
| [Timesaver](https://github.com/spoerkfabian-oss/Timesaver) | Profiler for code and frames | Windows, Linux |
| [Knowlify](https://github.com/spoerkfabian-oss/Knowlify) | Notes and canvas | Windows, Linux |
| [SysMon](https://github.com/spoerkfabian-oss/SysMon) | System monitor | Linux |
| [Vaultiton](https://github.com/spoerkfabian-oss/Vaultiton) | Archive for presets and assets | Windows, Linux |

## Licence

MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
