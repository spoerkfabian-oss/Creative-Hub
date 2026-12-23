//! Drawing the app cards. Pure: returns what the user asked for, changes nothing.

use hub_core::catalog::{AppId, AppInfo};
use hub_core::install::{Env, Installed};
use hub_core::release::Release;
use hub_core::source::FetchError;

/// What the user asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Check all apps again.
    Refresh,
    /// Start the app.
    Start(AppId),
    /// Install the app.
    Install(AppId),
    /// Update the app.
    Update(AppId),
    /// Open the app's install folder.
    OpenFolder(AppId),
    /// Update every app that has an update.
    UpdateAll,
}

/// One card's data.
#[derive(Debug, Clone)]
pub struct AppCard {
    /// The app.
    pub info: &'static AppInfo,
    /// Local status (`None` = still looking).
    pub installed: Option<Installed>,
    /// Newest release (`None` = still checking).
    pub latest: Option<Result<Release, FetchError>>,
}

/// Draws the header and all cards; returns the actions the user triggered this frame.
pub fn hub_ui(ui: &mut egui::Ui, cards: &[AppCard], env: &Env) -> Vec<Action> {
    let _ = (ui, cards, env);
    Vec::new()
}
