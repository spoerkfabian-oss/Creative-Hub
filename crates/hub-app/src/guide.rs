//! The guide: a small book about the hub and the apps, one chapter per page.

use egui::{vec2, Align, Button, Layout, Ui};
use hub_core::catalog::AppId;
use hub_core::prefs::Language;

use crate::language::{shown, tr};
use crate::look;
use crate::view::Action;

/// Width of the list of chapters.
const CHAPTERS: f32 = 128.0;
/// Longest line that is still easy to read.
const LINE: f32 = 520.0;

/// A page of the guide.
struct Chapter {
    title: &'static str,
    /// The app it is about (`None` = the hub).
    app: Option<AppId>,
    /// Headings and what stands below them.
    parts: &'static [(&'static str, &'static str)],
}

/// The book. What it says about an app comes from the app's own README.
const BOOK: [Chapter; 15] = [
    Chapter {
        title: "First steps",
        app: None,
        parts: &[
            ("What the hub is for", "It installs your apps, keeps them up to date and starts them. Every app has a card with the build you have and the newest one."),
            ("Install an app", "Click \"Download & install\" on its card. The system may ask for your permission or password. For several at once, click \"Install several…\" beside \"Available\" and tick them."),
            ("Start an app", "Click \"Start\" on its card."),
            ("Find an app", "Type a part of its name or of what it is into \"Search apps\" (Ctrl+F). Escape shows all apps again."),
            ("An app is installed, but not found", "Open the menu of its card, click \"Locate…\" and choose the folder it is in."),
        ],
    },
    Chapter {
        title: "Updates",
        app: None,
        parts: &[
            ("One app or all", "The blue button on a card, for example \"Update to build 42\", updates that app, \"Update all\" at the top all of them, one after the other, and the hub itself first. The card says what is new."),
            ("The app is still open", "Nothing is replaced under a running app. Close it: the update then starts by itself."),
            ("Without a click", "Switch on \"Update automatically\" in the menu of a card, or under \"Settings\" > \"Updates\". There you also choose how often the hub looks for new builds."),
            ("Without a window", "\"Settings\" > \"General\" > \"Go on without a window\": when you close the hub, a symbol stays beside the clock and tells you about new builds. \"Quit\" in its menu ends it."),
            ("Is it safe?", "Every download is checked before it is used. If something is wrong with it, nothing is installed."),
        ],
    },
    Chapter {
        title: "Go back, remove",
        app: None,
        parts: &[
            ("The new build has a fault", "Open the menu of the card and choose an older build. The hub then does not offer the faulty one again, only newer ones."),
            ("Remove an app", "Open the menu of the card and click \"Remove…\". Your projects and settings stay. If the entry is missing, the app was not installed with a setup or a package: then delete its folder yourself."),
        ],
    },
    Chapter {
        title: "Projects",
        app: None,
        parts: &[
            ("Used last", "\"Projects\" at the top lists what you opened last in Ungine, Musiton and Knowlify. \"Open\" starts the right app with it."),
            ("Collections", "A collection keeps together what belongs together: a game, its songs and its notes. Type a name, click \"Create\", then \"Add to…\" beside a project. \"Open all\" opens everything in it."),
            ("Nothing is moved", "A collection only remembers where the projects are. Removing it deletes no project."),
            ("As one file", "\"As .zip…\" packs a project into one file in a folder you choose. Sounds and pictures that lie elsewhere are not in it."),
        ],
    },
    Chapter {
        title: "Backups",
        app: None,
        parts: &[
            ("Make one", "\"Settings\" > \"Backup\": choose a folder, best on another drive, and click \"Back up now\". Close your apps first, so that everything is saved."),
            ("What is in it", "The settings of all apps, the projects used last and those in collections, and the folders you add yourself. Not the apps, not Ungine's keys for signing games, and no sounds that a song only links to."),
            ("Bring something back", "Click \"Show…\" beside a backup, then \"Bring back\" beside a part. Nothing is overwritten: a project that is still there gets a copy beside it."),
        ],
    },
    Chapter {
        title: "New computer",
        app: None,
        parts: &[
            ("On the old one", "Close all apps, make a backup onto a USB drive, and copy Ungine's keys yourself if you sign your games."),
            ("On the new one", "Install Creative Hub. Under \"Settings\" > \"Backup\", choose the folder on the USB drive and click \"Show…\" beside the newest backup."),
            ("Then", "\"Bring all back\" brings projects and settings, \"Install\" gets the apps that are not there yet. Projects go to the same place in your home folder. Collections have to be made again."),
        ],
    },
    Chapter {
        title: "When it fails",
        app: None,
        parts: &[
            ("No connection", "The hub needs the internet to look for builds. Installed apps start without it. \"Refresh\" tries again."),
            ("GitHub limits requests", "Without an account only a number of questions per hour is allowed. Wait an hour, then click \"Refresh\"."),
            ("Windows warns about a file", "The apps are not signed. Click \"More info\", then \"Run anyway\"."),
            ("An app does not start or has a fault", "Open the menu of its card and click \"Report a problem…\". Copy the text and paste it into the chat with Claude. The hub sends nothing itself."),
        ],
    },
    Chapter {
        title: "Ungine",
        app: Some(AppId::Ungine),
        parts: &[
            ("What it is", "A game engine with an editor: scenes, Blueprints, physics, 3D audio, terrain and a player for finished games."),
            ("Terrain", "\"Open terrain\" in the \"•••\" menu of its card starts the editor with the terrain window in front, once you have chosen a project."),
            ("Begin", "Choose a template in the project browser. Drag models and sounds from the content browser into the scene."),
            ("Move around", "Click into the picture, then W A S D. Look with the right mouse button. 1, 2, 3: move, rotate, scale."),
            ("Keys", "Ctrl+P: play in the editor. Ctrl+B: build and start the game. Ctrl+Z: undo."),
        ],
    },
    Chapter {
        title: "Musiton",
        app: Some(AppId::Musiton),
        parts: &[
            ("What it is", "A program for making music: record, arrange, mix and export songs."),
            ("Begin", "\"File\" > \"New from template\" opens a short example in your genre, \"Help\" > \"Open demo song\" a whole song."),
            ("Sounds", "Click a sample in the browser to hear it, drag it onto a track to use it."),
            ("Keys", "Ctrl+K finds any command, key or setting. \"Help\" > \"Keyboard shortcuts…\" also offers the keys of FL Studio, Ableton Live and Reaper."),
        ],
    },
    Chapter {
        title: "Ambiton",
        app: Some(AppId::Ambiton),
        parts: &[
            ("What it is", "Makes noises for games and films: steps, wind, engines and more."),
            ("Begin", "Pick a sound, move the sliders, or take a finished one under \"Ready-made\"."),
            ("For your game", "\"Export as Ungine Sound Cue\" writes several variations into an Ungine project; the game plays a different one each time."),
            ("Keys", "Space: play. R: a new sound of the same kind. C: switch between sound A and B. Ctrl+Z: undo."),
        ],
    },
    Chapter {
        title: "Soundify",
        app: Some(AppId::Soundify),
        parts: &[
            ("What it is", "A synthesizer with wavetables: a program of its own and a plugin (VST3 and CLAP) for Musiton and other music programs."),
            ("Begin", "\"Self-test\" plays a phrase with the current sound. Drag a knob up or down; a double-click sets it back."),
            ("Movement", "Drag \"LFO\", \"ENV\" or a macro onto a knob and it moves that knob."),
            ("Keys", "A S D F G H J K L play the white keys, W E T U O P the black ones, the arrows change the octave."),
        ],
    },
    Chapter {
        title: "Timesaver",
        app: Some(AppId::Timesaver),
        parts: &[
            ("What it is", "Shows where a program loses time, frame by frame."),
            ("Begin", "Press F1: a short book in the program explains everything step by step."),
            ("Compare", "\"Before/After\" shows whether a change made a program faster."),
            ("In the background", "Once you open the window of Creative Hub, it measures all open apps without a window, as long as \"Measure in the background\" is on (Settings, Advanced). \"Copy measurements\" gives you a short summary for the chat with Claude; it is also in the \"•••\" menu of Timesaver."),
            ("Keys", "M: mark a place. Ctrl+F: search. Home: show everything."),
        ],
    },
    Chapter {
        title: "Knowlify",
        app: Some(AppId::Knowlify),
        parts: &[
            ("What it is", "A notebook. Your notes are ordinary text files in a folder you choose, without an account or a cloud."),
            ("Begin", "Choose a folder for your notes when it starts."),
            ("From Samsung Notes", "Save the notes there as \"Samsung Notes file\", copy them to the computer and click \"Import…\" in Knowlify. Keep the originals until you have checked the result."),
        ],
    },
    Chapter {
        title: "SysMon",
        app: Some(AppId::SysMon),
        parts: &[
            ("What it is", "Shows what fills your disk, how warm and busy the computer is, and which programs run. Only for Linux."),
            ("Make room", "Click a drive to scan it, then a folder to look inside. Right-click a file to move it to the trash; the space is free once the trash is empty."),
            ("More", "\"Handbook\" in the program explains everything in short chapters."),
        ],
    },
    Chapter {
        title: "Vaultiton",
        app: Some(AppId::Vaultiton),
        parts: &[
            ("What it is", "Finds every file you made with Ambiton, Soundify, Musiton and Ungine. It never changes your files."),
            ("Begin", "Click \"Add folder …\" and choose a folder. New files are found at every start and with \"Rescan\"."),
            ("Search", "Ctrl+F jumps to the search. Parts of words are enough: \"kick deep\" finds \"Deep Kick 01.wav\"."),
        ],
    },
];

