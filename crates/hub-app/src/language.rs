//! The window's language. The code writes every text in English, also in background threads; it
//! is translated when it is shown.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::LazyLock;

use hub_core::prefs::Language;

/// English and German. `{}` stands for anything, which is translated too if it is in here;
/// both sides have the same ones in the same order.
const GERMAN: &[(&str, &str)] = &[
    // The top row and the pages.
    ("Projects", "Projekte"),
    ("Guide", "Anleitung"),
    ("Settings", "Einstellungen"),
    ("Back", "Zurück"),
    ("Update all", "Alle aktualisieren"),
    ("Refresh", "Neu prüfen"),
    ("Minimize", "Minimieren"),
    ("Maximize", "Maximieren"),
    ("Restore", "Verkleinern"),
    ("Close window", "Fenster schließen"),
    // Cards.
    ("Installed", "Installiert"),
    ("Available", "Verfügbar"),
    ("Install 1 app", "1 App installieren"),
    ("Install {} apps", "{} Apps installieren"),
    ("Search apps", "Apps suchen"),
    ("No app found", "Keine App gefunden"),
    ("Install several…", "Mehrere installieren…"),
    ("Cancel", "Abbrechen"),
    ("Close", "Schließen"),
    ("Install", "Installieren"),
    ("Start", "Starten"),
    ("Update", "Aktualisieren"),
    ("Download & install", "Installieren"),
    ("Update to build {}", "Auf Build {} aktualisieren"),
    ("Download: {}", "Download: {}"),
    ("More", "Mehr"),
    ("Open folder", "Ordner öffnen"),
    ("Locate…", "Ordner wählen…"),
    ("Older builds…", "Ältere Builds…"),
    ("Update automatically", "Automatisch aktualisieren"),
    ("Do not update automatically", "Nicht automatisch aktualisieren"),
    ("All versions", "Alle Versionen"),
    ("Report a problem…", "Problem melden…"),
    ("Report…", "Melden…"),
    ("Remove…", "Entfernen…"),
    ("Looking…", "Suche…"),
    ("Not installed", "Nicht installiert"),
    ("Installed: build {}", "Installiert: Build {}"),
    ("Installed (build unknown)", "Installiert (Build unbekannt)"),
    ("Up to date", "Aktuell"),
    ("Update available", "Update verfügbar"),
    ("Newer than the release", "Neuer als veröffentlicht"),
    ("Build unknown", "Build unbekannt"),
    ("Checking…", "Prüfe…"),
    ("Newest: {}", "Neuester: {}"),
    ("build {}", "Build {}"),
    ("Build {}", "Build {}"),
    ("unknown version", "unbekannte Version"),
    ("No connection", "Keine Verbindung"),
    ("No release yet", "Noch nichts veröffentlicht"),
    ("GitHub asks to wait a while", "GitHub bittet um etwas Geduld"),
    ("Release information could not be read", "Angaben zum Build nicht lesbar"),
    ("Updates by itself", "Aktualisiert sich selbst"),
    ("Installed by hand – update it yourself", "Von Hand installiert – bitte selbst aktualisieren"),
    ("No download for this system", "Kein Download für dieses System"),
    ("Remove {} from this computer? Your own files stay.", "{} von diesem Computer entfernen? Deine eigenen Dateien bleiben."),
    ("Yes, remove it", "Ja, entfernen"),
    ("Keep it", "Behalten"),
    ("You chose this folder yourself: {}. The update replaces the program files in it. Do not update a program you built yourself.", "Diesen Ordner hast du selbst gewählt: {}. Das Update ersetzt die Programmdateien darin. Aktualisiere kein Programm, das du selbst gebaut hast."),
    ("Replace the files", "Dateien ersetzen"),
    ("Do not update", "Nicht aktualisieren"),
    ("Waiting for its turn…", "Wartet, bis es dran ist…"),
    ("Waiting…", "Wartet…"),
    ("Goes on as soon as you close {}; keep Creative Hub open", "Geht weiter, sobald du {} schließt; lass Creative Hub offen"),
    ("Copy this and paste it into the chat with Claude:", "Kopiere das und füge es in den Chat mit Claude ein:"),
    ("Copy", "Kopieren"),
    ("Copied: paste it into the chat with Claude", "Kopiert: füge es in den Chat mit Claude ein"),
    ("Looking for older builds…", "Suche ältere Builds…"),
    ("No older build is offered", "Es gibt keinen älteren Build"),
    ("Go back to which build? \"Update all\" then waits for the next new one.", "Zurück zu welchem Build? „Alle aktualisieren“ wartet dann auf den nächsten neuen."),
    ("Install build {}", "Build {} installieren"),
    ("New in {}:", "Neu in {}:"),
    ("Backing up… {} %", "Sichere… {} %"),
    ("Downloading… {} MB", "Lade… {} MB"),
    ("Installing…", "Installiere…"),
    ("Installing… the system may ask for your permission", "Installiere… das System fragt vielleicht um Erlaubnis"),
    ("Removing… the system may ask for your permission", "Entferne… das System fragt vielleicht um Erlaubnis"),
    ("Bringing back…", "Hole zurück…"),
    // The apps.
    ("Game engine", "Spiele-Engine"),
    ("Digital audio workstation (DAW)", "Musikprogramm (DAW)"),
    ("Foley and sound-effect synth", "Synthesizer für Geräusche und Effekte"),
    ("Wavetable synth", "Wavetable-Synthesizer"),
    ("Code and frame profiler", "Findet, was Programme langsam macht"),
    ("Notes and canvas", "Notizen und Zeichenfläche"),
    ("Disk space and hardware monitor (Linux only)", "Speicherplatz und Hardware im Blick (nur Linux)"),
    ("Archive for presets and assets", "Archiv für Presets und Dateien"),
    ("Close Musiton and other DAWs first: the plugins are replaced too", "Schließe zuerst Musiton und andere Musikprogramme: Die Plugins werden auch ersetzt"),
    ("If Claude Code uses Knowlify, close it first", "Falls Claude Code Knowlify benutzt, schließe es zuerst"),
    // The hub itself.
    ("Creative Hub build {} is installed: close this window and start it again", "Creative Hub Build {} ist installiert: Schließe dieses Fenster und starte den Hub neu"),
    ("Creative Hub build {} is out (you have build {})", "Creative Hub Build {} ist da (du hast Build {})"),
    ("Update the hub", "Hub aktualisieren"),
    ("The apps could not be updated yet: click \"Update all\" again later", "Die Apps konnten noch nicht aktualisiert werden: Klicke später noch einmal auf „Alle aktualisieren“"),
    ("Creative Hub comes first: it closes, starts again and goes on with the apps", "Creative Hub kommt zuerst: Er schließt sich, startet neu und macht mit den Apps weiter"),
    ("Creative Hub closes and starts again", "Creative Hub schließt sich und startet neu"),
    ("Creative Hub can be closed as soon as this is finished", "Creative Hub kann geschlossen werden, sobald das hier fertig ist"),
    ("Open Creative Hub to update", "Öffne Creative Hub zum Aktualisieren"),
    ("New: {}", "Neu: {}"),
    ("Open Creative Hub", "Creative Hub öffnen"),
    ("Look for new builds", "Nach neuen Builds suchen"),
    ("Quit", "Beenden"),
    ("1 app installed", "1 App installiert"),
    ("{} apps installed", "{} Apps installiert"),
    ("1 app updated", "1 App aktualisiert"),
    ("{} apps updated", "{} Apps aktualisiert"),
    ("{}, {} not (see the cards)", "{}, {} nicht (siehe Karten)"),
    ("Starting with the computer could not be changed: {}", "Der Start mit dem Computer ließ sich nicht ändern: {}"),
    ("this hub was built by hand", "dieser Hub wurde von Hand gebaut"),
    ("the folder's name has several spaces in a row; please use the app's own setup or Windows' settings", "der Name des Ordners hat mehrere Leerzeichen hintereinander; bitte nimm das Setup der App oder die Windows-Einstellungen"),
    ("the hub's folder has an odd name", "der Ordner des Hubs hat einen ungewöhnlichen Namen"),
    ("Windows refused it", "Windows hat es abgelehnt"),
    ("your home folder is unknown", "dein persönlicher Ordner ist unbekannt"),
    ("the home folder is unknown", "der persönliche Ordner ist unbekannt"),
    ("The change could not be saved: {}", "Die Änderung konnte nicht gespeichert werden: {}"),
    ("the settings file belongs to a newer Creative Hub or cannot be read", "die Einstellungen gehören zu einem neueren Creative Hub oder sind nicht lesbar"),
    ("a folder name cannot be saved", "ein Ordnername lässt sich nicht speichern"),
    ("Where is {} installed?", "Wo ist {} installiert?"),
    ("Where shall backups go?", "Wohin sollen Sicherungen?"),
    ("Which folder shall be backed up too?", "Welcher Ordner soll mitgesichert werden?"),
    // What can go wrong with an app.
    ("Cancelled", "Abgebrochen"),
    ("Please close {} first, then try again", "Bitte schließe zuerst {} und versuche es noch einmal"),
    ("Please close the other Creative Hub window first, then try again", "Bitte schließe zuerst das andere Fenster von Creative Hub und versuche es noch einmal"),
    ("Nothing was changed: {}", "Es wurde nichts geändert: {}"),
    ("the running programs could not be listed: {}", "die laufenden Programme ließen sich nicht auflisten: {}"),
    ("the list is empty", "die Liste ist leer"),
    ("the files in {} may not be replaced yet", "die Dateien in {} dürfen noch nicht ersetzt werden"),
    ("the release names an unexpected download address", "der Build nennt eine unerwartete Download-Adresse"),
    ("the download is damaged (wrong checksum); please try again", "der Download ist beschädigt (falsche Prüfsumme); bitte versuche es noch einmal"),
    ("the downloaded archive cannot be unpacked", "das geladene Archiv lässt sich nicht entpacken"),
    ("the downloaded archive does not hold {}", "im geladenen Archiv fehlt {}"),
    ("the folder for downloads is not safe: {}", "der Ordner für Downloads ist nicht sicher: {}"),
    ("files could not be written: {}", "Dateien konnten nicht geschrieben werden: {}"),
    ("The release has no checksum, so it is not used", "Der Build hat keine Prüfsumme und wird deshalb nicht benutzt"),
    ("There is no download for this system", "Für dieses System gibt es keinen Download"),
    ("Another Creative Hub is installing something; please wait", "Ein anderer Creative Hub installiert gerade etwas; bitte warte"),
    ("The app is not installed any more", "Die App ist nicht mehr installiert"),
    ("The hub cannot remove this kind of install", "Diese Art der Installation kann der Hub nicht entfernen"),
    ("The removal could not be started: {}", "Das Entfernen ließ sich nicht starten: {}"),
    ("The uninstaller finished, but the app is still there", "Das Entfernen ist fertig, aber die App ist noch da"),
    ("Update failed: {}", "Das Update ist fehlgeschlagen: {}"),
    ("the files could not be replaced, the old ones stay: {}", "die Dateien konnten nicht ersetzt werden, die alten bleiben: {}"),
    ("the update was interrupted; press Refresh to restore the old version: {}", "das Update wurde unterbrochen; „Neu prüfen“ stellt die alte Version wieder her: {}"),
    ("This system has no package manager", "Dieses System hat keine Paketverwaltung"),
    ("The installer could not be started: {}", "Die Installation ließ sich nicht starten: {}"),
    ("The installer finished, but the app was not found: choose its folder with Locate…", "Die Installation ist fertig, aber die App wurde nicht gefunden: Wähle ihren Ordner mit „Ordner wählen…“"),
    ("The installer finished, but build {} is still installed", "Die Installation ist fertig, aber es ist noch Build {} installiert"),
    ("The password window was closed; nothing was changed", "Das Passwortfenster wurde geschlossen; es wurde nichts geändert"),
    ("The system did not allow it; nothing was changed", "Das System hat es nicht erlaubt; es wurde nichts geändert"),
    ("Windows was not allowed to do it; nothing was changed", "Windows durfte es nicht tun; es wurde nichts geändert"),
    ("The system reported an error (code {})", "Das System meldet einen Fehler (Code {})"),
    ("It was stopped before the end", "Es wurde vor dem Ende angehalten"),
    ("The download failed: {}", "Der Download ist fehlgeschlagen: {}"),
    ("GitHub answered with status {}", "GitHub antwortete mit Status {}"),
    ("This build is no longer offered: press Refresh and try again", "Diesen Build gibt es nicht mehr: Klicke auf „Neu prüfen“ und versuche es noch einmal"),
    ("The older builds could not be listed: {}", "Die älteren Builds ließen sich nicht auflisten: {}"),
    ("no connection: {}", "keine Verbindung: {}"),
    ("no release yet", "noch nichts veröffentlicht"),
    ("the release information could not be read", "die Angaben zum Build sind nicht lesbar"),
    ("{} ended with an error", "{} wurde mit einem Fehler beendet"),
    ("The app could not be started: {}", "Die App konnte nicht gestartet werden: {}"),
    ("{} is not in the chosen folder", "{} ist nicht im gewählten Ordner"),
    ("The folder could not be remembered: {}", "Der Ordner konnte nicht gemerkt werden: {}"),
    ("The folder could not be saved: {}", "Der Ordner konnte nicht gespeichert werden: {}"),
    ("It could not be opened: {}", "Es ließ sich nicht öffnen: {}"),
    ("Please install first: {}", "Bitte zuerst installieren: {}"),
    ("The update is installed, but Creative Hub could not start again by itself: {}", "Das Update ist installiert, aber Creative Hub konnte nicht von selbst neu starten: {}"),
    // Packing a project.
    ("As .zip…", "Als .zip…"),
    ("Packs the project into one file, to keep or to give away. Sounds and pictures that lie elsewhere are not in it.", "Packt das Projekt in eine Datei, zum Aufheben oder Weitergeben. Klänge und Bilder, die woanders liegen, sind nicht dabei."),
    ("Where shall the .zip file go?", "Wohin soll die .zip-Datei?"),
    ("Packed: {}", "Gepackt: {}"),
    ("Packed: {}\nNot in it, because it is a link or cannot be read: {}", "Gepackt: {}\nNicht dabei, weil es eine Verknüpfung ist oder nicht lesbar ist: {}"),
    ("Packing was cancelled", "Das Packen wurde abgebrochen"),
    ("The project was not packed: {}", "Das Projekt wurde nicht gepackt: {}"),
    ("the project is gone, or it is your whole home folder", "das Projekt ist weg oder ist dein ganzer persönlicher Ordner"),
    ("please choose a folder outside the project", "bitte wähle einen Ordner außerhalb des Projekts"),
    ("Please wait until the other work is finished", "Bitte warte, bis die andere Arbeit fertig ist"),
    // The overview.
    ("Overview", "Übersicht"),
    ("Everything is fine", "Alles in Ordnung"),
    ("1 thing to look at", "1 Sache zum Ansehen"),
    ("{} things to look at", "{} Sachen zum Ansehen"),
    ("Fine", "In Ordnung"),
    ("Have a look", "Bitte ansehen"),
    ("Show", "Zeigen"),
    ("Updates for {}", "Updates für {}"),
    ("Not known whether up to date: {}", "Unbekannt, ob aktuell: {}"),
    ("None installed yet", "Noch keine installiert"),
    ("All up to date", "Alle aktuell"),
    ("No folder for backups is chosen yet", "Es ist noch kein Ordner für Sicherungen gewählt"),
    ("Not everything was backed up yet", "Es wurde noch nicht alles gesichert"),
    ("Last one: {}", "Letzte: {}"),
    ("All apps together: {}", "Alle Apps zusammen: {}"),
    ("Not installed; the apps work without it", "Nicht installiert; die Apps laufen auch ohne"),
    ("Measuring is switched off", "Das Messen ist ausgeschaltet"),
    ("Ready to measure", "Bereit zum Messen"),
    // Groups of settings.
    ("When the window is closed:", "Wenn das Fenster zu ist:"),
    ("The list of apps:", "Die Liste der Apps:"),
    ("Colour and text:", "Farbe und Text:"),
    ("The window:", "Das Fenster:"),
    ("If something does not work:", "Wenn etwas nicht klappt:"),
    // Backups.
    ("The backup before this update is without: {}", "In der Sicherung vor diesem Update fehlt: {}"),
    ("Nothing was updated, because the backup before it failed: {}", "Es wurde nichts aktualisiert, weil die Sicherung davor fehlgeschlagen ist: {}"),
    ("no folder is chosen", "es ist kein Ordner gewählt"),
    ("another Creative Hub is at work; please wait", "ein anderer Creative Hub arbeitet gerade; bitte warte"),
    ("{} and {} more", "{} und {} weitere"),
    ("Backed up: {}", "Gesichert: {}"),
    ("Backed up: {}. Not in it, because it is gone, a link or cannot be read: {}", "Gesichert: {}. Nicht dabei, weil es fehlt, eine Verknüpfung ist oder nicht lesbar ist: {}"),
    ("The backup was cancelled", "Die Sicherung wurde abgebrochen"),
    ("Nothing was backed up: {}", "Es wurde nichts gesichert: {}"),
    ("there is nothing to back up yet", "es gibt noch nichts zu sichern"),
    ("The download is larger than announced", "Der Download ist größer als angekündigt"),
    ("there is not enough free space for it", "dafür ist nicht genug Speicherplatz frei"),
    ("the backup is damaged or was not made by Creative Hub", "die Sicherung ist beschädigt oder stammt nicht von Creative Hub"),
    ("a newer Creative Hub made this backup; update the hub first", "diese Sicherung stammt von einem neueren Creative Hub; aktualisiere zuerst den Hub"),
    ("this app keeps no settings on this system", "diese App hat auf diesem System keine Einstellungen"),
    ("Brought back: {}", "Zurückgeholt: {}"),
    ("Not brought back: {}", "Nicht zurückgeholt: {}"),
    ("{} settings", "{}: Einstellungen"),
    ("{} presets", "{}: Presets"),
    ("{} received", "{}: Empfangene Klänge"),
    ("{} autosave", "{}: automatisch Gespeichertes"),
    ("{} (please close {} first)", "{} (bitte schließe zuerst {})"),
    ("Backup", "Sicherung"),
    ("All backups", "Alle Sicherungen"),
    ("Back up everything", "Alles sichern"),
    ("Settings of all apps, the projects they opened last, and your own folders. Not the apps themselves.", "Einstellungen aller Apps, die zuletzt geöffneten Projekte und deine eigenen Ordner. Nicht die Apps selbst."),
    ("Back up now", "Jetzt sichern"),
    ("Choose one first, best on another drive", "Wähle zuerst einen, am besten auf einem anderen Laufwerk"),
    ("Folder for backups", "Ordner für Sicherungen"),
    ("Choose…", "Wählen…"),
    ("Open", "Öffnen"),
    ("Only that app, into the same folder", "Nur diese App, in denselben Ordner"),
    ("Back up an app before its update", "Eine App vor ihrem Update sichern"),
    ("Backups to keep", "So viele Sicherungen behalten"),
    ("Older ones are deleted", "Ältere werden gelöscht"),
    ("Backups:", "Sicherungen:"),
    ("None yet", "Noch keine"),
    ("Everything", "Alles"),
    ("Show…", "Zeigen…"),
    ("What goes into the next one:", "Was in die nächste kommt:"),
    ("Leave out", "Weglassen"),
    ("Cannot be backed up: it is gone, or it is your whole home folder", "Kann nicht gesichert werden: Er ist weg oder ist dein ganzer persönlicher Ordner"),
    ("Already in another folder of this list", "Steckt schon in einem anderen Ordner dieser Liste"),
    ("For sounds, presets and anything else that no app remembers", "Für Sounds, Presets und alles andere, das sich keine App merkt"),
    ("Your own folders", "Deine eigenen Ordner"),
    ("Own folder", "Eigener Ordner"),
    ("Add…", "Hinzufügen…"),
    ("Nothing is overwritten: projects that are still there get a copy beside them, replaced settings are kept in a folder \"before restore\".", "Nichts wird überschrieben: Projekte, die noch da sind, bekommen eine Kopie daneben; ersetzte Einstellungen bleiben in einem Ordner „before restore“."),
    ("Bring everything back", "Alles zurückholen"),
    ("Bring all back", "Alles holen"),
    ("Not on this computer yet: {}", "Noch nicht auf diesem Computer: {}"),
    ("Its apps", "Ihre Apps"),
    ("In this backup:", "In dieser Sicherung:"),
    ("Bring back", "Zurückholen"),
    ("Just now", "Gerade eben"),
    ("1 minute ago", "Vor 1 Minute"),
    ("{} minutes ago", "Vor {} Minuten"),
    ("1 hour ago", "Vor 1 Stunde"),
    ("{} hours ago", "Vor {} Stunden"),
    ("1 day ago", "Vor 1 Tag"),
    ("{} days ago", "Vor {} Tagen"),
    // The settings page.
    ("General", "Allgemein"),
    ("Updates", "Updates"),
    ("Appearance", "Aussehen"),
    ("Storage", "Speicher"),
    ("Advanced", "Erweitert"),
    ("Language", "Sprache"),
    ("The apps have their own", "Die Apps haben ihre eigene"),
    ("Built by hand", "Von Hand gebaut"),
    ("A small book about the hub and every app", "Ein kleines Buch über den Hub und jede App"),
    ("Read", "Lesen"),
    ("Go on without a window", "Ohne Fenster weiterlaufen"),
    ("When you close the window, a symbol stays beside the clock and goes on looking for new builds", "Wenn du das Fenster schließt, bleibt ein Symbol neben der Uhr und sucht weiter nach neuen Builds"),
    ("Start with the computer", "Mit dem Computer starten"),
    ("Without a window, only the symbol beside the clock", "Ohne Fenster, nur das Symbol neben der Uhr"),
    ("Show available apps", "Verfügbare Apps zeigen"),
    ("Lists also the apps that you can still install", "Zeigt auch die Apps, die du noch installieren kannst"),
    ("While the hub is open; it always looks when it starts", "Solange der Hub offen ist; beim Start sucht er immer"),
    ("{}…", "{}…"),
    ("Every hour", "Jede Stunde"),
    ("Every 6 hours", "Alle 6 Stunden"),
    ("Once a day", "Einmal am Tag"),
    ("Only at the start", "Nur beim Start"),
    ("Messages on the desktop", "Meldungen auf dem Desktop"),
    ("When you do not have the hub in front", "Wenn der Hub nicht im Vordergrund ist"),
    ("Update without a click:", "Ohne Klick aktualisieren:"),
    ("No installed app can be updated by itself", "Keine installierte App kann sich selbst aktualisieren"),
    ("Look", "Farben"),
    ("Dark", "Dunkel"),
    ("Light", "Hell"),
    ("Like the system", "Wie das System"),
    ("Apps", "Apps"),
    ("List", "Liste"),
    ("Tiles", "Kacheln"),
    ("Colour", "Akzentfarbe"),
    ("For main buttons, chosen things and progress", "Für wichtige Knöpfe, Gewähltes und Fortschritt"),
    ("Blue", "Blau"),
    ("Green", "Grün"),
    ("Orange", "Orange"),
    ("Red", "Rot"),
    ("Purple", "Lila"),
    ("Gray", "Grau"),
    ("Text size", "Textgröße"),
    ("Small", "Klein"),
    ("Normal", "Normal"),
    ("Large", "Groß"),
    ("System title bar", "Titelleiste des Systems"),
    ("Instead of the hub's own window buttons", "Statt der eigenen Fensterknöpfe des Hubs"),
    ("Counting…", "Zähle…"),
    ("The hub's own files", "Dateien des Hubs"),
    ("Left over from downloads, and what the apps wrote about problems", "Reste von Downloads und was die Apps über Probleme geschrieben haben"),
    ("Delete", "Löschen"),
    ("The apps, without your own files:", "Die Apps, ohne deine eigenen Dateien:"),
    ("Measure in the background", "Im Hintergrund messen"),
    ("While you use Creative Hub, Timesaver watches how smoothly your open apps run. Creative Hub sends nothing itself.", "Während du Creative Hub benutzt, beobachtet Timesaver, wie flüssig deine offenen Apps laufen. Creative Hub sendet selbst nichts."),
    ("Measurements", "Messwerte"),
    ("A short summary, to paste into the chat with Claude", "Eine kurze Zusammenfassung zum Einfügen in den Chat mit Claude"),
    ("Needs Timesaver build {} or newer", "Braucht Timesaver ab Build {}"),
    ("Open measurements", "Messwerte öffnen"),
    ("Open terrain", "Gelände öffnen"),
    ("Copy measurements", "Messwerte kopieren"),
    ("Nothing was changed: Timesaver still measures in the background. Switch that off under Settings, Advanced, then try again", "Es wurde nichts geändert: Timesaver misst noch im Hintergrund. Schalte das unter Einstellungen, Erweitert aus und versuche es dann noch einmal"),
    ("Nothing was measured yet", "Es wurde noch nichts gemessen"),
    ("Measuring in the background could not be started: {}", "Das Messen im Hintergrund konnte nicht gestartet werden: {}"),
    ("Measuring in the background could not be ended: {}", "Das Messen im Hintergrund konnte nicht beendet werden: {}"),
    ("State of the hub", "Zustand des Hubs"),
    ("System, the hub's build and the build of every app, to paste into the chat with Claude. The hub sends nothing itself.", "System, Build des Hubs und Build jeder App, zum Einfügen in den Chat mit Claude. Der Hub sendet selbst nichts."),
    ("Choices on these pages", "Auswahl auf diesen Seiten"),
    ("Your apps, folders and automatic updates stay as they are", "Deine Apps, Ordner und automatischen Updates bleiben, wie sie sind"),
    ("Set back", "Zurücksetzen"),
    // Projects.
    ("Collections:", "Mappen:"),
    ("Used last:", "Zuletzt benutzt:"),
    ("Projects of Ungine, Musiton and Knowlify appear here once you opened them", "Projekte aus Ungine, Musiton und Knowlify erscheinen hier, sobald du sie geöffnet hast"),
    ("Empty: add projects from the list below", "Leer: Füge Projekte aus der Liste unten hinzu"),
    ("1 project", "1 Projekt"),
    ("{} projects", "{} Projekte"),
    ("Open all", "Alle öffnen"),
    ("Remove", "Entfernen"),
    ("Only the collection; your projects stay where they are", "Nur die Mappe; deine Projekte bleiben, wo sie sind"),
    ("Gone: {}", "Weg: {}"),
    ("Take out", "Herausnehmen"),
    ("New collection", "Neue Mappe"),
    ("Keeps a game, its songs and its notes together", "Hält ein Spiel, seine Songs und Notizen zusammen"),
    ("Create", "Anlegen"),
    ("Name", "Name"),
    ("Add to…", "Hinzufügen zu…"),
    // The guide; its chapters are in `guide`.
    ("The apps", "Die Apps"),
    ("Chapter {} of {}", "Kapitel {} von {}"),
    ("Previous", "Zurück"),
    ("Next: {}", "Weiter: {}"),
];

