//! The sweep's probes of one live node: its session, its transcript, its
//! outputs, read for [`super::assess::assess_node`].

use std::path::{Path, PathBuf};

use pdo_harness::adapters::background_work_reader::BackgroundWorkReader;
use pdo_runner::application::sessions::Sessions;

use super::death_probe::gather_session_death_diagnostics;
use super::detector::{
    read_transcript_tail, validate_outputs, NodeProbes, SessionDeathDiagnostics, TranscriptTail,
};
use crate::domain::attempt::session_resumed_at;
use crate::domain::event::Event;

/// Sweep-time [`NodeProbes`] adapter: binds one running node's session (the Runner's)
/// and filesystem context so [`super::assess::assess_node`] can run the whole
/// detection pipeline with real I/O injected. Every method MUST stay a
/// side-effect-free read; the sweep performs the reap/spawn side effects itself.
pub(super) struct SweepNodeProbes<'a> {
    pub(super) sessions: &'a dyn Sessions,
    pub(super) session_name: &'a str,
    pub(super) working_dir: &'a Path,
    /// The transcript store root: the sandboxed Run's staged home while it is live,
    /// the host root otherwise. The encoded cwd segment is still derived from
    /// `working_dir`, the single source of truth, never re-encoded here.
    pub(super) projects_root: &'a Path,
    /// The agent session id this iteration was launched with, from its latest
    /// `NodeStarted` payload. `Some` ⇒ resolve the transcript by identity; `None`
    /// (a legacy row, a script node) ⇒ the newest-mtime fallback.
    pub(super) session_id: Option<&'a str>,
    /// The node's frozen-at-spawn harness. Transcript resolution dispatches on it,
    /// so this adapter never applies claude's resolution to a foreign harness.
    pub(super) harness: &'a str,
    pub(super) pipeline_path: &'a Path,
    pub(super) artifacts_dir: &'a Path,
    pub(super) run_id: &'a str,
    pub(super) node_id: &'a str,
    pub(super) iter: i64,
    /// The Run's journal, for when the session was last resumed.
    pub(super) events: &'a [Event],
    pub(super) running: &'a [(String, i64)],
}

impl SweepNodeProbes<'_> {
    /// The node's transcript. Dispatched to the resolved harness's own
    /// implementation: a data-declared harness resolves `None` and nothing is
    /// read.
    fn transcript(&self) -> Option<PathBuf> {
        pdo_harness::adapters::transcripts::resolve_transcript(
            self.harness,
            self.projects_root,
            self.working_dir,
            self.session_id,
        )
    }
}

impl NodeProbes for SweepNodeProbes<'_> {
    fn session_alive(&self) -> bool {
        !self.sessions.session_dead(self.session_name)
    }

    fn transcript_tail(&self) -> Option<TranscriptTail> {
        self.transcript().as_deref().and_then(read_transcript_tail)
    }

    fn background_work_open(&self) -> Option<bool> {
        let Some(path) = self.transcript() else {
            return Some(false);
        };
        let resumed_at = session_resumed_at(self.events, self.node_id, self.iter);
        BackgroundWorkReader::shared()
            .open(self.harness, &path, resumed_at)
            .ok()
    }

    fn outputs_valid(&self) -> bool {
        validate_outputs(
            self.pipeline_path,
            self.node_id,
            self.iter,
            self.artifacts_dir,
        )
    }

    fn capture_pane(&self) -> Option<String> {
        self.sessions.capture(self.session_name)
    }

    fn session_closed_at(&self) -> Option<std::time::SystemTime> {
        self.sessions.session_closed_at(self.session_name)
    }

    fn session_death_diagnostics(&self) -> SessionDeathDiagnostics {
        gather_session_death_diagnostics(
            self.sessions,
            self.run_id,
            self.node_id,
            self.iter,
            self.running,
        )
    }
}
