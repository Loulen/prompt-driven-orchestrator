//! What the Runner tells of its sessions: the heartbeat with their probes,
//! the death of a session that runs a Tentative (`SessionEnded`, with its
//! exit status and last lines), and the harness an agent needs, checked on
//! the Runner's own `PATH` (CORE-399).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use pdo_harness::registry::HarnessDescriptor;
use pdo_session::application::ports::PaneExit;
use tracing::info;

use super::RunnerSide;
use crate::application::LaunchError;
use crate::domain::contract::{
    AttemptKey, HostDiagnostics, Iterations, RunnerEvent, SessionProbe, HOST_DIAGNOSTICS_REVISION,
};
use crate::domain::guarantees::to_epoch_ms;
use crate::domain::session_end::session_end_reason;

/// How long a dead pane whose exit status tmux does not know yet is kept for
/// it to come.
const STATUS_GRACE: Duration = Duration::from_secs(3);

/// How long a dead pane waits for the beat that reads it: tmux's default, or
/// twelve beats when they are slower.
pub(super) fn dead_pane_grace(heartbeat: Duration) -> Duration {
    pdo_session::adapters::tmux::DEAD_PANE_GRACE.max(heartbeat * 12)
}

impl RunnerSide {
    /// The heartbeat and the probes of every session launched here. A
    /// session found dead is closed (its pane read first, when tmux kept it)
    /// and, when it carried a Tentative, its death is told with a reliable
    /// `SessionEnded` before its probe: the decision side interrupts the node with
    /// its exit status and its last lines.
    pub(super) fn beat(&self) {
        // The launch each session came from when this beat looked, and the
        // Tentative it ran: a session the daemon killed, or launched again
        // under the same name, meanwhile is neither told dead nor dropped
        // from the probes.
        let seen = self
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .seen();
        let sessions: Vec<String> = seen.keys().cloned().collect();
        let tracked: HashMap<String, AttemptKey> = self
            .tentatives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        // The diagnostics of this machine, read once per beat, for a daemon
        // that reads them (revision 6).
        let host = (self.link.revision() >= HOST_DIAGNOSTICS_REVISION)
            .then(|| crate::adapters::host_diagnostics::of_this_machine(self.tmux.server_alive()));
        let mut ended: Vec<(String, Option<PaneExit>, Option<String>)> = Vec::new();
        for session in &sessions {
            if let Some(exit) = self.pane_exit(session) {
                let pane = self.tmux.capture(session);
                // Launched again since: the dead pane was the earlier one's.
                if self.launched_since(session, &seen) {
                    continue;
                }
                self.tmux.kill(session);
                ended.push((session.clone(), Some(exit), pane));
            }
        }
        // A session whose status is not known yet keeps its pane until the
        // next beat: it is no death yet, and its probe says it lives.
        let probes: Vec<SessionProbe> = sessions
            .iter()
            .map(|session| SessionProbe {
                session: session.clone(),
                alive: self.tmux.session_exists(session),
                last_output_ms: self.tmux.last_output_at(session).map(to_epoch_ms),
                closed_ms: self.tmux.session_closed_at(session).map(to_epoch_ms),
            })
            .collect();
        let dead: Vec<String> = probes
            .iter()
            .filter(|p| !p.alive)
            .map(|p| p.session.clone())
            .collect();
        for session in &dead {
            if !ended.iter().any(|(s, _, _)| s == session) {
                ended.push((session.clone(), None, None));
            }
        }
        for (session, exit, pane) in ended {
            self.report_end(&session, (exit, pane), &tracked, &seen, &host);
        }
        self.embedded.emit(RunnerEvent::Heartbeat);
        self.report_sessions(probes, dead, &seen, host);
        if let Some(disk) = self.disk_report() {
            self.embedded.emit(disk);
        }
    }

    /// Tell the end of `session`, which a beat that looked when the sessions
    /// were `seen` found dead, `tracked` saying the Tentative each ran. Not
    /// that of one launched again since: the death is the earlier session's,
    /// even when both run the same Tentative (a Reprise on the Runner it had
    /// left). Sent with the sessions held, as [`Self::report_sessions`].
    fn report_end(
        &self,
        session: &str,
        (exit, pane): (Option<PaneExit>, Option<String>),
        tracked: &HashMap<String, AttemptKey>,
        seen: &HashMap<String, u64>,
        host: &Option<HostDiagnostics>,
    ) {
        let sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if sessions.launched_since(session, seen) {
            return;
        }
        let key = tracked.get(session).and_then(|seen| {
            let mut tentatives = self.tentatives.lock().unwrap_or_else(|e| e.into_inner());
            (tentatives.get(session) == Some(seen))
                .then(|| tentatives.remove(session))
                .flatten()
        });
        let Some(key) = key else { return };
        let reason = session_end_reason(session, &self.options.name, exit, pane.as_deref());
        info!("{key}: {reason}");
        self.embedded.emit(RunnerEvent::SessionEnded {
            key,
            reason,
            host: host.clone(),
        });
    }

