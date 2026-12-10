//! The embedded Runner's sessions: tmux on the daemon's private socket.

use std::path::Path;
use std::time::SystemTime;

use tracing::info;

use super::EmbeddedRunner;
use crate::application::sessions::Sessions;
use crate::domain::contract::{AttemptKey, HostDiagnostics};

impl Sessions for EmbeddedRunner {
    fn session_alive(&self, session: &str) -> bool {
        self.tmux.session_exists(session)
    }

    fn session_closed_at(&self, session: &str) -> Option<SystemTime> {
        self.tmux.session_closed_at(session)
    }

    fn last_output_at(&self, session: &str) -> Option<SystemTime> {
        self.tmux.last_output_at(session)
    }

    fn server_alive(&self) -> Option<bool> {
        self.tmux.server_alive()
    }

    fn host_diagnostics(&self, _session: &str) -> HostDiagnostics {
        crate::adapters::host_diagnostics::of_this_machine(self.tmux.server_alive())
    }

    fn stop_tentative(&self, key: &AttemptKey, session: &str, sandboxed: bool) -> bool {
        if !self.runs_declared(session, Some(key.attempt)) {
            return false;
        }
        self.kill_node_session(&key.run_id, session, sandboxed);
        info!("{key}: its session {session} stopped, its Tentative no longer current");
        true
    }

    fn capture(&self, session: &str) -> Option<String> {
        self.tmux.capture(session)
    }

    fn kill_session(&self, session: &str) {
        self.tmux.kill(session);
    }

    fn kill_node_session(&self, run_id: &str, session: &str, sandboxed: bool) {
        self.tmux.kill(session);
        self.kill_in_container(run_id, session, sandboxed);
    }

    fn send_message(&self, session: &str, text: &str) {
        pdo_session::application::messages::send_message(self.tmux.as_ref(), session, text);
    }

    fn paste_message(&self, session: &str, text: &str) {
        pdo_session::application::messages::paste_message(self.tmux.as_ref(), session, text);
    }

    fn freeze_pane(&self, run_dir: &Path, run_id: &str, node_id: &str, iter: i64) -> bool {
        pdo_session::application::reap::snapshot_pane(
            self.tmux.as_ref(),
            run_dir,
            run_id,
            node_id,
            iter,
        )
    }

    fn reap_node_session(
        &self,
        run_dir: &Path,
        run_id: &str,
        node_id: &str,
        iter: i64,
        sandboxed: bool,
    ) -> String {
        let session = pdo_session::application::reap::snapshot_and_kill(
            self.tmux.as_ref(),
            run_dir,
            run_id,
            node_id,
            iter,
        );
        self.kill_in_container(run_id, &session, sandboxed);
        self.launches().release_iteration(run_id, node_id, iter);
        info!("Reaped tmux session {session} on terminal transition");
        session
    }
}

impl EmbeddedRunner {
    /// Killing the tmux-side `docker exec` client leaves the container process
    /// (reparented onto PID 1) alive, so double it with a targeted in-container
    /// kill that scans `/proc` for this session's marker. No-op for `off`.
    fn kill_in_container(&self, run_id: &str, session: &str, sandboxed: bool) {
        pdo_sandbox::adapters::local_runtime(Some(self.docker_bin())).kill_session_best_effort(
            sandboxed,
            run_id,
            session,
            pdo_sandbox::adapters::host::host_uid(),
            pdo_sandbox::adapters::host::host_gid(),
        );
    }
}
