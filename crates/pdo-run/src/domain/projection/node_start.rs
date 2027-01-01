//! A node is throttled, then starts an iteration.

use super::support::upsert_iteration;
use crate::domain::event::Event;
use crate::domain::state::*;

pub(super) fn node_waiting(state: &mut RunState, event: &Event) {
    // Throttled by the session cap: the node is ready but holds no
    // session yet. Mark it `Waiting`; a later `NodeStarted` promotes
    // it to `Running`. No iteration row is opened — the node has not
    // started executing. An item of a collection does open its own (CORE-675):
    // its siblings run or wait beside it, and the node has one status.
    if let Some(ref node_id) = event.node_id {
        let iter = event.iter.unwrap_or(1);
        let is_item = state.is_open_item(node_id, iter);
        let node = state
            .nodes
            .entry(node_id.clone())
            .or_insert_with(|| NodeState {
                harness: None,
                isolated_worktree: None,
                skills: None,
                missing_skills: Vec::new(),
                skipped_skills: Vec::new(),
                declared_env: Vec::new(),
                agent: None,
                cost: None,
                node_id: node_id.clone(),
                status: NodeStatus::Waiting,
                iter,
                started_at: None,
                completed_at: None,
                failure_reason: None,
                skip_reason: None,
                pruned: false,
                iterations: Vec::new(),
                frontmatter_retries: 0,
                frontmatter_violations: Vec::new(),
                missing_outputs: Vec::new(),
                delivery: None,
                awaiting: None,
                set_aside: false,
            });
        // A pruned node launched by its ▶ runs its branch as if it was taken.
        node.pruned = false;
        state.pruned_laps.forget(node_id, iter);
        if is_item {
            node.item_waits(iter);
            // The node goes on speaking for another item, at work or dead.
            let speaks_for_another = node.status == NodeStatus::Interrupted
                || node.laps_at_work().iter().any(|lap| lap.iter != iter);
            if node.iter != iter && speaks_for_another {
                return;
            }
        }
        node.status = NodeStatus::Waiting;
        node.iter = iter;
    }
}

