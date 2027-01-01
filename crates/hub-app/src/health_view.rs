//! Drawing the overview on the settings page: whether everything is fine. Pure like `view`:
//! returns what the user asked for.

use egui::{RichText, Ui};
use hub_core::catalog::AppId;
use hub_core::install::Installed;
use hub_core::measure;
use hub_core::status::Status;

use crate::language::tr;
use crate::look;
use crate::settings_view::{ago, plain_row, size_text, Page, Shown};
use crate::view::{Action, AppCard};

/// Age of the last backup, in seconds, from which a new one is suggested.
const OLD_BACKUP: u64 = 30 * 86_400;

/// What the overview thinks of something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Still being looked up.
    Looking,
    /// Nothing to do.
    Fine,
    /// The user should have a look.
    Look,
}

/// A line of the overview.
struct Line {
    title: &'static str,
    state: State,
    /// In the window's language.
    text: String,
    /// Where there is more about it.
    more: Action,
}

/// Whether the apps are up to date.
fn apps(shown: Shown<'_>) -> Line {
    let names = |wanted: &dyn Fn(&AppCard) -> bool| {
        let found = shown.cards.iter().filter(|c| wanted(c));
        let names: Vec<_> = found.map(|c| c.info.name).collect();
        (!names.is_empty()).then(|| names.join(", "))
    };
    let installed = |c: &AppCard| matches!(c.installed, Some(Installed::Installed { .. }));
    let looking = names(&|c| c.installed.is_none() || installed(c) && c.latest.is_none());
    let old = names(&|c| c.status() == Some(Status::UpdateAvailable));
    let compared = |c: &AppCard| {
        let known = [Status::UpToDate, Status::UpdateAvailable, Status::Ahead];
        c.status().is_some_and(|status| known.contains(&status))
    };
    let unknown = names(&|c| installed(c) && !compared(c));
    let (state, text) = if looking.is_some() {
        (State::Looking, tr("Looking…"))
    } else if let Some(names) = old {
        (State::Look, tr(&format!("Updates for {names}")))
    } else if let Some(names) = unknown {
        (
            State::Look,
            tr(&format!("Not known whether up to date: {names}")),
        )
    } else if names(&installed).is_none() {
        (State::Fine, tr("None installed yet"))
    } else {
        (State::Fine, tr("All up to date"))
    };
    Line {
        title: "Apps",
        state,
        text,
        more: Action::GoBack,
    }
}

/// When everything was backed up last.
fn backup(shown: Shown<'_>) -> Line {
    let (state, text) = match shown.backups {
        None => (State::Looking, tr("Looking…")),
        Some(backups) if backups.folder.is_none() => {
            (State::Look, tr("No folder for backups is chosen yet"))
        }
        // The newest comes first; one of a single app is not enough.
        Some(backups) => match backups.found.iter().find(|b| b.app.is_none()) {
            None => (State::Look, tr("Not everything was backed up yet")),
            Some(last) => {
                let age = backups.now.saturating_sub(last.created);
                let state = if age > OLD_BACKUP {
                    State::Look
                } else {
                    State::Fine
                };
                let text = format!("Last one: {}", ago(backups.now, last.created));
                (state, tr(&text))
            }
        },
    };
    Line {
        title: "Backup",
        state,
        text,
        more: Action::OpenSettings(Page::Backup),
    }
}

/// How much space all apps take together.
fn space(shown: Shown<'_>) -> Line {
    let (state, text) = match shown.space {
        None => (State::Looking, tr("Counting…")),
        Some(space) => {
            let all: u64 = space.apps.iter().map(|(_, size)| size).sum();
            let text = format!("All apps together: {}", size_text(all + space.downloads));
            (State::Fine, tr(&text))
        }
    };
    Line {
        title: "Storage",
        state,
        text,
        more: Action::OpenSettings(Page::Storage),
    }
}

/// Whether Timesaver can measure. The suite works without it, so only a Timesaver that is too old
/// is worth a look.
fn timesaver(shown: Shown<'_>) -> Line {
    let card = shown.cards.iter().find(|c| c.info.id == AppId::Timesaver);
    let installed = card.and_then(|c| c.installed.as_ref());
    let able = installed.is_some_and(|i| measure::program(i, shown.env.platform).is_some());
    let (state, text) = match installed {
        None if card.is_some() => (State::Looking, "Looking…".to_owned()),
        None | Some(Installed::NotInstalled) => (
            State::Fine,
            "Not installed; the apps work without it".to_owned(),
        ),
        Some(_) if !shown.prefs.measure => (State::Fine, "Measuring is switched off".to_owned()),
        Some(_) if able => (State::Fine, "Ready to measure".to_owned()),
        Some(_) => {
            let text = format!("Needs Timesaver build {} or newer", measure::SINCE);
            (State::Look, text)
        }
    };
    Line {
        title: "Timesaver",
        state,
        text: tr(&text),
        more: Action::OpenSettings(Page::Advanced),
    }
}