/// Texts without `{}`.
static WHOLE: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let whole = GERMAN.iter().filter(|(english, _)| !english.contains("{}"));
    whole.copied().collect()
});

/// Texts with `{}`, those with the most words of their own first.
static PATTERNS: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    let patterns = GERMAN.iter().filter(|(english, _)| english.contains("{}"));
    let mut patterns: Vec<_> = patterns.copied().collect();
    patterns.sort_by_key(|(english, _)| std::cmp::Reverse(english.len()));
    patterns
});

thread_local! {
    /// The language of the thread that draws the window.
    static SHOWN: Cell<Language> = const { Cell::new(Language::English) };
}

/// Shows everything that this thread draws from now on in `language`.
pub fn show_in(language: Language) {
    SHOWN.set(language);
}

/// The language that this thread draws in.
pub fn shown() -> Language {
    SHOWN.get()
}

/// `english` in the language of the window.
pub fn tr(english: &str) -> String {
    translate(shown(), english)
}

/// `english` in `language`; what is not known stays as it is.
pub fn translate(language: Language, english: &str) -> String {
    let german = match language {
        Language::English => None,
        Language::German => german(english),
    };
    german.unwrap_or_else(|| english.to_owned())
}

/// The German for `english`, if it is known.
fn german(english: &str) -> Option<String> {
    if let Some(german) = WHOLE.get(english) {
        return Some((*german).to_owned());
    }
    PATTERNS.iter().find_map(|(pattern, german)| {
        let mut parts = parts(pattern, english)?.into_iter();
        let mut text = String::new();
        for (i, own) in german.split("{}").enumerate() {
            if i > 0 {
                text.push_str(&translate(Language::German, parts.next()?));
            }
            text.push_str(own);
        }
        Some(text)
    })
}

