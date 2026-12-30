//! The relaunch of a node interrupted with its provided Runner, asked by the
//! provider that proved the loss (ADR-0133, `Host::relaunch_node`). It is
//! « Relaunch node » without a person: the Run moves to the Runner a new
//! Affectation names, the node's conversation resumes from its Point de
//! reprise when the daemon holds it, else it restarts. A Run that ended stays
//! ended: only a person re-opens it (ADR-0009). The core never asks it itself
//! (ADR-0049).

use std::sync::Arc;

use pdo_extension_api::{
    NodeRelaunch, RelaunchMechanism, SetAsideRefusal, RELAUNCH_NOT_FOUND, RELAUNCH_NOT_INTERRUPTED,
    RELAUNCH_REFUSED,
};
use tracing::info;

use crate::application::affectation::iteration_lost_its_runner;
use crate::application::events::{emit_run_event, load_events};
use crate::application::reopen::OnEndedRun;
use crate::application::retry_node::RetryNode;
use crate::domain::event::EventKind;
use crate::domain::projection;
use crate::domain::recovery::RecoveryMechanism;
use crate::domain::state::NodeStatus;
use crate::Runs;

impl Runs {
    /// Relaunch the node `request` names, interrupted with its Runner, as a
    /// person's « Relaunch node » would, unless its Run ended: how it starts
    /// again, or why not.
    pub async fn relaunch_node(
        self: &Arc<Self>,
        request: &NodeRelaunch,
    ) -> Result<RelaunchMechanism, SetAsideRefusal> {
        let (run_id, node_id) = (request.run_id.as_str(), request.node_id.as_str());
        let not_found = || {
            SetAsideRefusal::new(
                RELAUNCH_NOT_FOUND,
                format!("no node {node_id} in run {run_id}"),
            )
            .on_node(node_id)
        };
        let events = load_events(self, run_id).await.map_err(|_| not_found())?;
        let state = projection::project(&events).ok_or_else(not_found)?;
        let node = state.nodes.get(node_id).ok_or_else(not_found)?;
        // Only a node its Runner's loss interrupted: one a person stopped, or
        // that failed, is theirs to relaunch.
        if node.status != NodeStatus::Interrupted
            || !iteration_lost_its_runner(&events, node_id, node.iter)
        {
            return Err(SetAsideRefusal::new(
                RELAUNCH_NOT_INTERRUPTED,
                format!("the node {node_id} was not interrupted by its Runner's loss: nothing to relaunch"),
            )
            .on_node(node_id));
        }
        // Asked again where the relaunch would re-open the Run, which may end
        // while it moves to its new Runner.
        if state.status.is_terminal() {
            return Err(SetAsideRefusal::new(
                RELAUNCH_REFUSED,
                format!(
                    "run {run_id} is {:?}: nothing relaunched, only a person reopens a Run that \
                     ended, by relaunching the node",
                    state.status
                ),
            )
            .on_node(node_id));
        }
        emit_run_event(
            self,
            run_id,
            EventKind::NodeRelaunchAsked,
            Some(serde_json::json!({ "node_id": node_id, "reason": request.reason })),
        )
        .await;
        info!(
            "run {run_id}: {node_id} relaunched for its Runner provider: {}",
            request.reason
        );
        // Its new Affectation is asked as whoever created the Run: its
        // credentials travel with it (CORE-528).
        let command = RetryNode {
            run_id: run_id.to_string(),
            node_id: node_id.to_string(),
            iter: None,
        };
        let response = Box::pin(self.retry_node_authorized(command, OnEndedRun::Refuse)).await;
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .unwrap_or(serde_json::Value::Null);
        verdict(status.is_success(), &body).map_err(|refusal| refusal.on_node(node_id))
    }
}

/// What a « Relaunch node » answered (the ADR-0035 shape: `mechanism`, the
/// stable token of the [`RecoveryMechanism`] that ran; a refusal's `message`,
/// `reason` or `error`), as the relaunch's answer.
fn verdict(success: bool, body: &serde_json::Value) -> Result<RelaunchMechanism, SetAsideRefusal> {
    if !success {
        let reason = ["message", "reason", "error"]
            .iter()
            .find_map(|key| body[key].as_str())
            .unwrap_or("the relaunch was refused");
        return Err(SetAsideRefusal::new(RELAUNCH_REFUSED, reason));
    }
    Ok(
        if body["mechanism"].as_str() == Some(RecoveryMechanism::Reattach.as_str()) {
            RelaunchMechanism::Resumed
        } else {
            RelaunchMechanism::Restarted
        },
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_reattach_resumes_any_other_success_restarts() {
        let reattach = json!({ "mechanism": RecoveryMechanism::Reattach.as_str() });
        assert_eq!(verdict(true, &reattach), Ok(RelaunchMechanism::Resumed));
        let restart = json!({ "mechanism": RecoveryMechanism::RestartWithArtifacts.as_str() });
        assert_eq!(verdict(true, &restart), Ok(RelaunchMechanism::Restarted));
        assert_eq!(
            verdict(true, &json!(null)),
            Ok(RelaunchMechanism::Restarted)
        );
    }

    #[test]
    fn a_refused_retry_is_a_refused_relaunch_with_its_reason() {
        let refused = verdict(false, &json!({ "message": "no Runner has a place" })).unwrap_err();
        assert_eq!(refused.code, RELAUNCH_REFUSED);
        assert_eq!(refused.reason, "no Runner has a place");
        let bare = verdict(false, &serde_json::Value::Null).unwrap_err();
        assert_eq!(bare.reason, "the relaunch was refused");
    }
}