/// Draws the overview.
pub fn health_ui(ui: &mut Ui, shown: Shown<'_>, actions: &mut Vec<Action>) {
    let lines = [apps(shown), backup(shown), space(shown), timesaver(shown)];
    let count = |state| lines.iter().filter(|l| l.state == state).count();
    let text = match (count(State::Looking), count(State::Look)) {
        (0, 0) => "Everything is fine".to_owned(),
        (0, 1) => "1 thing to look at".to_owned(),
        (0, n) => format!("{n} things to look at"),
        _ => "Looking…".to_owned(),
    };
    ui.label(look::title(ui, &tr(&text)));
    ui.add_space(8.0);
    for line in lines {
        plain_row(ui, &tr(line.title), &line.text, |ui| {
            if ui.button(tr("Show")).clicked() {
                actions.push(line.more);
            }
            match line.state {
                State::Looking => {}
                State::Fine => {
                    ui.weak(tr("Fine"));
                }
                State::Look => {
                    let color = ui.visuals().warn_fg_color;
                    ui.label(RichText::new(tr("Have a look")).color(color));
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use hub_core::backup::Backup;
    use hub_core::prefs::Prefs;

    use super::*;
    use crate::settings_view::{settings_ui, Backups, Space};
    use crate::view::tests::{env, portable, release, APP};

    /// The overview with an app of build `have`; the newest is 42.
    fn run(
        have: Option<u64>,
        backups: Option<Backups>,
        click: Option<usize>,
    ) -> Harness<'static, Vec<Action>> {
        let mut card = AppCard::checking(&APP);
        card.installed = Some(portable(have));
        card.latest = Some(Ok(release(Some(42), None)));
        let cards = vec![card];
        let env = env();
        let space = Space {
            apps: vec![(APP.id, 250_000_000)],
            downloads: 0,
        };
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                let shown = Shown {
                    page: Page::Overview,
                    prefs: Prefs::default(),
                    cards: &cards,
                    env: &env,
                    build: Some(12),
                    space: Some(&space),
                    busy: false,
                    job: None,
                    backups: backups.as_ref(),
                    open: None,
                };
                actions.extend(settings_ui(ui, shown));
            },
            Vec::new(),
        );
        harness.set_size(egui::vec2(800.0, 600.0));
        harness.run();
        if let Some(n) = click {
            harness.get_all_by_label("Show").nth(n).unwrap().click();
            harness.run();
        }
        harness
    }

    /// Backups of `app` made `days` ago.
    fn made(app: Option<AppId>, days: u64) -> Option<Backups> {
        let now = 1_000_000_000;
        Some(Backups {
            folder: Some("/backups".into()),
            found: vec![Backup {
                file: "/backups/a.zip".into(),
                app,
                created: now - days * 86_400,
                size: 1,
            }],
            now,
            ..Backups::default()
        })
    }

    #[test]
    fn everything_is_fine_or_it_says_what_is_not() {
        let fine = run(Some(42), made(None, 3), None);
        for text in [
            "Everything is fine",
            "All up to date",
            "Last one: 3 days ago",
            "All apps together: 250 MB",
        ] {
            fine.get_by_label(text);
        }
        let old = run(Some(41), made(None, 31), None);
        old.get_by_label("2 things to look at");
        old.get_by_label(&format!("Updates for {}", APP.name));
        run(Some(42), made(Some(APP.id), 1), None).get_by_label("Not everything was backed up yet");
        run(Some(42), Some(Backups::default()), None).get_by_label("1 thing to look at");
        // Without a known build nobody can say that it is up to date.
        let text = format!("Not known whether up to date: {}", APP.name);
        run(None, made(None, 3), None).get_by_label(&text);
        // Nothing is called fine before all is known.
        assert!(run(Some(42), None, None)
            .query_by_label("Everything is fine")
            .is_none());
    }

    #[test]
    fn every_line_leads_to_more() {
        for (n, action) in [
            Action::GoBack,
            Action::OpenSettings(Page::Backup),
            Action::OpenSettings(Page::Storage),
            Action::OpenSettings(Page::Advanced),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(run(Some(42), made(None, 3), Some(n)).state(), &[action]);
        }
    }
}