    /// Whether `session` was launched again since the sessions were `seen`.
    fn launched_since(&self, session: &str, seen: &HashMap<String, u64>) -> bool {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .launched_since(session, seen)
    }

    /// Send the `probes` of a beat that looked when the sessions were `seen`.
    /// Those it found `dead` are told so once, then no longer probed; one
    /// launched again since is left out of the report and stays probed: the
    /// death is the earlier session's. Sent with the sessions held: a launch
    /// is answered after it is counted, so the daemon never reads a death
    /// behind the answer to a launch this report did not know of.
    fn report_sessions(
        &self,
        mut probes: Vec<SessionProbe>,
        dead: Vec<String>,
        seen: &HashMap<String, u64>,
        host: Option<HostDiagnostics>,
    ) {
        let mut pending = self.exits_pending.lock().unwrap_or_else(|e| e.into_inner());
        let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        probes.retain(|p| p.alive || !sessions.launched_since(&p.session, seen));
        self.embedded.emit(RunnerEvent::SessionsProbe {
            sessions: probes,
            host,
        });
        for session in dead {
            pending.remove(&session);
            if !sessions.launched_since(&session, seen) {
                sessions.remove(&session);
            }
        }
    }

    /// How `session`'s process ended, if its pane is dead and its status
    /// known. tmux may mark the pane dead (its terminal closed) before it
    /// reaps the process and learns its status: an unknown status is waited
    /// for over the next beats, up to [`STATUS_GRACE`], then told unknown.
    fn pane_exit(&self, session: &str) -> Option<PaneExit> {
        let exit = self.tmux.pane_exit(session)?;
        let mut pending = self.exits_pending.lock().unwrap_or_else(|e| e.into_inner());
        if exit == PaneExit::Unknown {
            let since = *pending
                .entry(session.to_string())
                .or_insert_with(Instant::now);
            if since.elapsed() < STATUS_GRACE {
                return None;
            }
        }
        pending.remove(session);
        Some(exit)
    }

    /// `session` runs Tentative `key`: its death is a `SessionEnded`.
    pub(crate) fn track(&self, session: &str, key: &AttemptKey) {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .launched(session);
        self.tentatives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(session.to_string(), key.clone());
    }

    /// The end of `session` is no longer a death: the daemon ends it, or its
    /// Tentative asked to complete.
    pub(crate) fn untrack(&self, session: &str) {
        self.tentatives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(session);
    }

    /// [`Self::untrack`] the sessions of the Tentatives `key` supersedes
    /// ([`AttemptKey::supersedes_key`]): its launch stops them. Which Tentatives
    /// they ran.
    pub(crate) fn untrack_superseded(
        &self,
        key: &AttemptKey,
        iterations: Iterations,
    ) -> Vec<AttemptKey> {
        let mut tentatives = self.tentatives.lock().unwrap_or_else(|e| e.into_inner());
        let superseded: Vec<(String, AttemptKey)> = tentatives
            .iter()
            .filter(|(_, k)| key.supersedes_key(k, iterations))
            .map(|(s, k)| (s.clone(), k.clone()))
            .collect();
        for (session, _) in &superseded {
            tentatives.remove(session);
        }
        superseded.into_iter().map(|(_, k)| k).collect()
    }

    /// [`Self::untrack`] the sessions of Tentative `key`: which they were.
    pub(crate) fn untrack_key(&self, key: &AttemptKey) -> Vec<String> {
        let mut tentatives = self.tentatives.lock().unwrap_or_else(|e| e.into_inner());
        let sessions: Vec<String> = tentatives
            .iter()
            .filter(|(_, k)| *k == key)
            .map(|(s, _)| s.clone())
            .collect();
        for session in &sessions {
            tentatives.remove(session);
        }
        sessions
    }
}

/// Why an agent on `harness` cannot start, nor be resumed, on this Runner: the
/// harness's binary is not on the Runner's `PATH` (the one a session runs
/// with). `None` for a sandboxed agent, which runs in its image, whose binaries
/// the host's PATH says nothing of (the daemon checks the image), or when a
/// test seam replaces the harness tail.
pub(super) fn harness_missing(
    side: &RunnerSide,
    harness: &HarnessDescriptor,
    sandboxed: bool,
) -> Option<LaunchError> {
    if sandboxed {
        return None;
    }
    if side.options.tmux_cmd_override.is_some()
        || pdo_harness::adapters::binary_path::binary_available(&harness.binary)
    {
        return None;
    }
    let reason = crate::domain::harness_missing::harness_missing_reason(
        &harness.name,
        &harness.binary,
        &side.options.name,
        &pdo_harness::adapters::binary_path::harness_probe_path(),
    );
    Some(LaunchError::HarnessMissing { reason })
}

#[cfg(test)]
mod tests;
