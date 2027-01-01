//! Installing, updating and removing: one app after the other, by click or by itself.

use super::*;

impl HubApp {
    /// Starts the updated hub and leaves the waiting updates to it. The job goes on: nothing
    /// else may start before the new hub does.
    pub(super) fn restart(&mut self) {
        // Nobody can take them out here any more; they come back if the new hub does not start.
        let waiting = self.batch.as_mut().map(|b| std::mem::take(&mut b.waiting));
        self.left = waiting.unwrap_or_default();
        // Updates that wait until their app is closed would be lost with this hub.
        let pending = self.pending.iter();
        let pending = pending.filter(|p| !p.new && p.older.is_none());
        let all = pending.map(|p| p.id).chain(self.left.iter().copied());
        let (services, reply) = (self.services.clone(), self.reply.clone());
        restart_hub(services.installer, services.computer, all.collect(), reply);
    }

    /// Makes room for the next job and starts it if "Update all" runs.
    pub(super) fn job_ended(&mut self, updated: bool) {
        let hub = self.job.take().is_some_and(|(id, _)| id == AppId::Hub);
        if let (true, Some(batch)) = (hub, &mut self.batch) {
            batch.waiting.append(&mut self.left);
        }
        self.notice = None;
        if let Some(batch) = &mut self.batch {
            if updated {
                batch.updated += 1;
            } else {
                batch.failed += 1;
            }
        }
        self.next_in_batch();
    }

    /// Starts the next waiting update; after the last one the window says how it went.
    pub(super) fn next_in_batch(&mut self) {
        while let Some(batch) = &mut self.batch {
            if batch.waiting.is_empty() {
                self.notice = Some(batch.summary());
                self.batch = None;
                return;
            }
            let id = batch.waiting.remove(0);
            self.start_job(id);
            if self.job.is_some() {
                return;
            }
            // Its release is gone since the last check; the card says so.
            if let Some(batch) = &mut self.batch {
                batch.failed += 1;
            }
        }
    }

    /// Updates the hub and every app that has an update, one after the other. The hub comes
    /// first: it starts again and goes on with the others ([`HubApp::go_on_with_left`]).
    pub(super) fn update_all(&mut self) {
        if self.job.is_some() {
            return;
        }
        self.left.clear();
        let env = &self.services.computer.env;
        let updates = self.cards.iter();
        // An app that waits already may wait for an older build.
        let updates = updates.filter(|c| c.closing.is_none() && c.in_update_all(env));
        let hub = self.hub_in_update_all().then_some(AppId::Hub);
        let waiting = hub.into_iter().chain(updates.map(|c| c.info.id)).collect();
        self.start_batch(waiting, false, false);
    }

    /// Whether "Update all" updates the hub too.
    pub(super) fn hub_in_update_all(&self) -> bool {
        let computer = &self.services.computer;
        let own = self.own.as_ref().zip(computer.hub.as_ref());
        own.is_some_and(|(own, hub)| hub_in_update_all(own, hub.build, &computer.env))
    }

    /// Goes on with "Update all" after the hub's own update, once all answers are there.
    pub(super) fn go_on_with_left(&mut self) {
        let busy = self.job.is_some() || self.batch.is_some() || self.closing;
        if self.left.is_empty() || busy || self.unanswered > 0 {
            return;
        }
        let left = std::mem::take(&mut self.left);
        let env = &self.services.computer.env;
        let cards = self.cards.iter().filter(|c| left.contains(&c.info.id));
        let unknown = cards.clone().any(|c| matches!(c.latest, Some(Err(_))));
        let updates = cards.filter(|c| c.closing.is_none() && c.in_update_all(env));
        let waiting = updates.map(|c| c.info.id).collect();
        self.start_batch(waiting, false, false);
        if unknown && self.batch.is_none() {
            self.notice = Some(NOT_ALL.to_owned());
        }
    }