/// The same in German.
const GERMAN: [Chapter; BOOK.len()] = [
    Chapter {
        title: "Erste Schritte",
        app: None,
        parts: &[
            ("Wofür der Hub da ist", "Er installiert deine Apps, hält sie aktuell und startet sie. Jede App hat eine Karte mit deinem Build und dem neuesten."),
            ("Eine App installieren", "Klicke auf ihrer Karte auf „Installieren“. Das System fragt vielleicht um Erlaubnis oder nach dem Passwort. Für mehrere auf einmal klicke neben „Verfügbar“ auf „Mehrere installieren…“ und setze Häkchen."),
            ("Eine App starten", "Klicke auf ihrer Karte auf „Starten“."),
            ("Eine App finden", "Tippe einen Teil ihres Namens oder ihrer Beschreibung in „Apps suchen“ (Strg+F). Escape zeigt wieder alle Apps."),
            ("Eine App ist installiert, wird aber nicht gefunden", "Öffne das Menü ihrer Karte, klicke auf „Ordner wählen…“ und wähle den Ordner, in dem sie liegt."),
        ],
    },
    Chapter {
        title: "Updates",
        app: None,
        parts: &[
            ("Eine App oder alle", "Der blaue Knopf auf einer Karte, zum Beispiel „Auf Build 42 aktualisieren“, aktualisiert diese App, „Alle aktualisieren“ oben alle nacheinander und zuerst den Hub selbst. Auf der Karte steht, was neu ist."),
            ("Die App ist noch offen", "Unter einer laufenden App wird nichts ersetzt. Schließe sie: Das Update startet dann von selbst."),
            ("Ohne Klick", "Schalte im Menü einer Karte „Automatisch aktualisieren“ ein, oder unter „Einstellungen“ > „Updates“. Dort wählst du auch, wie oft der Hub nach neuen Builds sucht."),
            ("Ohne Fenster", "„Einstellungen“ > „Allgemein“ > „Ohne Fenster weiterlaufen“: Wenn du den Hub schließt, bleibt ein Symbol neben der Uhr und meldet dir neue Builds. „Beenden“ in seinem Menü schließt es."),
            ("Ist das sicher?", "Jeder Download wird geprüft, bevor er benutzt wird. Stimmt etwas nicht, wird nichts installiert."),
        ],
    },
    Chapter {
        title: "Zurück, entfernen",
        app: None,
        parts: &[
            ("Der neue Build hat einen Fehler", "Öffne das Menü der Karte und wähle einen älteren Build. Der Hub bietet den fehlerhaften dann nicht mehr an, nur neuere."),
            ("Eine App entfernen", "Öffne das Menü der Karte und klicke auf „Entfernen…“. Deine Projekte und Einstellungen bleiben. Fehlt der Eintrag, wurde die App nicht mit einem Setup oder Paket installiert: Lösche dann ihren Ordner selbst."),
        ],
    },
    Chapter {
        title: "Projekte",
        app: None,
        parts: &[
            ("Zuletzt benutzt", "„Projekte“ oben zeigt, was du zuletzt in Ungine, Musiton und Knowlify geöffnet hast. „Öffnen“ startet die richtige App damit."),
            ("Mappen", "Eine Mappe hält zusammen, was zusammengehört: ein Spiel, seine Songs und seine Notizen. Tippe einen Namen, klicke auf „Anlegen“ und dann neben einem Projekt auf „Hinzufügen zu…“. „Alle öffnen“ öffnet alles darin."),
            ("Nichts wird verschoben", "Eine Mappe merkt sich nur, wo die Projekte liegen. Wenn du sie entfernst, wird kein Projekt gelöscht."),
            ("Als eine Datei", "„Als .zip…“ packt ein Projekt in eine Datei in einem Ordner deiner Wahl. Klänge und Bilder, die woanders liegen, sind nicht dabei."),
        ],
    },
    Chapter {
        title: "Sicherungen",
        app: None,
        parts: &[
            ("Eine anlegen", "„Einstellungen“ > „Sicherung“: Wähle einen Ordner, am besten auf einem anderen Laufwerk, und klicke auf „Jetzt sichern“. Schließe vorher deine Apps, damit alles gespeichert ist."),
            ("Was darin ist", "Die Einstellungen aller Apps, die zuletzt benutzten Projekte und die in Mappen, dazu die Ordner, die du selbst hinzufügst. Nicht die Apps, nicht Ungines Schlüssel zum Signieren von Spielen und keine Sounds, auf die ein Song nur verweist."),
            ("Etwas zurückholen", "Klicke neben einer Sicherung auf „Zeigen…“, dann neben einem Teil auf „Zurückholen“. Nichts wird überschrieben: Ein Projekt, das noch da ist, bekommt eine Kopie daneben."),
        ],
    },
    Chapter {
        title: "Neuer Computer",
        app: None,
        parts: &[
            ("Auf dem alten", "Schließe alle Apps, mache eine Sicherung auf einen USB-Stick und kopiere Ungines Schlüssel selbst, falls du deine Spiele signierst."),
            ("Auf dem neuen", "Installiere Creative Hub. Wähle unter „Einstellungen“ > „Sicherung“ den Ordner auf dem USB-Stick und klicke neben der neuesten Sicherung auf „Zeigen…“."),
            ("Danach", "„Alles holen“ bringt Projekte und Einstellungen, „Installieren“ holt die Apps, die noch fehlen. Projekte kommen an dieselbe Stelle in deinem persönlichen Ordner. Mappen musst du neu anlegen."),
        ],
    },
    Chapter {
        title: "Wenn etwas klemmt",
        app: None,
        parts: &[
            ("Keine Verbindung", "Der Hub braucht das Internet, um nach Builds zu suchen. Installierte Apps starten auch ohne. „Neu prüfen“ versucht es noch einmal."),
            ("GitHub begrenzt die Anfragen", "Ohne Konto ist nur eine bestimmte Zahl von Anfragen pro Stunde erlaubt. Warte eine Stunde und klicke dann auf „Neu prüfen“."),
            ("Windows warnt vor einer Datei", "Die Apps sind nicht signiert. Klicke auf „Weitere Informationen“, dann auf „Trotzdem ausführen“."),
            ("Eine App startet nicht oder hat einen Fehler", "Öffne das Menü ihrer Karte und klicke auf „Problem melden…“. Kopiere den Text und füge ihn in den Chat mit Claude ein. Der Hub sendet selbst nichts."),
        ],
    },
    Chapter {
        title: "Ungine",
        app: Some(AppId::Ungine),
        parts: &[
            ("Was es ist", "Eine Spiele-Engine mit Editor: Szenen, Blueprints, Physik, 3D-Audio, Gelände und ein Player für fertige Spiele."),
            ("Gelände", "„Gelände öffnen“ im Menü „•••“ seiner Karte startet den Editor mit dem Terrain-Fenster vorn, sobald du ein Projekt gewählt hast."),
            ("Loslegen", "Wähle im Projektfenster eine Vorlage. Ziehe Modelle und Sounds aus dem Content Browser in die Szene."),
            ("Umsehen", "Klicke ins Bild, dann W A S D. Umsehen mit der rechten Maustaste. 1, 2, 3: verschieben, drehen, skalieren."),
            ("Tasten", "Strg+P: im Editor spielen. Strg+B: Spiel bauen und starten. Strg+Z: rückgängig."),
        ],
    },
    Chapter {
        title: "Musiton",
        app: Some(AppId::Musiton),
        parts: &[
            ("Was es ist", "Ein Programm zum Musikmachen: Songs aufnehmen, anordnen, mischen und exportieren."),
            ("Loslegen", "„File“ > „New from template“ öffnet ein kurzes Beispiel in deinem Genre, „Help“ > „Open demo song“ einen ganzen Song."),
            ("Sounds", "Klicke im Browser auf ein Sample, um es zu hören, und ziehe es auf eine Spur, um es zu benutzen."),
            ("Tasten", "Strg+K findet jeden Befehl, jede Taste und jede Einstellung. „Help“ > „Keyboard shortcuts…“ bietet auch die Tasten von FL Studio, Ableton Live und Reaper."),
        ],
    },
    Chapter {
        title: "Ambiton",
        app: Some(AppId::Ambiton),
        parts: &[
            ("Was es ist", "Macht Geräusche für Spiele und Filme: Schritte, Wind, Motoren und mehr."),
            ("Loslegen", "Wähle ein Geräusch und bewege die Regler, oder nimm ein fertiges unter „Ready-made“."),
            ("Für dein Spiel", "„Export as Ungine Sound Cue“ schreibt mehrere Varianten in ein Ungine-Projekt; das Spiel spielt jedes Mal eine andere."),
            ("Tasten", "Leertaste: abspielen. R: ein neues Geräusch derselben Art. C: zwischen Sound A und B wechseln. Strg+Z: rückgängig."),
        ],
    },
    Chapter {
        title: "Soundify",
        app: Some(AppId::Soundify),
        parts: &[
            ("Was es ist", "Ein Wavetable-Synthesizer: ein eigenes Programm und ein Plugin (VST3 und CLAP) für Musiton und andere Musikprogramme."),
            ("Loslegen", "„Self-test“ spielt eine Melodie mit dem aktuellen Sound. Ziehe einen Regler hoch oder runter; ein Doppelklick setzt ihn zurück."),
            ("Bewegung", "Ziehe „LFO“, „ENV“ oder ein Makro auf einen Regler, dann bewegt es diesen Regler."),
            ("Tasten", "A S D F G H J K L spielen die weißen Tasten, W E T U O P die schwarzen, die Pfeile wechseln die Oktave."),
        ],
    },
    Chapter {
        title: "Timesaver",
        app: Some(AppId::Timesaver),
        parts: &[
            ("Was es ist", "Zeigt Bild für Bild, wo ein Programm Zeit verliert."),
            ("Loslegen", "Drücke F1: Ein kurzes Buch im Programm erklärt alles Schritt für Schritt."),
            ("Vergleichen", "„Before/After“ zeigt, ob eine Änderung ein Programm schneller gemacht hat."),
            ("Im Hintergrund", "Sobald du das Fenster von Creative Hub öffnest, misst es ohne Fenster alle offenen Apps, solange „Im Hintergrund messen“ an ist (Einstellungen, Erweitert). „Messwerte kopieren“ gibt dir eine kurze Zusammenfassung für den Chat mit Claude; das steht auch im Menü „•••“ von Timesaver."),
            ("Tasten", "M: eine Stelle markieren. Strg+F: suchen. Pos1: alles zeigen."),
        ],
    },
    Chapter {
        title: "Knowlify",
        app: Some(AppId::Knowlify),
        parts: &[
            ("Was es ist", "Ein Notizbuch. Deine Notizen sind normale Textdateien in einem Ordner deiner Wahl, ohne Konto und ohne Cloud."),
            ("Loslegen", "Wähle beim Start einen Ordner für deine Notizen."),
            ("Aus Samsung Notes", "Speichere die Notizen dort als „Samsung Notes-Datei“, kopiere sie auf den Computer und klicke in Knowlify auf „Import…“. Behalte die Originale, bis du das Ergebnis geprüft hast."),
        ],
    },
    Chapter {
        title: "SysMon",
        app: Some(AppId::SysMon),
        parts: &[
            ("Was es ist", "Zeigt, was deine Festplatte füllt, wie warm und ausgelastet der Computer ist und welche Programme laufen. Nur für Linux."),
            ("Platz schaffen", "Klicke auf ein Laufwerk, um es zu durchsuchen, dann auf einen Ordner, um hineinzusehen. Mit einem Rechtsklick verschiebst du eine Datei in den Papierkorb; der Platz ist erst frei, wenn der Papierkorb leer ist."),
            ("Mehr", "„Handbook“ im Programm erklärt alles in kurzen Kapiteln."),
        ],
    },
    Chapter {
        title: "Vaultiton",
        app: Some(AppId::Vaultiton),
        parts: &[
            ("Was es ist", "Findet jede Datei, die du mit Ambiton, Soundify, Musiton und Ungine gemacht hast. Es ändert deine Dateien nie."),
            ("Loslegen", "Klicke auf „Add folder …“ und wähle einen Ordner. Neue Dateien werden bei jedem Start und mit „Rescan“ gefunden."),
            ("Suchen", "Strg+F springt zur Suche. Wortteile genügen: „kick deep“ findet „Deep Kick 01.wav“."),
        ],
    },
];

