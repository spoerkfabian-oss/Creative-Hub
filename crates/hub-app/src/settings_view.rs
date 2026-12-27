//! Drawing the settings page. Pure like `view`: returns what the user asked for.

use egui::{vec2, Align, Button, Layout, Sense, Stroke, StrokeKind, Ui, WidgetInfo};
use hub_core::catalog::{AppId, HUB};
use hub_core::prefs::{Accent, CheckEvery, Choice, Prefs};

use crate::look;
use crate::view::{Action, AppCard};

/// Width of the list of sections.
const SECTIONS: f32 = 104.0;
/// Most of a row's width that its controls may take.
const CONTROLS: f32 = 236.0;
/// Size of a switch.
const SWITCH: egui::Vec2 = vec2(34.0, 18.0);

/// A section of the settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// The hub itself.
    General,
    /// Looking for builds and installing them.
    Updates,
    /// Colours, text and window buttons.
    Appearance,
    /// How much space things take.
    Storage,
    /// For problems.
    Advanced,
}

impl Page {
    const ALL: [Page; 5] = [
        Page::General,
        Page::Updates,
        Page::Appearance,
        Page::Storage,
        Page::Advanced,
    ];

    fn name(self) -> &'static str {
        match self {
            Page::General => "General",
            Page::Updates => "Updates",
            Page::Appearance => "Appearance",
            Page::Storage => "Storage",
            Page::Advanced => "Advanced",
        }
    }
}

/// How much space the apps and the hub's downloads take, in bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Space {
    /// Every installed app that has a folder of its own.
    pub apps: Vec<(AppId, u64)>,
    /// What is left of downloads, and what the apps wrote about problems.
    pub downloads: u64,
}

/// What the settings page shows.
#[derive(Debug, Clone, Copy)]
pub struct Shown<'a> {
    /// The chosen section.
    pub page: Page,
    /// The user's choices.
    pub prefs: Prefs,
    /// The apps.
    pub cards: &'a [AppCard],
    /// Build of the running hub (`None` = built by hand).
    pub build: Option<u64>,
    /// How much space things take (`None` = still being counted).
    pub space: Option<&'a Space>,
    /// Something is being installed or removed.
    pub busy: bool,
}

/// `bytes` for people.
pub fn size_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    match mb {
        _ if mb >= 1000.0 => format!("{:.1} GB", mb / 1000.0),
        _ if mb >= 10.0 => format!("{mb:.0} MB"),
        _ => format!("{mb:.1} MB"),
    }
}

/// Draws the settings page; returns the actions the user triggered this frame.
pub fn settings_ui(ui: &mut Ui, shown: Shown<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            vec2(SECTIONS, ui.available_height()),
            Layout::top_down_justified(Align::Min),
            |ui| {
                for page in Page::ALL {
                    let button = Button::selectable(page == shown.page, page.name());
                    if ui.add(button).clicked() {
                        actions.push(Action::OpenSettings(page));
                    }
                }
            },
        );
        egui::ScrollArea::vertical()
            .id_salt(shown.page.name())
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    match shown.page {
                        Page::General => general_ui(ui, shown, &mut actions),
                        Page::Updates => updates_ui(ui, shown, &mut actions),
                        Page::Appearance => appearance_ui(ui, shown, &mut actions),
                        Page::Storage => storage_ui(ui, shown, &mut actions),
                        Page::Advanced => advanced_ui(ui, shown, &mut actions),
                    }
                });
            });
    });
    actions
}

/// One setting: what it is and does on the left, its controls on the right. `add` places them
/// from right to left.
fn row(ui: &mut Ui, title: &str, text: &str, add: impl FnOnce(&mut Ui)) {
    look::area(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            let width = (ui.available_width() - CONTROLS).max(120.0);
            // As high as the controls, so that one line and several both start at the top.
            let size = vec2(width, ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ui.label(look::title(ui, title));
                if !text.is_empty() {
                    ui.weak(text);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), add);
        });
    });
}

/// A switch that is on or off; whether it was clicked. `name`: for the screen reader.
fn switch(ui: &mut Ui, on: bool, name: &str) -> bool {
    let (rect, response) = ui.allocate_exact_size(SWITCH, Sense::click());
    response.widget_info(|| WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    let visuals = ui.style().interact_selectable(&response, on);
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, visuals.bg_fill);
    let mut knob = rect.shrink(4.0);
    knob.set_width(knob.height());
    if on {
        knob = knob.translate(vec2(rect.width() - 8.0 - knob.width(), 0.0));
    }
    painter.rect_filled(knob, 0.0, visuals.fg_stroke.color);
    if response.has_focus() {
        painter.rect_stroke(rect, 0.0, visuals.fg_stroke, StrokeKind::Outside);
    }
    response.clicked()
}

