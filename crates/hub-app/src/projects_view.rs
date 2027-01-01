//! Drawing the page with the projects of all apps. Pure like `view`: returns what the user asked
//! for.

use egui::{Button, Id, Ui};
use hub_core::catalog::app as app_info;
use hub_core::projects::{recent, Collection, Project, Used};

use crate::computer::Computer;
use crate::language::tr;
use crate::look;
use crate::settings_view::{ago, heading, own_job_ui, plain_row, row};
use crate::view::{Action, JobView};

/// The projects of all apps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Projects {
    /// Those that are still there, the one used last first.
    pub recent: Vec<Used>,
    /// The user's collections.
    pub collections: Vec<Collection>,
    /// Projects in collections that are gone.
    pub gone: Vec<Project>,
    /// The time when this was looked up, in seconds since 1970.
    pub now: u64,
}

impl Projects {
    /// Looks them up; touches the disk.
    pub fn look(computer: &Computer) -> Self {
        let collections = computer.store().settings().collections().to_vec();
        let all = collections.iter().flat_map(|c| &c.projects);
        Projects {
            gone: all.filter(|p| !p.path.exists()).cloned().collect(),
            recent: recent(&computer.dirs),
            collections,
            now: (computer.now)(),
        }
    }
}

/// The name of the app that opens `project`.
fn app_name(project: &Project) -> &'static str {
    app_info(project.app).map_or("", |app| app.name)
}

/// Draws the page; returns the actions the user triggered this frame. `job`: what runs.
pub fn projects_ui(ui: &mut Ui, projects: Option<&Projects>, job: Option<JobView>) -> Vec<Action> {
    let mut actions = Vec::new();
    let Some(projects) = projects else {
        ui.weak(tr("Looking…"));
        return actions;
    };
    let area = egui::ScrollArea::vertical().auto_shrink(false);
    area.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            own_job_ui(ui, job, &mut actions);
            let busy = job.is_some();
            heading(ui, "Collections:");
            for collection in &projects.collections {
                collection_ui(ui, collection, &projects.gone, busy, &mut actions);
                ui.add_space(6.0);
            }
            new_collection_ui(ui, &mut actions);
            heading(ui, "Used last:");
            if projects.recent.is_empty() {
                ui.weak(tr(
                    "Projects of Ungine, Musiton and Knowlify appear here once you opened them",
                ));
            }
            for used in &projects.recent {
                recent_ui(ui, used, projects, busy, &mut actions);
            }
        });
    });
    actions
}

fn collection_ui(
    ui: &mut Ui,
    collection: &Collection,
    gone: &[Project],
    busy: bool,
    actions: &mut Vec<Action>,
) {
    let name = &collection.name;
    let text = match collection.projects.len() {
        0 => "Empty: add projects from the list below".to_owned(),
        1 => "1 project".to_owned(),
        n => format!("{n} projects"),
    };
    plain_row(ui, name, &tr(&text), |ui| {
        let some = collection.projects.iter().any(|p| !gone.contains(p));
        if look::main_button(ui, some, "Open all").clicked() {
            actions.push(Action::OpenCollection(name.clone()));
        }
        let hint = "Only the collection; your projects stay where they are";
        if ui.button(tr("Remove")).on_hover_text(tr(hint)).clicked() {
            actions.push(Action::RemoveCollection(name.clone()));
        }
    });
    for project in &collection.projects {
        let missing = gone.contains(project);
        let text = if missing {
            format!("Gone: {}", project.path.display())
        } else {
            app_name(project).to_owned()
        };
        plain_row(ui, &project.name(), &tr(&text), |ui| {
            if ui.add_enabled(!missing, Button::new(tr("Open"))).clicked() {
                actions.push(Action::OpenProject(project.clone()));
            }
            pack_ui(ui, project, !missing && !busy, actions);
            if ui.button(tr("Take out")).clicked() {
                actions.push(Action::ChangeCollection(name.clone(), project.clone()));
            }
        });
    }
}

/// The field for the name of a new collection.
fn new_collection_ui(ui: &mut Ui, actions: &mut Vec<Action>) {
    let id = Id::unique("name of the new collection");
    let mut name: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let text = "Keeps a game, its songs and its notes together";
    row(ui, "New collection", text, |ui| {
        let create = ui.add_enabled(!name.trim().is_empty(), Button::new(tr("Create")));
        let field = egui::TextEdit::singleline(&mut name)
            .hint_text(tr("Name"))
            .char_limit(60);
        let field = ui.add(field);
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (create.clicked() || enter) && !name.trim().is_empty() {
            actions.push(Action::NewCollection(name.trim().to_owned()));
            name.clear();
        }
    });
    ui.data_mut(|d| d.insert_temp(id, name));
}