/// The book in the language of the window.
fn book() -> &'static [Chapter] {
    match shown() {
        Language::English => &BOOK,
        Language::German => &GERMAN,
    }
}

/// Draws the guide, open at `chapter` (counted from 0); returns the actions the user triggered
/// this frame.
pub fn guide_ui(ui: &mut Ui, chapter: usize) -> Vec<Action> {
    let mut actions = Vec::new();
    let book = book();
    let chapter = chapter.min(book.len() - 1);
    ui.horizontal_top(|ui| {
        let size = vec2(CHAPTERS, ui.available_height());
        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
            let list = egui::ScrollArea::vertical().id_salt("chapters");
            list.auto_shrink(false).show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    for (n, page) in book.iter().enumerate() {
                        if n > 0 && page.app.is_some() != book[n - 1].app.is_some() {
                            ui.add_space(4.0);
                            ui.weak(tr("The apps"));
                        }
                        let button = Button::selectable(n == chapter, page.title);
                        if ui.add(button).clicked() {
                            actions.push(Action::OpenGuide(n));
                        }
                    }
                });
            });
        });
        let page = egui::ScrollArea::vertical().id_salt(chapter);
        page.auto_shrink(false).show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_max_width(LINE.min(ui.available_width()));
                page_ui(ui, chapter, &mut actions);
            });
        });
    });
    actions
}