/// A setting that is on or off.
fn switch_row(ui: &mut Ui, title: &str, text: &str, on: bool) -> bool {
    let mut clicked = false;
    row(ui, title, text, |ui| clicked = switch(ui, on, title));
    clicked
}

/// Buttons side by side, one of them chosen; the one that was clicked.
fn segments<C: Choice>(ui: &mut Ui, chosen: C) -> Option<C> {
    let mut clicked = None;
    // The row is filled from the right.
    for choice in C::ALL.iter().rev() {
        let button = Button::selectable(*choice == chosen, choice.label());
        if ui.add(button.frame_when_inactive(true)).clicked() {
            clicked = Some(*choice);
        }
    }
    clicked
}

/// A setting with a button.
fn button_row(ui: &mut Ui, title: &str, text: &str, enabled: bool, button: &str) -> bool {
    let mut clicked = false;
    row(ui, title, text, |ui| {
        clicked = ui.add_enabled(enabled, Button::new(button)).clicked();
    });
    clicked
}

fn general_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let prefs = shown.prefs;
    let build = shown
        .build
        .map_or("Built by hand".to_owned(), |b| format!("Build {b}"));
    if button_row(ui, "Creative Hub", &build, true, "All versions") {
        actions.push(Action::ShowVersions(HUB.id));
    }
    let text = "Lists also the apps that you can still install";
    if switch_row(ui, "Show available apps", text, prefs.available) {
        actions.push(Action::SetPrefs(Prefs {
            available: !prefs.available,
            ..prefs
        }));
    }
}

fn updates_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let prefs = shown.prefs;
    let text = "While the hub is open; it always looks when it starts";
    row(ui, "Look for new builds", text, |ui| {
        ui.menu_button(format!("{}…", prefs.check.label()), |ui| {
            for check in CheckEvery::ALL {
                let button = Button::selectable(*check == prefs.check, check.label());
                if ui.add(button).clicked() {
                    actions.push(Action::SetPrefs(Prefs {
                        check: *check,
                        ..prefs
                    }));
                }
            }
        });
    });
    let text = "When you do not have the hub in front";
    if switch_row(ui, "Messages on the desktop", text, prefs.messages) {
        actions.push(Action::SetPrefs(Prefs {
            messages: !prefs.messages,
            ..prefs
        }));
    }
    ui.add_space(8.0);
    ui.weak("Update without a click:");
    ui.add_space(4.0);
    let mut none = true;
    for card in shown.cards.iter().filter(|c| c.auto || c.can_go_back()) {
        none = false;
        if switch_row(ui, card.info.name, "", card.auto) {
            actions.push(Action::ChangeAuto(card.info.id));
        }
    }
    if none {
        ui.weak("No installed app can be updated by itself");
    }
}

fn appearance_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let prefs = shown.prefs;
    row(ui, "Look", "", |ui| {
        if let Some(mode) = segments(ui, prefs.mode) {
            actions.push(Action::SetPrefs(Prefs { mode, ..prefs }));
        }
    });
    let text = "For main buttons, chosen things and progress";
    row(ui, "Colour", text, |ui| {
        for accent in Accent::ALL.iter().rev() {
            if color_ui(ui, *accent, *accent == prefs.accent) {
                actions.push(Action::SetPrefs(Prefs {
                    accent: *accent,
                    ..prefs
                }));
            }
        }
    });
    row(ui, "Text size", "", |ui| {
        if let Some(text) = segments(ui, prefs.text) {
            actions.push(Action::SetPrefs(Prefs { text, ..prefs }));
        }
    });
    let text = "Instead of the hub's own window buttons";
    if switch_row(ui, "System title bar", text, prefs.system_frame) {
        actions.push(Action::SetPrefs(Prefs {
            system_frame: !prefs.system_frame,
            ..prefs
        }));
    }
}

/// A square in the colour of `accent`; whether it was clicked.
fn color_ui(ui: &mut Ui, accent: Accent, chosen: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
    let name = accent.label();
    response.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, true, chosen, name));
    let painter = ui.painter();
    painter.rect_filled(rect.shrink(3.0), 0.0, look::sample(accent));
    if chosen || response.hovered() || response.has_focus() {
        let color = if chosen {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        painter.rect_stroke(rect, 0.0, Stroke::new(1.5, color), StrokeKind::Inside);
    }
    response.on_hover_text(name).clicked()
}

