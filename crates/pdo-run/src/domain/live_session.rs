//! What a Run's projection says about one node for the gestures that speak to
//! its agent: the declared wait (the session context's), the text sent to its
//! input and the files imported for it.

use pdo_session::domain::declared_wait::{
    AwaitingMarker, IterationFacts, NodeWaitFacts, WaitFacts,
};
use pdo_session::domain::proposed_answers::ProposedAnswers;

use crate::domain::state::{AwaitingInfo, NodeStatus, RunState};

/// The facts of `node_id` in `run`, as the session context reads them.
pub fn wait_facts(run: &RunState, node_id: &str) -> WaitFacts {
    WaitFacts {
        run_live: run.status.is_live(),
        defined: run.node_defs.iter().any(|d| d.id == node_id),
        is_script: run
            .node_defs
            .iter()
            .any(|d| d.id == node_id && d.node_type == "script"),
        node: run.nodes.get(node_id).map(|node| NodeWaitFacts {
            iter: node.iter,
            awaiting: node.status == NodeStatus::AwaitingUser,
            marker: node.awaiting.as_ref().map(marker),
            iterations: node
                .iterations
                .iter()
                .map(|a| IterationFacts {
                    iter: a.iter,
                    // A node `waiting` for a session slot holds none, though a
                    // Restart throttled at the Cap leaves its row `running`
                    // (CORE-527): nobody takes the hand on it.
                    holds_session: node.lap_is_at_work(a.iter),
                    interactive: a.interactive,
                    wait: node.lap_awaiting(a.iter).map(marker),
                })
                .collect(),
        }),
    }
}

fn marker(wait: &AwaitingInfo) -> AwaitingMarker {
    AwaitingMarker {
        cause: wait.cause.clone(),
        message: wait.message.clone(),
        proposed: ProposedAnswers {
            options: wait.options.clone(),
            multi: wait.multi,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};

    fn ev(kind: EventKind, node_id: Option<&str>) -> Event {
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind,
            node_id: node_id.map(String::from),
            iter: node_id.map(|_| 1),
            payload: None,
        }
    }

    fn holds(events: &[Event]) -> bool {
        let run = crate::domain::projection::project(events).expect("projected");
        let facts = wait_facts(&run, "worker");
        facts.node.expect("started").iterations[0].holds_session
    }

    #[test]
    fn a_running_iteration_holds_its_session() {
        assert!(holds(&[
            ev(EventKind::RunStarted, None),
            ev(EventKind::NodeStarted, Some("worker")),
        ]));
    }

    /// CORE-527: the row a throttled Restart leaves `running` holds nothing.
    #[test]
    fn a_waiting_node_holds_no_session_though_its_row_reads_running() {
        assert!(!holds(&[
            ev(EventKind::RunStarted, None),
            ev(EventKind::NodeStarted, Some("worker")),
            ev(EventKind::NodeWaiting, Some("worker")),
        ]));
    }
}
