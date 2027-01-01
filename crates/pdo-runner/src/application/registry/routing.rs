//! The core and session operations, routed to the Runner of their Run: a
//! Tentative by its key, a session by its name.

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use super::RunnerRegistry;
use crate::application::sessions::Sessions;
use crate::application::{LaunchError, Runner, Stopping};
use crate::domain::contract::{
    AttemptKey, EventSeq, Hello, HostDiagnostics, LiveAttempt, NodeCommand, ProtocolMismatch,
    ResumeCommand, Sequenced, Welcome,
};
use crate::domain::end_of_run::RunTidy;

impl Runner for RunnerRegistry {
    fn hello(&self, hello: &Hello) -> Result<Welcome, ProtocolMismatch> {
        self.embedded.hello(hello)
    }

    fn ack(&self, seq: EventSeq) {
        self.embedded.ack(seq);
    }

    fn ack_event(&self, event: &Sequenced) {
        match event.event.key() {
            Some(key) => self.of_run(&key.run_id).ack_event(event),
            None => self.embedded.ack_event(event),
        }
    }

    fn resend_unacknowledged(&self) {
        self.embedded.resend_unacknowledged();
        for provided in self.every_provided() {
            provided.resend_unacknowledged();
        }
    }

    fn inventory(&self, candidates: &[(AttemptKey, String)]) -> Vec<LiveAttempt> {
        let mut by_run: HashMap<String, Vec<(AttemptKey, String)>> = HashMap::new();
        for candidate in candidates {
            by_run
                .entry(candidate.0.run_id.clone())
                .or_default()
                .push(candidate.clone());
        }
        let mut live = Vec::new();
        for (run, candidates) in by_run {
            live.extend(self.of_run(&run).inventory(&candidates));
        }
        // In the order asked.
        let order: HashMap<&AttemptKey, usize> = candidates
            .iter()
            .enumerate()
            .map(|(i, (k, _))| (k, i))
            .collect();
        live.sort_by_key(|l| order.get(&l.key).copied().unwrap_or(usize::MAX));
        live
    }

    fn expect_launch(&self, key: &AttemptKey, session: &str) {
        self.of_run(&key.run_id).expect_launch(key, session);
    }

    fn launch_node(&self, command: &NodeCommand) -> Result<Sequenced, LaunchError> {
        self.revived(&command.key.run_id);
        self.of_run(&command.key.run_id).launch_node(command)
    }

    fn launch_infra_session(&self, command: &NodeCommand) -> anyhow::Result<()> {
        self.revived(&command.key.run_id);
        self.of_run(&command.key.run_id)
            .launch_infra_session(command)
    }

    fn resume_node(&self, command: &ResumeCommand) -> Result<(), LaunchError> {
        self.revived(&command.key.run_id);
        self.of_run(&command.key.run_id).resume_node(command)
    }

    fn prompt_as_sent(&self, run_id: &str, prompt: &str) -> String {
        self.of_run(run_id).prompt_as_sent(run_id, prompt)
    }

    fn harness_binary_available(&self, run_id: &str, binary: &str) -> bool {
        self.of_run(run_id).harness_binary_available(run_id, binary)
    }

    fn harness_probe_path(&self) -> String {
        self.embedded.harness_probe_path()
    }

    fn release(&self, key: &AttemptKey) {
        self.of_run(&key.run_id).release(key);
    }

    fn forget_run(&self, run_id: &str) {
        let runner = self.runner_of(run_id);
        self.of_run(run_id).forget_run(run_id);
        self.record(run_id, None);
        self.run_gone(run_id, runner.as_ref());
    }

    fn end_of_run(&self, run_id: &str, run_dir: &Path, tidy: RunTidy, stopping: Stopping) {
        self.tidy_run(run_id, run_dir, tidy, stopping);
    }

    fn unacknowledged(&self) -> Vec<Sequenced> {
        let mut pending = self.embedded.unacknowledged();
        for provided in self.every_provided() {
            pending.extend(provided.unacknowledged());
        }
        pending
    }
}

impl Sessions for RunnerRegistry {
    fn session_alive(&self, session: &str) -> bool {
        self.of_session(session).session_alive(session)
    }

    fn session_dead(&self, session: &str) -> bool {
        self.of_session(session).session_dead(session)
    }

    fn session_in_launch(&self, session: &str) -> bool {
        self.of_session(session).session_in_launch(session)
    }

    fn session_closed_at(&self, session: &str) -> Option<SystemTime> {
        self.of_session(session).session_closed_at(session)
    }

    fn last_output_at(&self, session: &str) -> Option<SystemTime> {
        self.of_session(session).last_output_at(session)
    }

    fn server_alive(&self) -> Option<bool> {
        self.embedded.server_alive()
    }

    fn host_diagnostics(&self, session: &str) -> HostDiagnostics {
        self.of_session(session).host_diagnostics(session)
    }

    fn stop_tentative(&self, key: &AttemptKey, session: &str, sandboxed: bool) -> bool {
        self.of_run(&key.run_id)
            .stop_tentative(key, session, sandboxed)
    }

    fn capture(&self, session: &str) -> Option<String> {
        self.of_session(session).capture(session)
    }

    fn kill_session(&self, session: &str) {
        self.of_session(session).kill_session(session);
    }

    fn kill_node_session(&self, run_id: &str, session: &str, sandboxed: bool) {
        self.of_run(run_id)
            .kill_node_session(run_id, session, sandboxed);
    }

    fn send_message(&self, session: &str, text: &str) {
        self.of_session(session).send_message(session, text);
    }

    fn paste_message(&self, session: &str, text: &str) {
        self.of_session(session).paste_message(session, text);
    }

    fn freeze_pane(&self, run_dir: &Path, run_id: &str, node_id: &str, iter: i64) -> bool {
        self.of_run(run_id)
            .freeze_pane(run_dir, run_id, node_id, iter)
    }

    fn reap_node_session(
        &self,
        run_dir: &Path,
        run_id: &str,
        node_id: &str,
        iter: i64,
        sandboxed: bool,
    ) -> String {
        self.of_run(run_id)
            .reap_node_session(run_dir, run_id, node_id, iter, sandboxed)
    }
}