fn storage_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let Some(space) = shown.space else {
        ui.weak("Counting…");
        return;
    };
    let text = "Left over from downloads, and what the apps wrote about problems";
    row(ui, "The hub's own files", text, |ui| {
        let enabled = space.downloads > 0 && !shown.busy;
        if ui.add_enabled(enabled, Button::new("Delete")).clicked() {
            actions.push(Action::DeleteDownloads);
        }
        ui.label(size_text(space.downloads));
    });
    ui.add_space(8.0);
    ui.weak("The apps, without your own files:");
    ui.add_space(4.0);
    for card in shown.cards {
        let size = space.apps.iter().find(|(id, _)| *id == card.info.id);
        if let Some((_, size)) = size {
            row(ui, card.info.name, "", |ui| {
                ui.label(size_text(*size));
            });
        }
    }
}

fn advanced_ui(ui: &mut Ui, _shown: Shown<'_>, actions: &mut Vec<Action>) {
    let text = "System, the hub's build and the build of every app, to paste into the chat with \
                Claude. The hub sends nothing itself.";
    if button_row(ui, "State of the hub", text, true, "Copy") {
        actions.push(Action::CopyOverview);
    }
    let text = "Your apps, folders and automatic updates stay as they are";
    if button_row(ui, "Choices on these pages", text, true, "Set back") {
        actions.push(Action::SetPrefs(Prefs::default()));
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use hub_core::prefs::{Mode, TextSize};

    use super::*;
    use crate::view::tests::{portable, APP};

    /// Opens `page` and clicks `clicks` one after the other.
    fn run(page: Page, clicks: &[&str]) -> Vec<Action> {
        let mut card = AppCard::checking(&APP);
        card.installed = Some(portable(Some(41)));
        let cards = vec![card];
        let space = Space {
            apps: vec![(APP.id, 250_000_000)],
            downloads: 1_500_000,
        };
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                let shown = Shown {
                    page,
                    prefs: Prefs::default(),
                    cards: &cards,
                    build: Some(12),
                    space: Some(&space),
                    busy: false,
                };
                actions.extend(settings_ui(ui, shown));
            },
            Vec::new(),
        );
        harness.run();
        for click in clicks {
            // A switch has the same name as the text beside it, which comes first.
            harness.get_all_by_label(click).last().unwrap().click();
            harness.run();
        }
        harness.state().clone()
    }

    #[test]
    fn every_setting_can_be_changed() {
        let old = Prefs::default();
        for (page, click, new) in [
            (
                Page::General,
                "Show available apps",
                Prefs {
                    available: false,
                    ..old
                },
            ),
            (
                Page::Updates,
                "Messages on the desktop",
                Prefs {
                    messages: false,
                    ..old
                },
            ),
            (
                Page::Appearance,
                "Like the system",
                Prefs {
                    mode: Mode::System,
                    ..old
                },
            ),
            (
                Page::Appearance,
                "Orange",
                Prefs {
                    accent: Accent::Orange,
                    ..old
                },
            ),
            (
                Page::Appearance,
                "Large",
                Prefs {
                    text: TextSize::Large,
                    ..old
                },
            ),
            (Page::Advanced, "Set back", old),
        ] {
            assert_eq!(run(page, &[click]), [Action::SetPrefs(new)], "{click}");
        }
    }

    #[test]
    fn the_time_between_two_looks_is_chosen_from_a_list() {
        let new = Prefs {
            check: CheckEvery::Day,
            ..Prefs::default()
        };
        let clicks = ["Every 6 hours…", "Once a day"];
        assert_eq!(run(Page::Updates, &clicks), [Action::SetPrefs(new)]);
    }

    #[test]
    fn sections_and_buttons_work() {
        for (page, click, action) in [
            (
                Page::General,
                "Storage",
                Action::OpenSettings(Page::Storage),
            ),
            (Page::General, "All versions", Action::ShowVersions(HUB.id)),
            (Page::Updates, APP.name, Action::ChangeAuto(APP.id)),
            (Page::Storage, "Delete", Action::DeleteDownloads),
            (Page::Advanced, "Copy", Action::CopyOverview),
        ] {
            assert_eq!(run(page, &[click]), [action], "{click}");
        }
    }

    #[test]
    fn sizes_are_readable() {
        for (bytes, text) in [
            (0, "0.0 MB"),
            (1_500_000, "1.5 MB"),
            (250_000_000, "250 MB"),
            (3_210_000_000, "3.2 GB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
    }
}
