//! Backups and projects as one file.

use super::*;

impl HubApp {
    /// Makes `progress` the running job if nothing else runs. The job counts as the hub's own.
    pub(super) fn start_backup(&mut self, progress: Progress) -> Option<Arc<Progress>> {
        if self.job.is_some() || self.batch.is_some() {
            return None;
        }
        self.notice = None;
        let progress = Arc::new(progress);
        self.job = Some((AppId::Hub, progress.clone()));
        Some(progress)
    }

    /// Packs `project` into a zip file in `folder`.
    pub(super) fn pack_into(&mut self, project: Project, folder: PathBuf) {
        let Some(progress) = self.start_backup(Progress::default()) else {
            self.notice = Some("Please wait until the other work is finished".to_owned());
            return;
        };
        progress.set_saving(true);
        let computer = self.services.computer.clone();
        pack_project(computer, project, folder, progress, self.reply.clone());
    }

    /// Lets the user choose a folder for backups or one more to back up.
    pub(super) fn choose_backup_folder(&mut self, wanted: Wanted) {
        let services = self.services.clone();
        choose_backup_folder(
            services.pick_folder,
            services.computer,
            wanted,
            self.reply.clone(),
        );
    }

    /// Brings back the part of the shown backup with this `folder`, or all parts.
    pub(super) fn bring_back(&mut self, folder: Option<&str>) {
        let Some(OpenBackup {
            file,
            contents: Ok(contents),
        }) = self.open.clone()
        else {
            return;
        };
        let wanted = contents.parts.into_iter();
        let wanted = wanted.filter(|p| folder.is_none_or(|f| p.folder == f));
        let wanted: Vec<_> = wanted.collect();
        if let Some(progress) = self.start_backup(Progress::restoring()) {
            let (services, reply) = (self.services.clone(), self.reply.clone());
            let (installer, computer) = (services.installer, services.computer);
            bring_back(installer, computer, file, wanted, progress, reply);
        }
    }
}
