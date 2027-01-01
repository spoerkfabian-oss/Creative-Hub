//! Asking for new builds and telling about them.

use super::*;

impl HubApp {
    /// Checks everything again, unless something is being installed.
    pub(super) fn refresh(&mut self) {
        if self.job.is_some() {
            return;
        }
        for card in self.cards.iter_mut().chain(&mut self.own) {
            card.installed = None;
            card.latest = None;
            card.message = None;
            card.asking = None;
        }
        self.notice = None;
        self.unanswered += self.services.computer.checked().count();
        refresh(
            self.services.source.clone(),
            self.services.computer.clone(),
            self.reply.clone(),
        );
    }

    /// Tells the user on the desktop about new builds, once all answers are there and unless
    /// the user has the window in front.
    pub(super) fn tell_news(&mut self, ctx: &egui::Context) {
        if self.unanswered > 0 {
            return;
        }
        let env = &self.services.computer.env;
        let mut news = Vec::new();
        let mut builds = Vec::new();
        for card in self.cards.iter().chain(&self.own) {
            let id = card.info.id;
            let Some(build) = card.new_build(env) else {
                continue;
            };
            // What is updated without a click needs no message, unless that did not work.
            let by_itself =
                card.auto && card.in_update_all(env) && self.tried.get(&id) != Some(&build);
            let running = self.job.as_ref().is_some_and(|(job, _)| *job == id);
            let waiting = self.batch.as_ref().is_some_and(|b| b.waiting.contains(&id));
            if by_itself || running || waiting {
                continue;
            }
            if self.known.insert(id, build) != Some(build) {
                news.push(format!("{} build {build}", card.info.name));
                builds.push((id, build));
            }
        }
        if !builds.is_empty() {
            save_told(self.services.computer.clone(), builds);
        }
        let seen = |i: &egui::InputState| i.raw.focused && i.raw.viewport().minimized != Some(true);
        let in_front = !self.hidden && ctx.input(seen);
        if news.is_empty() || in_front || !self.prefs().messages {
            return;
        }
        let attention = egui::UserAttentionType::Informational;
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(attention));
        let title = format!("New: {}", news.join(", "));
        tell(
            self.services.installer.clone(),
            tr(&title),
            tr(OPEN_THE_HUB),
        );
    }

    /// When to ask for new releases again, in seconds since `opened` (`None` = never).
    pub(super) fn next_check(&self) -> Option<f64> {
        Some(self.last_check + self.prefs().check.seconds()?)
    }

    /// Asks for new releases if the last time is long ago; `now`: seconds since `opened`.
    pub(super) fn check_again(&mut self, now: f64) {
        if self.next_check().is_some_and(|next| now >= next) {
            self.last_check = now;
            self.unanswered += self.services.computer.checked().count();
            let services = &self.services;
            check_releases(
                services.source.clone(),
                &services.computer,
                self.reply.clone(),
            );
        }
    }
}
