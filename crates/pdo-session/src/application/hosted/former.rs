//! The sessions a daemon before the Runs de session held outside any Run
//! (ADR-0092): stopped at the first start that follows. Nothing holds one any
//! more, so what is left of each is an ended record, which a relaunch turns
//! into a Run under the same key.

use pdo_extension_api::EndReason;
use tracing::info;

use super::Hosted;
use crate::domain::names::is_former_hosted_name;

/// Why such a session ended, in its journal.
const STOPPED_BY_THE_UPDATE: &str = "Stopped by the update of PDO";

impl Hosted {
    /// Stop each of them still open: its process, known by its name **and** its
    /// record, is killed (the extensions are told that the session ended, with
    /// who started it), and its record ended: `terminated`, or `exited` when
    /// its process was gone already. The state folders no record names are
    /// removed. Idempotent: once done there is none left, and a second start
    /// changes nothing. Blocking: it asks tmux and the disk.
    pub fn stop_former(&self) {
        let in_tmux = self.tmux.list_pdo_sessions();
        for record in self.registry.all() {
            if record.run.is_some() {
                continue;
            }
            let id = record.id();
            // By its exact name, never by the record alone: a record may not
            // name the session of a Run.
            let running = is_former_hosted_name(id) && in_tmux.contains(id);
            if running {
                self.ledger.adopt(
                    record.target().session_ref(),
                    record.session.started_by.clone(),
                );
                self.tmux.kill(id);
            }
            if !record.is_live() {
                continue;
            }
            let (reason, cause) = match running {
                true => (EndReason::Terminated, Some(STOPPED_BY_THE_UPDATE)),
                false => (EndReason::Exited, None),
            };
            let now = pdo_kernel::clock::now_iso();
            self.registry.update(id, |r| {
                r.end_because(reason, None, cause.map(str::to_string), &now)
            });
            info!("Hosted session {id}, opened by an earlier version, is ended");
        }
        for orphan in self.registry.store().remove_orphans() {
            info!("the state folder {orphan}, which no hosted session has, is removed");
        }
    }

    /// Leave them to the daemon that holds them: this one, nested in a session
    /// of its, stops nothing by itself and does not show the open ones.
    pub fn leave_former(&self) {
        self.registry.drop_live_former();
    }
}
