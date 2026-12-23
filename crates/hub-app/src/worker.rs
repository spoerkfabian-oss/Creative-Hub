//! Background checks: local status and newest release of every app, off the UI thread.

use std::sync::{mpsc, Arc};

use hub_core::catalog::{catalog, AppId};
use hub_core::install::{detect, Env, Installed};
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
    let (tx, rx) = mpsc::channel();
    for app in catalog() {
        let (source, env, ctx, tx) = (source.clone(), env.clone(), ctx.clone(), tx.clone());
        std::thread::spawn(move || {
            // A closed window drops the receiver; the results are then simply not needed.
            let _ = tx.send(Msg::Local(app.id, detect(app, &env, None)));
            ctx.request_repaint();
            let _ = tx.send(Msg::Latest(app.id, source.latest(app.repo)));
            ctx.request_repaint();
        });
    }
    rx
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::view::tests::{env, release};

    /// Answers every repository with the same release and notes which were asked.
    #[derive(Default)]
    struct Recorder {
        asked: Mutex<Vec<String>>,
    }

    impl ReleaseSource for Recorder {
        fn latest(&self, repo: &str) -> Result<Release, FetchError> {
            if let Ok(mut asked) = self.asked.lock() {
                asked.push(repo.to_owned());
            }
            Ok(release(Some(7), None))
        }
    }

    #[test]
    fn every_app_reports_local_then_latest() {
        let source = Arc::new(Recorder::default());
        let rx = refresh(source.clone(), env(), egui::Context::default());
        // Every sender is gone once the threads finish, so this ends without a timeout.
        let msgs: Vec<Msg> = rx.iter().collect();
        assert_eq!(catalog().len(), 5);
        assert_eq!(msgs.len(), 10);
        for app in catalog() {
            let local = msgs
                .iter()
                .position(|m| matches!(m, Msg::Local(id, _) if *id == app.id));
            let latest = msgs
                .iter()
                .position(|m| matches!(m, Msg::Latest(id, Ok(_)) if *id == app.id));
            assert!(local.is_some() && local < latest, "{:?}", app.id);
        }
        let mut asked = source.asked.lock().unwrap().clone();
        asked.sort();
        let mut repos: Vec<String> = catalog().iter().map(|a| a.repo.to_owned()).collect();
        repos.sort();
        assert_eq!(asked, repos);
    }
}