pub(super) fn node_started(state: &mut RunState, event: &Event) {
    if let Some(ref node_id) = event.node_id {
        // Raw count of node sessions spawned (#100). Incremented per
        // `NodeStarted` (not per distinct `(node, iter)`), inside the
        // node-id guard so only real node spawns count — the manager
        // emits no `NodeStarted`.
        state.sessions_spawned += 1;
        let iter = event.iter.unwrap_or(1);
        // Played again: the laps kept from this one on are out of date.
        state.invalidated.forget_from(node_id, iter);
        state.pruned_laps.forget(node_id, iter);
        // CORE-502: the session of a Runner back lived on, its clock with it.
        let back = event.is_session_back();
        let kept_start = state
            .nodes
            .get(node_id)
            .filter(|node| back && node.iter == iter)
            .and_then(|node| node.started_at.clone());
        let started_at = kept_start.unwrap_or_else(|| event.ts.clone());
        let iteration = IterationInfo {
            iter,
            status: NodeStatus::Running,
            started_at: Some(started_at.clone()),
            completed_at: None,
            interactive: event
                .payload
                .as_ref()
                .and_then(|p| p.get("interactive"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            completion_released: false,
            waited_ms: 0,
            open_wait_since: None,
        };
        let node = state
            .nodes
            .entry(node_id.clone())
            .or_insert_with(|| NodeState {
                harness: None,
                isolated_worktree: None,
                skills: None,
                missing_skills: Vec::new(),
                skipped_skills: Vec::new(),
                declared_env: Vec::new(),
                agent: None,
                cost: None,
                node_id: node_id.clone(),
                status: NodeStatus::Running,
                iter,
                started_at: Some(event.ts.clone()),
                completed_at: None,
                failure_reason: None,
                skip_reason: None,
                pruned: false,
                iterations: Vec::new(),
                frontmatter_retries: 0,
                frontmatter_violations: Vec::new(),
                missing_outputs: Vec::new(),
                delivery: None,
                awaiting: None,
                set_aside: false,
            });
        node.status = NodeStatus::Running;
        node.iter = iter;
        node.started_at = Some(started_at);
        node.completed_at = None;
        node.failure_reason = None;
        // The ▶ of a pruned node runs its branch as if it was taken
        // (« Forcer un nœud skipped »): from here on it is alive for routing.
        node.pruned = false;
        node.skip_reason = None;
        // #588: a re-spawn (retry / restart) is a fresh agent that knows
        // no declared wait.
        node.awaiting = None;
        // Reset the evidence vectors too, not just `completed_at` /
        // `failure_reason`: otherwise a *successful* retry leaves stale
        // violations on a green node.
        node.frontmatter_violations = Vec::new();
        node.missing_outputs = Vec::new();
        // CORE-763: and its corrective message is left to it again.
        node.frontmatter_retries = 0;
        // #616/ADR-0046: freeze the harness this session ran on, from the
        // `NodeStarted` payload (node_spawn records the resolved harness
        // there). A re-spawn (retry / resume) re-freezes it; absent payload
        // (a pre-#616 event) leaves it `None`.
        if let Some(h) = event
            .payload
            .as_ref()
            .and_then(|p| p.get("harness"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            node.harness = Some(h.to_string());
        }
        // CORE-381: the tier that supplied the combination, frozen beside it.
        // A pre-CORE-381 event carries none: `None`, read back with the
        // harness alone.
        node.agent = event.payload.as_ref().and_then(|p| {
            let tier = serde_json::from_value(p.get("agent_tier")?.clone()).ok()?;
            let text = |key: &str| {
                p.get(key)
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            };
            Some(NodeAgent {
                tier,
                profile_id: text("agent_profile_id"),
                custom: p.get("agent_custom").and_then(|v| v.as_bool()) == Some(true),
                model: text("model"),
                effort: text("effort"),
            })
        });
        // #653/ADR-0060: freeze where this NodeRun works, the same way.
        // A re-spawn of the same iteration re-poses the frozen value
        // rather than re-reading the (possibly edited) document, so the
        // recovery path lands back in the working directory it left.
        if let Some(isolated) = event
            .payload
            .as_ref()
            .and_then(|p| p.get("isolated_worktree"))
            .and_then(|v| v.as_bool())
        {
            node.isolated_worktree = Some(isolated);
        }
        // #669/ADR-0062: freeze the skills actifs this session received,
        // and the ids it was promised but the bank no longer had. A re-spawn
        // re-freezes; a `script` node / pre-#669 event leaves `None`.
        if let Some(skills) = event
            .payload
            .as_ref()
            .and_then(|p| p.get("skills"))
            .filter(|v| !v.is_null())
            .and_then(|v| serde_json::from_value(v.clone()).ok())
        {
            node.skills = Some(skills);
        }
        node.missing_skills = event
            .payload
            .as_ref()
            .and_then(|p| p.get("missing_skills"))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        // #672: what the delivery could not write into the worktree.
        node.skipped_skills = event
            .payload
            .as_ref()
            .and_then(|p| p.get("skipped_skills"))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        // CORE-382: the declared variables of this session, as frozen (masked).
        node.declared_env = event
            .payload
            .as_ref()
            .and_then(|p| p.get("declared_env"))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        upsert_iteration(&mut node.iterations, iteration);
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::{interrupt_payload, project};
    use crate::domain::runner_loss::RUNNER_LOST;
    use serde_json::json;

    fn ev(kind: EventKind, node: Option<&str>, ts: &str, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: ts.into(),
            kind,
            node_id: node.map(String::from),
            iter: node.map(|_| 1),
            payload: Some(payload),
        }
    }

    /// `w` started at 00:01, interrupted by its Runner's loss, then `again`
    /// at 00:05.
    fn started_again(again: serde_json::Value) -> (Option<String>, Option<String>) {
        let events = [
            ev(
                EventKind::RunStarted,
                None,
                "t0",
                json!({ "pipeline": "p" }),
            ),
            ev(
                EventKind::NodeStarted,
                Some("w"),
                "00:01",
                json!({ "attempt": 1 }),
            ),
            ev(
                EventKind::NodeInterrupted,
                Some("w"),
                "00:03",
                interrupt_payload(RUNNER_LOST, "runner_lost: gone"),
            ),
            ev(EventKind::NodeStarted, Some("w"), "00:05", again),
        ];
        let node = project(&events).unwrap().nodes["w"].clone();
        (node.started_at, node.iterations[0].started_at.clone())
    }

    #[test]
    fn a_session_back_with_its_runner_keeps_its_start() {
        let kept = (Some("00:01".to_string()), Some("00:01".to_string()));
        assert_eq!(started_again(json!({ "attempt": 1, "back": true })), kept);
    }

    #[test]
    fn a_session_started_again_starts_its_clock_again() {
        let reset = (Some("00:05".to_string()), Some("00:05".to_string()));
        assert_eq!(started_again(json!({ "attempt": 2 })), reset);
        assert_eq!(started_again(json!({ "attempt": 1 })), reset);
    }

    /// The agent of a reopened node has its corrective message left again
    /// (CORE-763), and its panel no longer shows a mismatch at work.
    #[test]
    fn a_node_started_again_has_its_frontmatter_retry_back() {
        let refused = json!({
            "reason": "frontmatter_retry_exhausted: x",
            "reason_code": "frontmatter_retry_exhausted",
        });
        let mut events = vec![
            ev(
                EventKind::RunStarted,
                None,
                "t0",
                json!({ "pipeline": "p" }),
            ),
            ev(EventKind::NodeStarted, Some("w"), "00:01", json!({})),
            ev(
                EventKind::FrontmatterRetryPending,
                Some("w"),
                "00:02",
                json!({}),
            ),
            ev(EventKind::NodeInterrupted, Some("w"), "00:03", refused),
        ];
        let retries = |events: &[Event]| project(events).unwrap().nodes["w"].frontmatter_retries;
        assert_eq!(retries(&events), 1);
        events.push(ev(EventKind::NodeStarted, Some("w"), "00:04", json!({})));
        assert_eq!(retries(&events), 0);
    }
}
