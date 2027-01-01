# Creative Hub

[English](README.md) · Deutsch

Ein kleiner, schneller Starter, der eine ganze Suite kreativer Apps installiert, aktualisiert und startet: eine
Game-Engine, ein Musikstudio, Synthesizer und die Werkzeuge drumherum. In Rust geschrieben, für Windows 10/11 und Linux.

![Die Apps in Creative Hub, eine davon mit einem Update](docs/images/apps.png)

*Installierte Apps stehen oben; eine Karte sagt, was an einem Update neu ist.*

## Download

Aus der [neuesten Version](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest):

| System | File |
|---|---|
| Windows 10/11 | [`CreativeHub-setup.exe`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-setup.exe) |
| Windows, ohne Installation | [`CreativeHub-portable.zip`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-portable.zip) |
| Ubuntu, Zorin, Mint, Debian | [`CreativeHub-linux-amd64.deb`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-linux-amd64.deb) |
| Fedora | [`CreativeHub-linux-x86_64.rpm`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-linux-x86_64.rpm) |
| Andere Linux-Systeme (aktualisiert sich nicht selbst) | [`CreativeHub-linux-x86_64.tar.gz`](https://github.com/spoerkfabian-oss/Creative-Hub/releases/latest/download/CreativeHub-linux-x86_64.tar.gz) |

> Die Windows-Dateien sind nicht signiert, deshalb kann Windows warnen: „Weitere Informationen“, dann „Trotzdem
> ausführen“. Mach das nur mit Dateien von der Release-Seite dieses Repositorys. GitHub Actions baut sie aus dem
> Quellcode hier; wer sichergehen will, vergleicht die SHA-256-Prüfsumme auf der Release-Seite.

## Highlights

- **Ein Klick pro App:** installieren, aktualisieren und starten, oder „Alle aktualisieren“. Macht ein neuer Build Ärger, gehst du auf einen älteren zurück.
- **Sicher oder gar nicht:** Jeder Download wird mit seiner SHA-256-Prüfsumme verglichen, und eine laufende App wird nie ersetzt.
- **Deine Projekte an einem Ort:** Öffne, was du zuletzt benutzt hast, halte ein Spiel, seine Songs und seine Notizen zusammen, oder packe ein Projekt in eine `.zip`-Datei.
- **Sicherungen:** die Einstellungen und Projekte aller Apps in einer Datei, auch für den Umzug auf einen anderen Computer.
- **Eine Übersicht:** ob die Apps aktuell sind, wann du zuletzt gesichert hast und wie viel Platz alles braucht.

![Zwei Spalten mit Apps in einem breiten Fenster](docs/images/wide.png)

*In einem breiten Fenster stehen die Karten nebeneinander.*

| ![Projekte](docs/images/projects.png) | ![Übersicht](docs/images/overview.png) |
|---|---|
| Projekte aller Apps | Ist alles in Ordnung? |
| ![Sicherung](docs/images/backup.png) | ![Kacheln](docs/images/tiles.png) |
| Sicherungen | Die Apps als Kacheln |

Die Bilder zeigen erfundene Daten (`--demo`) und die englische Oberfläche.

## Bedienung

1. Öffne Creative Hub und klicke bei der gewünschten App auf „Installieren“.
2. Klicke auf „Starten“.
3. Steht auf einer Karte „Update verfügbar“, klicke auf das blaue „Auf Build … aktualisieren“.

Deutsch stellst du unter „Settings“ > „General“ ein. Alles Weitere steht als kleines Buch im Programm („Anleitung“
oben) und auf Englisch in [docs/GUIDE.md](docs/GUIDE.md).

## Selbst bauen

Installiere [Rust](https://rustup.rs) (unter Windows mit den C++-Build-Tools von Visual Studio), dann:

```bash
cargo run --release -p hub-app
```

Ausprobieren, ohne etwas zu installieren (erfundene Installationen und Downloads, kein Netz):

```bash
cargo run -p hub-app -- --demo
```

Wie es funktioniert: [ARCHITECTURE.md](ARCHITECTURE.md). Was geplant ist: [ROADMAP.md](ROADMAP.md). Regeln für
Mitwirkende (und Claude): [CLAUDE.md](CLAUDE.md). Diese Texte sind auf Englisch.

## Timesaver

Ist [Timesaver](https://github.com/spoerkfabian-oss/Timesaver) installiert, misst es im Hintergrund, wie flüssig die offenen Apps der Suite laufen, und
zeigt die letzten Sekunden vor einem Absturz des Hubs. Creative Hub verschickt selbst nichts. Ausschalten kannst du es
unter „Einstellungen“ > „Erweitert“.

## Die Suite

| App | Was sie ist | Systeme |
|---|---|---|
| [Creative Hub](https://github.com/spoerkfabian-oss/Creative-Hub) | Installiert, aktualisiert und startet die Suite | Windows, Linux |
| [Ungine](https://github.com/spoerkfabian-oss/Ungine) | Game-Engine mit Editor | Windows, Linux |
| [Musiton](https://github.com/spoerkfabian-oss/Musiton) | Musikstudio (DAW) | Windows, Linux |
| [Soundify](https://github.com/spoerkfabian-oss/Soundify) | Wavetable-Synthesizer, App und Plugin | Windows, Linux |
| [Ambiton](https://github.com/spoerkfabian-oss/Ambiton) | Synthesizer für Geräusche und Soundeffekte | Windows, Linux |
| [Timesaver](https://github.com/spoerkfabian-oss/Timesaver) | Profiler für Code und Bilder | Windows, Linux |
| [Knowlify](https://github.com/spoerkfabian-oss/Knowlify) | Notizen und Zeichenfläche | Windows, Linux |
| [SysMon](https://github.com/spoerkfabian-oss/SysMon) | Systemmonitor | Linux |
| [Vaultiton](https://github.com/spoerkfabian-oss/Vaultiton) | Archiv für Presets und Dateien | Windows, Linux |

## Lizenz

MIT oder Apache-2.0, nach deiner Wahl ([LICENSE-MIT](LICENSE-MIT), [LICENSE-APACHE](LICENSE-APACHE)).
