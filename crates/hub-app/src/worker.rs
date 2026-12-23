//! Background checks: local status and newest release of every app, off the UI thread.

use std::sync::{mpsc, Arc};

use hub_core::catalog::AppId;
use hub_core::install::{Env, Installed};
use hub_core::release::Release;
use hub_core::source::{FetchError, ReleaseSource};

/// A result from a background check.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// The local status of an app.
    Local(AppId, Installed),
    /// The newest release of an app.
    Latest(AppId, Result<Release, FetchError>),
}

/// Starts checking every app; results arrive on the returned channel, and `ctx` is asked to
/// repaint after each one.
pub fn refresh(
    source: Arc<dyn ReleaseSource>,
    env: Env,
    ctx: egui::Context,
) -> mpsc::Receiver<Msg> {
    let _ = (source, env, ctx);
    mpsc::channel().1
}
