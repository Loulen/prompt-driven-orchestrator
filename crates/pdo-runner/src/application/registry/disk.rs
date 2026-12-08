//! The disk of the provided Runners, as the registry answers for it: the
//! purge of a Run's *Caches de build* there and each Runner's last *Santé du
//! disque*.

use super::RunnerRegistry;
use crate::application::{ProvidedDisk, RunnerPurge};

impl RunnerRegistry {
    /// Purge the *Caches de build* of a Run on its provided Runner (the
    /// daemon's mirror is the embedded Runner's to purge); `None` for a Run on
    /// the embedded Runner. Blocking: the Runner answers over its link.
    pub fn purge_caches(&self, run_id: &str) -> Option<RunnerPurge> {
        Some(self.provided_for(run_id)?.purge_caches(run_id))
    }

    /// The last *Santé du disque* of every provided Runner this daemon
    /// reached, by name.
    pub fn provided_disks(&self) -> Vec<ProvidedDisk> {
        let mut disks: Vec<ProvidedDisk> = self.every_provided().iter().map(|p| p.disk()).collect();
        disks.sort_by(|a, b| a.runner.cmp(&b.runner));
        disks
    }
}
