//! The guide: a small book about the hub and the apps, one chapter per page.

use egui::{vec2, Align, Button, Layout, Ui};
use hub_core::catalog::AppId;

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
            ("An app is installed, but not found", "Open the menu of its card, click \"Locate…\" and choose the folder it is in."),
        ],
    },
    Chapter {
        title: "Updates",
        app: None,
        parts: &[
            ("One app or all", "\"Update\" on a card updates that app, \"Update all\" at the top all of them, one after the other. The card says what is new."),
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

/// Draws the guide, open at `chapter` (counted from 0); returns the actions the user triggered
/// this frame.
pub fn guide_ui(ui: &mut Ui, chapter: usize) -> Vec<Action> {
    let mut actions = Vec::new();
    let chapter = chapter.min(BOOK.len() - 1);
    ui.horizontal_top(|ui| {
        let size = vec2(CHAPTERS, ui.available_height());
        ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
            let list = egui::ScrollArea::vertical().id_salt("chapters");
            list.auto_shrink(false).show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    for (n, page) in BOOK.iter().enumerate() {
                        if n > 0 && page.app.is_some() != BOOK[n - 1].app.is_some() {
                            ui.add_space(4.0);
                            ui.weak("The apps");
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
    look::area(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.weak(format!("Chapter {} of {}", chapter + 1, BOOK.len()));
        ui.heading(BOOK[chapter].title);
        for (heading, text) in BOOK[chapter].parts {
            ui.add_space(12.0);
            ui.label(look::title(ui, heading));
            ui.add_space(2.0);
            ui.label(*text);
        }
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if chapter > 0 && ui.button("Previous").clicked() {
                actions.push(Action::OpenGuide(chapter - 1));
            }
            if let Some(next) = BOOK.get(chapter + 1) {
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
    fn pages_are_turned() {
        let last = BOOK.len() - 1;
        assert_eq!(click(0, "Updates"), [Action::OpenGuide(1)]);
        assert_eq!(click(0, "Next: Updates"), [Action::OpenGuide(1)]);
        assert_eq!(click(last, "Previous"), [Action::OpenGuide(last - 1)]);
        // A chapter that does not exist shows the last one.
        assert_eq!(click(99, "Previous"), [Action::OpenGuide(last - 1)]);
    }
}