    /// Installs the chosen apps, one after the other.
    pub(super) fn install_chosen(&mut self) {
        if self.job.is_some() {
            return;
        }
        let chosen = self.chosen.take().unwrap_or_default();
        let env = &self.services.computer.env;
        let apps = self.cards.iter().filter(|c| c.can_install(env));
        let apps = apps.map(|c| c.info.id).filter(|id| chosen.contains(id));
        let waiting = apps.collect();
        self.start_batch(waiting, true, false);
    }

    /// Installs the newest releases of the apps `waiting`; `new`: they are not installed yet;
    /// `auto`: nobody clicked.
    pub(super) fn start_batch(&mut self, waiting: Vec<AppId>, new: bool, auto: bool) {
        if waiting.is_empty() {
            return;
        }
        self.notice = None;
        self.batch = Some(Batch {
            waiting,
            new,
            auto,
            ..Batch::default()
        });
        self.next_in_batch();
    }

    /// Whether an automatic update of `id` runs or waits.
    pub(super) fn updates_by_itself(&self, id: AppId) -> bool {
        let started = self.installing.iter().chain(&self.pending);
        let batch = self.batch.as_ref();
        started.into_iter().any(|p| p.id == id && p.auto)
            || batch.is_some_and(|b| b.auto && b.waiting.contains(&id))
    }

    /// Stops the download of `id`, or takes it out of the waiting updates.
    pub(super) fn cancel(&mut self, id: AppId) {
        match &self.job {
            Some((running, progress)) if *running == id => progress.cancel(),
            _ => {
                if let Some(batch) = &mut self.batch {
                    batch.waiting.retain(|w| *w != id);
                }
                self.forget_pending(id);
            }
        }
    }

    /// Starts the updates for which the user wants no click, each build once: whoever cancels
    /// one is not asked again and again.
    pub(super) fn update_by_itself(&mut self) {
        if self.job.is_some() || self.batch.is_some() || self.closing || self.unanswered > 0 {
            return;
        }
        let env = &self.services.computer.env;
        let mut waiting = Vec::new();
        for card in self.cards.iter().filter(|c| c.auto && c.in_update_all(env)) {
            let (id, build) = (card.info.id, card.new_build(env));
            let free = card.asking.is_none() && card.closing.is_none();
            if let (Some(build), true) = (build, free) {
                if self.tried.insert(id, build) != Some(build) {
                    waiting.push(id);
                }
            }
        }
        self.start_batch(waiting, false, true);
    }

    /// Asks once for the builds between the installed and the newest one, to show what is new
    /// in them too.
    pub(super) fn ask_for_missed(&mut self) {
        let env = &self.services.computer.env;
        for card in self.cards.iter().chain(&self.own) {
            let (Some(newest), Some(Installed::Installed { build, .. })) =
                (card.new_build(env), &card.installed)
            else {
                continue;
            };
            let id = card.info.id;
            let missed = build.is_some_and(|b| b + 1 < newest);
            if missed && self.listed.insert(id, newest) != Some(newest) {
                let source = self.services.source.clone();
                list_builds(source, card.info, self.reply.clone());
            }
        }
    }

    /// Looks now and then whether the apps that installs wait for are closed.
    pub(super) fn look_for_closed(&mut self, now: f64) {
        if self.pending.is_empty() || self.job.is_some() {
            return;
        }
        if now >= self.next_look {
            self.next_look = now + CLOSED_INTERVAL;
            for card in &self.cards {
                if self.pending.iter().any(|p| p.id == card.info.id) {
                    let services = self.services.clone();
                    let (installer, computer) = (services.installer, services.computer);
                    look_closed(installer, computer, card.info, self.reply.clone());
                }
            }
        }
        let wait = Duration::from_secs_f64((self.next_look - now).max(0.0));
        self.reply.ctx.request_repaint_after(wait);
    }

