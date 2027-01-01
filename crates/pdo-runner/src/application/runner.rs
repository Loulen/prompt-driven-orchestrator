//! The runner port: what the decision side of a Run asks a Runner.

use crate::domain::contract::{
    AttemptKey, EventSeq, Hello, LiveAttempt, NodeCommand, ProtocolMismatch, ResumeCommand,
    Sequenced, Welcome,
};
use crate::domain::end_of_run::RunTidy;

use super::launch_gate::Stopping;
use super::reads::Reads;
use super::sandboxes::Sandboxes;
use super::secrets::Secrets;
use super::sessions::Sessions;
use super::workspaces::Workspaces;

/// The Runner did not answer: its link is closed or cannot be opened, or it
/// stayed silent. Nothing says what it did of the command, and it is no
/// refusal of that Runner: its provider may be about to declare it lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerUnreachable(pub String);

impl RunnerUnreachable {
    /// Whether `error` comes from a Runner that did not answer.
    pub fn is_behind(error: &anyhow::Error) -> bool {
        error.chain().any(|cause| cause.is::<Self>())
    }
}

impl std::fmt::Display for RunnerUnreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for RunnerUnreachable {}

/// Why a launch, or a resume, launched nothing.
#[derive(Debug)]
pub enum LaunchError {
    /// The Tentative is already launched (or its session already runs): the
    /// caller is the benign loser of a duplicate, never a failure.
    AlreadyLaunched { reason: String },
    /// The harness of the agent is not on the Runner: nothing runs, and the
    /// fix is the Runner's (install it), not a retry.
    HarnessMissing { reason: String },
    /// The launch failed; nothing runs.
    Failed(anyhow::Error),
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LaunchError::AlreadyLaunched { reason } | LaunchError::HarnessMissing { reason } => {
                write!(f, "{reason}")
            }
            LaunchError::Failed(e) => write!(f, "{e:#}"),
        }
    }
}

/// A Runner, as the decision side sees it. The embedded Runner implements it
/// inside the daemon; every operation is blocking unless it returns a future.
pub trait Runner: Sessions + Workspaces + Secrets + Sandboxes + Reads + Send + Sync {
    /// Open the link: the version both sides speak, or why there is none.
    fn hello(&self, hello: &Hello) -> Result<Welcome, ProtocolMismatch>;

    /// The decision side applied event `seq`: never send it again.
    fn ack(&self, seq: EventSeq);

    /// The decision side applied `event`: never send it again. A Runner that
    /// routes to several (one per Run) acknowledges it on the Runner that sent
    /// it; any other acknowledges its number.
    fn ack_event(&self, event: &Sequenced) {
        self.ack(event.seq);
    }

    /// Send every reliable event not yet acknowledged again.
    fn resend_unacknowledged(&self);

    /// Which of `candidates` (a Tentative and its session) are alive: the
    /// inventory the decision side reconciles at boot.
    fn inventory(&self, candidates: &[(AttemptKey, String)]) -> Vec<LiveAttempt>;

    /// Launch one Tentative and answer with its `NodeLaunched` (reliable: the
    /// decision side acknowledges it). A second launch of the same
    /// [`AttemptKey`] is [`LaunchError::AlreadyLaunched`] and launches nothing.
    fn launch_node(&self, command: &NodeCommand) -> Result<Sequenced, LaunchError>;

    /// Launch a Run's infra session (its Pipeline Manager): no Tentative, so
    /// no launch guard beyond the session's own name.
    fn launch_infra_session(&self, command: &NodeCommand) -> anyhow::Result<()>;

    /// Re-enter a Tentative's session on its pinned conversation. Keeps the
    /// attempt. [`LaunchError::HarnessMissing`] as at a launch.
    fn resume_node(&self, command: &ResumeCommand) -> Result<(), LaunchError>;

    /// The launch (or the resume) of Tentative `key`, in session `session`,
    /// is about to be reserved (its `NodeStarted`) then sent: the session is
    /// *en lancement* from now, alive for the sweep until the launch answers,
    /// the daemon stops it, or its bound passes. Every Runner marks it: even a
    /// launch on the daemon's machine takes the time tmux needs to create the
    /// session (CORE-679). Nothing by default, for a double.
    fn expect_launch(&self, _key: &AttemptKey, _session: &str) {}

    /// `prompt` as the session of a Run reads it: a Runner that does not share
    /// the daemon's disk names its own paths there. What the journal records
    /// of a launch (its preview), so it shows what the agent received.
    fn prompt_as_sent(&self, _run_id: &str, prompt: &str) -> String {
        prompt.to_string()
    }

    /// Whether a harness's binary is on the interactive `PATH` of the host
    /// that runs `run_id` (always `true` under the per-daemon test seam that
    /// replaces the harness tail). A Runner that is not the daemon's host
    /// answers `true` and checks it at the launch or the resume
    /// ([`LaunchError::HarnessMissing`]).
    fn harness_binary_available(&self, run_id: &str, binary: &str) -> bool;

    /// The `PATH` the harness binary probe reads, for a message.
    fn harness_probe_path(&self) -> String;

    /// Release a Tentative the decision side settled: a later launch of the
    /// same key is a new launch (a retry of a launch that failed).
    fn release(&self, key: &AttemptKey);

    /// Forget a Run (archived or forgotten): its Tentatives never come back.
    fn forget_run(&self, run_id: &str);

    /// The *Ménage de fin de Run* of `run_id` (ADR-0136), whose run
    /// directory on the daemon's disk is `run_dir`: what the Runner stops of
    /// a Run that ended ([`RunTidy::Ended`]) or is archived
    /// ([`RunTidy::Gone`]). Blocking: a process has
    /// [`TERM_GRACE`](crate::domain::end_of_run::TERM_GRACE) to end on
    /// `SIGTERM`. `stopping` holds back the launches of the Run until all that
    /// stops is chosen and signalled. Nothing by default.
    fn end_of_run(
        &self,
        _run_id: &str,
        _run_dir: &std::path::Path,
        _tidy: RunTidy,
        _stopping: Stopping,
    ) {
    }

    /// The events not yet acknowledged, for a test or a diagnostic.
    fn unacknowledged(&self) -> Vec<Sequenced>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn a_runner_that_did_not_answer_is_told_from_one_that_refused() {
        let silent = anyhow::Error::new(RunnerUnreachable("the link closed".into()));
        assert!(RunnerUnreachable::is_behind(&silent));
        let told = Err::<(), _>(silent)
            .context("while it launched")
            .unwrap_err();
        assert!(RunnerUnreachable::is_behind(&told));
        assert_eq!(format!("{told:#}"), "while it launched: the link closed");
        assert!(!RunnerUnreachable::is_behind(&anyhow::anyhow!(
            "the link closed"
        )));
    }

    #[test]
    fn a_failed_launch_shows_its_whole_cause() {
        let failed = anyhow::anyhow!("no space left on device").context("seed batch 1/1");
        assert_eq!(
            LaunchError::Failed(failed).to_string(),
            "seed batch 1/1: no space left on device"
        );
    }
}
