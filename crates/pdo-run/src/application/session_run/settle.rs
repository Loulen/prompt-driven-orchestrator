//! The end of a Run de session: its agent gone, there is nothing left to wait
//! for, so its Run ends `halted`, saying why. A lost Runner is the exception:
//! the session may come back with it, so its Run stays as it is.

use tracing::warn;

use crate::application::events::{append_event, reload_run_state};
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::application::scheduler::stall::{max_event_age_secs, StallPass};
use crate::domain::event::Event;
use crate::domain::projection::parse_reason_code;
use crate::domain::run_stall::is_past_spawn_grace;
use crate::domain::runner_loss::{RUNNER_LOST, RUNNER_UNREACHABLE};
use crate::domain::session_run::halted_by;
use crate::domain::state::{NodeStatus, RunState, RunStatus};
use crate::Runs;

/// Why a Run de session whose agent never started ends.
const NEVER_STARTED: &str = "its session was never started";

/// Why the agent of the session of `run` is gone for good, when it is.
fn gone(run: &RunState) -> Option<String> {
    let node = run.nodes.get(pdo_session::domain::names::HOSTED_NODE)?;
    let over = matches!(
        node.status,
        NodeStatus::Interrupted | NodeStatus::Failed | NodeStatus::Stopped
    );
    if !over {
        return None;
    }
    let reason = node.failure_reason.clone().unwrap_or_default();
    match parse_reason_code(&reason).as_deref() {
        Some(RUNNER_LOST | RUNNER_UNREACHABLE) => None,
        _ if reason.is_empty() => Some("its session ended".into()),
        _ => Some(reason),
    }
}

impl Runs {
    /// End the Run de session `run_id` if its agent is gone.
    pub(crate) async fn settle_session(&self, run_id: &str) {
        self.settle_when(run_id, |_, run| gone(run)).await;
    }

    /// [`Self::settle_session`], as a pass over the Runs at rest: one whose
    /// agent never started ends too, at the start of the daemon at once, later
    /// only once nothing starts it any more.
    pub(crate) async fn settle_session_at(&self, run_id: &str, pass: StallPass) {
        let still = self.hold_still(run_id);
        self.settle_when(run_id, |events, run| {
            gone(run).or_else(|| {
                let abandoned = match pass {
                    StallPass::Boot => true,
                    StallPass::Live => {
                        still.is_some()
                            && run.sandbox_spawn_block().is_none()
                            && is_past_spawn_grace(max_event_age_secs(events))
                    }
                };
                (abandoned && run.nodes.is_empty() && run.status == RunStatus::Running)
                    .then(|| NEVER_STARTED.to_string())
            })
        })
        .await;
    }

    async fn settle_when(
        &self,
        run_id: &str,
        why: impl FnOnce(&[Event], &RunState) -> Option<String>,
    ) {
        // Held from this read to the write: no launch and no pause in between.
        let end_held = self.hold_end().await;
        let Some((events, run)) = reload_run_state(self, run_id).await else {
            return;
        };
        if !matches!(run.status, RunStatus::Running | RunStatus::AwaitingUser) {
            return;
        }
        let Some(cause) = why(&events, &run) else {
            return;
        };
        if let Err(e) = append_event(self, &halted_by(run_id, &cause)).await {
            warn!("run {run_id}: the end of its session was not recorded: {e:#}");
            return;
        }
        drop(end_held);
        retry_waiting_nodes(self).await;
    }
}