/// The button that packs `project`.
fn pack_ui(ui: &mut Ui, project: &Project, enabled: bool, actions: &mut Vec<Action>) {
    let button = ui.add_enabled(enabled, Button::new(tr("As .zip…")));
    let hint = "Packs the project into one file, to keep or to give away. Sounds and pictures \
                that lie elsewhere are not in it.";
    if button.on_hover_text(tr(hint)).clicked() {
        actions.push(Action::PackProject(project.clone()));
    }
}

fn recent_ui(ui: &mut Ui, used: &Used, projects: &Projects, busy: bool, actions: &mut Vec<Action>) {
    let project = &used.project;
    let mut text = app_name(project).to_owned();
    if used.at > 0 {
        text = format!("{text}, {}", tr(&ago(projects.now, used.at)).to_lowercase());
    }
    let text = format!("{text}\n{}", project.path.display());
    plain_row(ui, &project.name(), &text, |ui| {
        if ui.button(tr("Open")).clicked() {
            actions.push(Action::OpenProject(project.clone()));
        }
        pack_ui(ui, project, !busy, actions);
        let mut free = projects.collections.iter();
        let mut free = free.by_ref().filter(|c| !c.projects.contains(project));
        let Some(first) = free.next() else {
            return;
        };
        ui.menu_button(tr("Add to…"), |ui| {
            for collection in std::iter::once(first).chain(free) {
                if ui.button(&collection.name).clicked() {
                    let name = collection.name.clone();
                    actions.push(Action::ChangeCollection(name, project.clone()));
                }
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use hub_core::catalog::AppId;

    use super::*;

    fn project(app: AppId, path: &str) -> Project {
        Project {
            app,
            path: path.into(),
        }
    }

    /// Clicks `clicks` one after the other; `typed` goes into the field for a name first.
    fn run(projects: Option<Projects>, typed: Option<&str>, clicks: &[&str]) -> Vec<Action> {
        let mut harness = Harness::new_ui_state(
            move |ui, actions: &mut Vec<Action>| {
                actions.extend(projects_ui(ui, projects.as_ref(), None));
            },
            Vec::new(),
        );
        harness.set_size(egui::vec2(520.0, 900.0));
        harness.run();
        if let Some(text) = typed {
            let field = harness.get_by_role(egui::accesskit::Role::TextInput);
            field.focus();
            harness.run();
            harness
                .get_by_role(egui::accesskit::Role::TextInput)
                .type_text(text);
            harness.run();
        }
        for click in clicks {
            harness.get_all_by_label(click).last().unwrap().click();
            harness.run();
        }
        harness.state().clone()
    }

    #[test]
    fn projects_are_opened_and_collected() {
        assert!(run(None, None, &["Looking…"]).is_empty());
        let song = project(AppId::Musiton, "/music/Song.musiton");
        let gone = project(AppId::Ungine, "/games/Maze.ungineproj");
        let projects = Projects {
            recent: vec![Used {
                project: song.clone(),
                at: 1_000,
            }],
            collections: vec![Collection {
                name: "Maze".to_owned(),
                projects: vec![gone.clone()],
            }],
            gone: vec![gone.clone()],
            now: 8_200,
        };
        let click = |clicks: &[&str]| run(Some(projects.clone()), None, clicks);
        assert_eq!(click(&["Open"]), [Action::OpenProject(song.clone())]);
        let pack = Action::PackProject(song.clone());
        assert_eq!(click(&["As .zip…"]), [pack]);
        let add = Action::ChangeCollection("Maze".to_owned(), song.clone());
        // The entry of the menu lies above the title of the collection.
        assert_eq!(click(&["Add to…", "Maze"]), [add]);
        let out = Action::ChangeCollection("Maze".to_owned(), gone);
        assert_eq!(click(&["Take out"]), [out]);
        let remove = Action::RemoveCollection("Maze".to_owned());
        assert_eq!(click(&["Remove"]), [remove]);
        assert!(click(&["Open all"]).is_empty(), "nothing in it is left");
        assert!(click(&["Musiton, 2 hours ago\n/music/Song.musiton"]).is_empty());

        assert!(click(&["Create"]).is_empty(), "without a name");
        let new = run(Some(projects.clone()), Some("My game "), &["Create"]);
        assert_eq!(new, [Action::NewCollection("My game".to_owned())]);

        let mut full = projects;
        full.collections[0].projects = vec![song];
        full.gone.clear();
        let open = run(Some(full), None, &["Open all"]);
        assert_eq!(open, [Action::OpenCollection("Maze".to_owned())]);
    }
}