/// What stands in `text` for every `{}` of `pattern`; `None` if it does not fit.
fn parts<'a>(pattern: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut own = pattern.split("{}");
    let mut rest = text.strip_prefix(own.next()?)?;
    let mut own = own.peekable();
    let mut parts = Vec::new();
    while let Some(next) = own.next() {
        let at = match own.peek() {
            Some(_) => rest.find(next)?,
            // The last words stand at the end.
            None => rest.strip_suffix(next)?.len(),
        };
        // Nothing at all does not count: "…" alone is not "{}…".
        if at == 0 {
            return None;
        }
        parts.push(&rest[..at]);
        rest = &rest[at + next.len()..];
    }
    Some(parts)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Whether there is a German text for `english`.
    pub(crate) fn is_known(english: &str) -> bool {
        german(english).is_some()
    }

    #[test]
    fn both_languages_have_the_same_gaps_and_no_text_twice() {
        for (english, german) in GERMAN {
            let gaps = |text: &str| text.matches("{}").count();
            assert_eq!(gaps(english), gaps(german), "{english}");
            let count = GERMAN.iter().filter(|(e, _)| e == english).count();
            assert_eq!(count, 1, "{english}");
        }
    }

    #[test]
    fn whole_texts_gaps_and_unknown_texts() {
        let german = |text| translate(Language::German, text);
        assert_eq!(german("Refresh"), "Neu prüfen");
        assert_eq!(german("Newest: build 42"), "Neuester: Build 42");
        assert_eq!(
            german("Nothing was changed: the downloaded archive does not hold Musiton.exe"),
            "Es wurde nichts geändert: im geladenen Archiv fehlt Musiton.exe"
        );
        assert_eq!(
            german("3 apps updated, 1 not (see the cards)"),
            "3 Apps aktualisiert, 1 nicht (siehe Karten)"
        );
        assert_eq!(german("…"), "…");
        assert_eq!(german("my song"), "my song");
        assert_eq!(translate(Language::English, "Refresh"), "Refresh");
        assert_eq!(tr("Refresh"), "Refresh");
        show_in(Language::German);
        assert_eq!(tr("Refresh"), "Neu prüfen");
    }

    /// Reads the visible texts of the pages out of their code.
    #[test]
    fn every_text_of_the_window_is_translated() {
        let mut found = 0;
        for code in [
            include_str!("view.rs"),
            include_str!("settings_view.rs"),
            include_str!("projects_view.rs"),
            include_str!("health_view.rs"),
            include_str!("background.rs"),
            include_str!("app.rs"),
        ] {
            let code = code.split("#[cfg(test)]").next().unwrap();
            for rest in code.split("tr(\"").skip(1) {
                let text = rest.split("\")").next().unwrap();
                assert!(is_known(&text.replace("\\\"", "\"")), "{text}");
                found += 1;
            }
        }
        assert!(found > 40, "{found}");
    }
}