fn page_ui(ui: &mut Ui, chapter: usize, actions: &mut Vec<Action>) {
    let book = book();
    look::area(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.weak(tr(&format!("Chapter {} of {}", chapter + 1, book.len())));
        ui.heading(book[chapter].title);
        for (heading, text) in book[chapter].parts {
            ui.add_space(12.0);
            ui.label(look::title(ui, heading));
            ui.add_space(2.0);
            ui.label(*text);
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if chapter > 0 && ui.button(tr("Previous")).clicked() {
                actions.push(Action::OpenGuide(chapter - 1));
            }
            if let Some(next) = book.get(chapter + 1) {
                let text = format!("Next: {}", next.title);
                if look::main_button(ui, true, &text).clicked() {
                    actions.push(Action::OpenGuide(chapter + 1));
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use hub_core::catalog::catalog;

    use super::*;

    fn click(chapter: usize, label: &str) -> Vec<Action> {
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| actions.extend(guide_ui(ui, chapter)),
            Vec::new(),
        );
        harness.set_size(vec2(520.0, 900.0));
        harness.run();
        harness.get_by_label(label).click();
        harness.run();
        harness.state().clone()
    }

    #[test]
    fn every_app_has_a_chapter() {
        for app in catalog() {
            let chapter = BOOK.iter().find(|c| c.app == Some(app.id));
            assert_eq!(chapter.unwrap().title, app.name);
        }
    }

    #[test]
    fn the_german_book_has_the_same_pages_and_names_buttons_as_they_are() {
        for (english, german) in BOOK.iter().zip(&GERMAN) {
            assert_eq!(english.app, german.app);
            assert_eq!(english.parts.len(), german.parts.len(), "{}", german.title);
            // Windows and the other apps have buttons of their own.
            if english.app.is_some() || english.title == "When it fails" {
                continue;
            }
            for ((_, english), (_, german)) in english.parts.iter().zip(german.parts) {
                let german = german.split(['„', '“']).skip(1).step_by(2);
                let buttons: Vec<_> = english.split('"').skip(1).step_by(2).collect();
                assert_eq!(buttons.len(), german.clone().count(), "{english}");
                let translated = |b: &&str| crate::language::translate(Language::German, b);
                for button in buttons.iter().map(translated) {
                    assert!(german.clone().any(|g| g == button), "{button}: {english}");
                }
            }
        }
    }

    #[test]
    fn pages_are_turned() {
        let last = BOOK.len() - 1;
        assert_eq!(click(0, "Updates"), [Action::OpenGuide(1)]);
        assert_eq!(click(0, "Next: Updates"), [Action::OpenGuide(1)]);
        assert_eq!(click(last, "Previous"), [Action::OpenGuide(last - 1)]);
        // A chapter that does not exist shows the last one.
        assert_eq!(click(99, "Previous"), [Action::OpenGuide(last - 1)]);
    }
}
