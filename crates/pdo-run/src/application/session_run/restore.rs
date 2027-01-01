//! The Runs de session a previous daemon left live, once the boot recovery has
//! ended those whose process is gone.

use std::sync::Arc;

use tracing::warn;

use crate::Runs;

impl Runs {
    /// Take back the live sessions with who started them, and terminate those
    /// of an extension this daemon does not have: nothing runs without the
    /// extension that governs it. The Agents de support are the core's own.
    pub async fn restore_sessions(self: &Arc<Self>) {
        let installed = self.extensions().installed();
        for record in self.session_runs.records.all() {
            let Some(run) = record.run.as_ref().filter(|_| record.is_live()) else {
                continue;
            };
            let session = &record.session;
            let target = record.target();
            if target.is_support() || installed.contains(&session.extension) {
                // Set aside, it holds no process to take back.
                if !record.is_set_aside() {
                    let (of, by) = (target.session_ref(), session.started_by.clone());
                    self.sessions().adopt_in(record.id(), of, by);
                }
                continue;
            }
            warn!(
                "run {}: the session of the absent extension `{}` is terminated",
                run.run_id, session.extension
            );
            if let Err(e) = self.terminate_session(&run.run_id, None).await {
                warn!("run {}: its session goes on: {e:?}", run.run_id);
            }
        }
    }
}
