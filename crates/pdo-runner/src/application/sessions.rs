//! The session operations of a Runner: the liveness probes the decision
//! side's verdicts read, the messages it hands an agent, the reap of a
//! Tentative's session. Sessions are addressed by the name the Commande de
//! nœud gave them.

use std::path::Path;
use std::time::SystemTime;

use crate::domain::contract::{AttemptKey, HostDiagnostics};

/// What the decision side asks about and does to the sessions a Runner runs.
pub trait Sessions: Send + Sync {
    /// Whether the session is alive, as far as the Runner told: also `true`
    /// while its heartbeat is late. `false` is not a death: before the first
    /// report of a Runner just linked, a session it did not declare is not
    /// known to live ([`Self::session_dead`]).
    fn session_alive(&self, session: &str) -> bool;

    /// Whether the session is **known** dead: what a verdict of death reads
    /// (CORE-737). A session its Runner said nothing of yet is not.
    fn session_dead(&self, session: &str) -> bool;

    /// Whether `session` is *en lancement*: its launch reserved or sent, not
    /// answered nor stopped yet. It may not exist yet: a terminal waits for it.
    fn session_in_launch(&self, session: &str) -> bool;

    /// When the session died, if the Runner saw it die.
    fn session_closed_at(&self, session: &str) -> Option<SystemTime>;

    /// When the session last wrote to its terminal.
    fn last_output_at(&self, session: &str) -> Option<SystemTime>;

    /// Whether the Runner's session server is alive at all: `None` when the
    /// probe itself could not run, so absence is never read as a death.
    fn server_alive(&self) -> Option<bool>;

    /// The diagnostics of the machine that hosts `session` (its memory, its
    /// swap, its tmux server), read when the session is found dead. A Runner
    /// that cannot tell them answers none: never another machine's.
    fn host_diagnostics(&self, session: &str) -> HostDiagnostics;

    /// Stop `session` only if it still runs Tentative `key` (and, for a
    /// sandboxed Run, its process in the Run's container): the late launch of
    /// a Tentative no longer current. Whether it was stopped.
    fn stop_tentative(&self, key: &AttemptKey, session: &str, sandboxed: bool) -> bool;

    /// The visible terminal of the session (ANSI escapes kept), `None` when
    /// it is gone.
    fn capture(&self, session: &str) -> Option<String>;

    /// Kill the session. An absent one is not an error.
    fn kill_session(&self, session: &str);

    /// Kill the session and, for a sandboxed Run, its process tree in the
    /// Run's container (a bare kill leaves it alive there).
    fn kill_node_session(&self, run_id: &str, session: &str, sandboxed: bool);

    /// Hand a harness agent a message, as the human would type it.
    fn send_message(&self, session: &str, text: &str);

    /// Hand a message over as one paste, then Enter.
    fn paste_message(&self, session: &str, text: &str);

    /// Freeze a Tentative's terminal to its pane snapshot now; `false` when
    /// the session is already gone.
    fn freeze_pane(&self, run_dir: &Path, run_id: &str, node_id: &str, iter: i64) -> bool;

    /// Freeze then kill a Tentative's session (and its process in the Run's
    /// container when sandboxed). Returns the session's name.
    fn reap_node_session(
        &self,
        run_dir: &Path,
        run_id: &str,
        node_id: &str,
        iter: i64,
        sandboxed: bool,
    ) -> String;
}
