//! A node of a Run built from its laps, for the tests that set a state by hand instead of playing its
//! journal.

use crate::domain::state::{IterationInfo, NodeState, NodeStatus};

pub(in crate::domain::scheduler) const DONE: NodeStatus = NodeStatus::Completed;

pub(in crate::domain::scheduler) fn node(id: &str, laps: &[(i64, NodeStatus)]) -> NodeState {
    let (iter, status) = laps.last().cloned().expect("at least one lap");
    NodeState {
        missing_skills: Vec::new(),
        skipped_skills: Vec::new(),
        declared_env: Vec::new(),
        agent: None,
        skills: None,
        isolated_worktree: None,
        harness: None,
        cost: None,
        node_id: id.into(),
        status,
        iter,
        started_at: Some("t0".into()),
        completed_at: None,
        failure_reason: None,
        skip_reason: None,
        pruned: false,
        iterations: laps
            .iter()
            .map(|(iter, status)| IterationInfo {
                iter: *iter,
                status: status.clone(),
                started_at: Some("t0".into()),
                completed_at: None,
                interactive: false,
                completion_released: false,
                waited_ms: 0,
                open_wait_since: None,
            })
            .collect(),
        frontmatter_retries: 0,
        frontmatter_violations: Vec::new(),
        missing_outputs: Vec::new(),
        delivery: None,
        awaiting: None,
        set_aside: false,
    }
}