    /// Goes on with the install of `id` that waited until the app was closed, if it still makes
    /// sense.
    pub(super) fn go_on(&mut self, id: AppId) {
        let Some(at) = self.pending.iter().position(|p| p.id == id) else {
            return;
        };
        let (new, older) = (self.pending[at].new, self.pending[at].older.clone());
        let env = self.services.computer.env.clone();
        let Some(card) = self.card(id) else {
            return;
        };
        // Only the user answers the card's question, and without a release nothing is known.
        if card.asking.is_some() || !matches!(card.latest, Some(Ok(_))) {
            return;
        }
        let wanted = match (new, &older) {
            (true, _) => card.can_install(&env),
            (false, Some(_)) => card.can_go_back(),
            (false, None) => card.can_update(&env),
        };
        if !wanted {
            // Removed or updated in another way meanwhile.
            self.forget_pending(id);
            return;
        }
        match older {
            Some((release, skip)) => self.start_install(id, release, Some(skip)),
            None => self.start_job(id),
        }
    }

    /// Lets the install of `id` wait no longer.
    pub(super) fn forget_pending(&mut self, id: AppId) {
        self.pending.retain(|p| p.id != id);
        if let Some(card) = self.card(id) {
            card.closing = None;
        }
    }

    /// Installs or updates `id` in the background, unless a job runs already. A folder the user
    /// had to be asked for counts as allowed only if the card asked.
    pub(super) fn start_job(&mut self, id: AppId) {
        if let Some(Ok(release)) = self.card(id).and_then(|c| c.latest.clone()) {
            self.start_install(id, release, None);
        }
    }

    /// Installs the older `build` of `id`, and remembers that the newest one is not wanted.
    pub(super) fn go_back(&mut self, id: AppId, build: u64) {
        let env = self.services.computer.env.clone();
        let Some(card) = self.card(id).filter(|c| c.can_go_back()) else {
            return;
        };
        let older = card.older_builds(&env);
        let chosen = older.into_iter().find(|r| r.version.build == Some(build));
        let newest = card.builds.iter().flatten().filter_map(|r| r.version.build);
        if let (Some(release), skip) = (chosen.cloned(), newest.max()) {
            self.start_install(id, release, skip);
        }
    }

    /// Installs `release` of `id` unless a job runs already; `skip`: the build the user does not
    /// want.
    pub(super) fn start_install(&mut self, id: AppId, release: Release, skip: Option<u64>) {
        if self.job.is_some() {
            return;
        }
        // An automatic update that waited stays one.
        let auto = self.batch.as_ref().is_some_and(|b| b.auto)
            || self.pending.iter().any(|p| p.id == id && p.auto);
        self.forget_pending(id);
        if let (None, Some(build)) = (skip, release.version.build) {
            self.tried.insert(id, build);
        }
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let Some(card) = self.card(id) else {
            return;
        };
        card.message = None;
        let asked = std::mem::take(&mut card.asking);
        let agreed = card
            .folder_to_ask_for()
            .filter(|_| asked == Some(Question::Replace));
        let agreed = agreed.map(Path::to_path_buf);
        let info = card.info;
        let new = card.installed == Some(Installed::NotInstalled);
        let progress = Arc::new(Progress::default());
        self.job = Some((id, progress.clone()));
        let older = skip.map(|build| (release.clone(), build));
        self.installing = Some(Pending {
            id,
            new,
            older,
            auto,
        });
        let (installer, computer) = (services.installer, services.computer);
        if id == AppId::Hub {
            update_hub(installer, computer, release, progress, reply);
        } else {
            let decision = Decision { agreed, skip };
            install(
                installer, computer, info, release, progress, decision, reply,
            );
        }
    }

    /// Removes `id` in the background if its card asked for it, unless a job runs already.
    pub(super) fn start_removal(&mut self, id: AppId) {
        let (services, reply) = (self.services.clone(), self.reply.clone());
        let busy = self.job.is_some();
        let Some(card) = self.card(id).filter(|c| !busy && c.can_remove()) else {
            return;
        };
        if card.asking.take() != Some(Question::Remove) {
            return;
        }
        card.message = None;
        let info = card.info;
        self.forget_pending(id);
        self.job = Some((id, Arc::new(Progress::removal())));
        remove(services.installer, services.computer, info, reply);
    }
}
