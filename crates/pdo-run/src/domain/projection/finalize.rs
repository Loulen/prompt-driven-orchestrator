//! The reconciliation pass after the fold, and the stall verdict.

use super::reasons::parse_reason_code;
use crate::domain::event::{Event, EventKind};
use crate::domain::runner_loss::{interruption_reason, RUNNER_UNREACHABLE};
use crate::domain::state::*;

/// Post-fold reconciliation, run once after every event has been applied.
///
/// Three passes that cannot be done per-event because they depend on the whole
/// fold being complete: (1) sort each node's iterations by `iter` and reconcile
/// the node's top-level `iter` to the latest (handles out-of-order events; a
/// `waiting` node keeps the lap it waits to start, an `interrupted` one the lap
/// that died, and an item that waits for a slot leaves its node to the ones at
/// work), (2) let an interrupted lap of an open collection give its node
/// its status, unless an item asks a question: its node waits for the user
/// first, and (3) derive run-level `AwaitingUser` from node states — a
/// `Running` run with any awaiting node is itself awaiting the user.
pub(super) fn finalize(state: &mut RunState, events: &[Event]) {
    // CORE-441: a Run that ended while it was prepared is prepared nowhere.
    if state.status.is_terminal() {
        state.affectation.preparation = None;
    }
    for node in state.nodes.values_mut() {
        node.iterations.sort_by_key(|i| i.iter);
        // CORE-661: a node `waiting` for a session slot carries the lap it
        // waits to start, whatever its rows say: a new lap has none yet
        // (`node_waiting` opens none), and the item of a collection started
        // again may be behind completed ones.
        // CORE-684: so does a node `interrupted`: a launch that failed before
        // `node_started` opened no row (`node_interrupted`), and every gesture
        // starts the lap the node reads.
        if !matches!(node.status, NodeStatus::Waiting | NodeStatus::Interrupted) {
            if let Some(last) = node.iterations.last() {
                node.iter = last.iter;
            }
        }
        node.speak_beside_waiting_items();
    }

    surface_interrupted_laps(state, events);
    speak_for_items(state);
    tell_lost_launches(state, events);

    // Derive run-level awaiting_user from node states. Two causes, one status
    // (ADR-0049): an *interactive* node genuinely waiting on its user, OR an
    // *interrupted* node whose infra incident parked the run. Both lift a
    // `Running` run to `AwaitingUser`; only the incident carries an
    // `awaiting_reason`, which keeps the two distinguishable from the run state
    // alone.
    if state.status == RunStatus::Running
        && state
            .nodes
            .values()
            .any(|n| n.status == NodeStatus::AwaitingUser || n.status == NodeStatus::Interrupted)
    {
        state.status = RunStatus::AwaitingUser;
    }

    // Surface the incident reason when the park is caused by an interrupted node
    // and no run-level `RunInterrupted` already set one. An interactive-only
    // wait leaves `awaiting_reason` `None` (its prompt is the node's business,
    // not an incident). Deterministic pick — the lowest node id — so replay is
    // stable when several nodes interrupted.
    if state.status == RunStatus::AwaitingUser && state.awaiting_reason.is_none() {
        if let Some((_, node)) = state
            .nodes
            .iter()
            .filter(|(_, n)| n.status == NodeStatus::Interrupted)
            .min_by(|a, b| a.0.cmp(b.0))
        {
            state.awaiting_reason = node.failure_reason.clone();
            // #601: carry the machine slug too, derived from the node reason's
            // `<code>: <prose>` prefix (`session_died`, `spawn_aborted`,
            // `boot_recovery`, …). A node-level interrupt has no run-level
            // `reason_code` payload to read, so the prose prefix is the source.
            state.awaiting_reason_code = node.failure_reason.as_deref().and_then(parse_reason_code);
        }
    }

    // #588 / ADR-0069: the awaiting info only means something on an awaiting
    // node — a terminal or running node keeps none (a `NodeCompleted` after a
    // wait, a `Failed` after a refused completion, …).
    for node in state.nodes.values_mut() {
        if node.status != NodeStatus::AwaitingUser {
            node.awaiting = None;
        }
        for lap in &mut node.iterations {
            if lap.status != NodeStatus::AwaitingUser {
                lap.awaiting = None;
            }
        }
    }

    // #588: a **declared** wait carries its message as the run's prose reason —
    // the banner and the run list's dot tooltip read it — but NO machine slug:
    // `awaiting_reason_code` absent still means « not an incident » (the
    // manager's contract). Deterministic pick — the lowest node id — as above.
    if state.status == RunStatus::AwaitingUser
        && state.awaiting_reason.is_none()
        && state.awaiting_reason_code.is_none()
    {
        if let Some((_, node)) = state
            .nodes
            .iter()
            .filter(|(_, n)| {
                n.status == NodeStatus::AwaitingUser
                    && n.awaiting.as_ref().is_some_and(|a| a.message.is_some())
            })
            .min_by(|a, b| a.0.cmp(b.0))
        {
            let wait = node.awaiting.as_ref();
            state.awaiting_reason = wait.and_then(|wait| wait_reason(&node.node_id, wait));
        }
    }

    // ADR-0086: a `Running` Run past `End` says how many started nodes it
    // still waits for.
    state.waiting_for_started_nodes = crate::domain::on_demand::started_nodes_waited(state);
}

/// A member of an open collection reads `Interrupted` as long as one of its
/// laps is: its siblings run on and end, but none of them brings that lap back,
/// and the Run waits for its user (ADR-0049). Read off the laps once the fold is
/// over, so it holds whether the siblings end before or after.
///
/// A live question is answered first: `AwaitingUser` wins. A question whose own
/// lap died is no longer live. A lap that waits for a session slot hides nothing:
/// its own row says so, and it starts whatever its node reads (CORE-675).
fn surface_interrupted_laps(state: &mut RunState, events: &[Event]) {
    let open = |id: &str| {
        let mut collections = state.collection_states.values();
        collections.any(|c| !c.done && c.governs(id))
    };
    for node in state.nodes.values_mut().filter(|n| open(&n.node_id)) {
        let mut laps = node.iterations.iter();
        let Some(dead) = laps.find(|l| l.status == NodeStatus::Interrupted) else {
            continue;
        };
        let hides_it = match node.status {
            NodeStatus::Running
            | NodeStatus::Waiting
            | NodeStatus::Completed
            | NodeStatus::Skipped
            | NodeStatus::Stopped => true,
            // A Retry took out the lap that said why (CORE-644).
            NodeStatus::Interrupted => node.failure_reason.is_none(),
            NodeStatus::AwaitingUser => {
                let mut laps = node.iterations.iter();
                !laps.any(|l| l.status == NodeStatus::AwaitingUser)
            }
            _ => false,
        };
        if hides_it {
            node.failure_reason = interruption_reason(events, &node.node_id, dead.iter);
            node.status = NodeStatus::Interrupted;
            node.completed_at = None;
            node.skip_reason = None;
        }
    }
}

/// A node whose launch its Runner left unanswered reads as lost with it once
/// that Runner is declared lost, in whichever order the two were recorded.
fn tell_lost_launches(state: &mut RunState, events: &[Event]) {
    for node in state.nodes.values_mut() {
        let code = node.failure_reason.as_deref().and_then(parse_reason_code);
        if node.status != NodeStatus::Interrupted || code.as_deref() != Some(RUNNER_UNREACHABLE) {
            continue;
        }
        // The lap it tells: in a collection, not always the node's last one.
        let told = events.iter().rev().find(|e| {
            e.kind == EventKind::NodeInterrupted
                && e.node_id.as_ref() == Some(&node.node_id)
                && e.payload.as_ref().and_then(|p| p["reason"].as_str())
                    == node.failure_reason.as_deref()
        });
        if let Some(told) = told {
            let iter = told.iter.unwrap_or(1);
            node.failure_reason = interruption_reason(events, &node.node_id, iter);
        }
    }
}

/// A member of an open collection speaks for its items at work, the first that
/// asked a question before any other (CORE-676). Read off the laps once the fold
/// is over, like [`surface_interrupted_laps`].
fn speak_for_items(state: &mut RunState) {
    if state.status.is_terminal() {
        return;
    }
    let collections = &state.collection_states;
    let open = |id: &str| collections.values().any(|c| !c.done && c.governs(id));
    for node in state.nodes.values_mut().filter(|n| open(&n.node_id)) {
        node.speak_for_items_at_work();
    }
}

/// The Run's reason while `node_id` waits on `wait`: its message, and for a
/// harness's dialog (CORE-400) which node, what it asks, where to answer. The
/// item of a collection that asks is named, then how many others wait.
fn wait_reason(node_id: &str, wait: &AwaitingInfo) -> Option<String> {
    let mut reason = match (&wait.dialog, wait.item) {
        (Some(dialog), item) => {
            let item = item.map_or(String::new(), |item| format!(", item {item}"));
            let summary = &dialog.summary;
            format!("{node_id}{item}: {summary} · answer in the node's terminal")
        }
        (None, None) => wait.message.clone()?,
        (None, Some(item)) if wait.cause == AWAITING_CAUSE_DECLARED => {
            format!("Item {item} asks: {}", wait.message.as_ref()?)
        }
        (None, Some(item)) => format!("Item {item}: {}", wait.message.as_ref()?),
    };
    match wait.others_waiting {
        Some(1) => reason.push_str(" · 1 more item waits"),
        Some(others) => reason.push_str(&format!(" · {others} more items wait")),
        None => {}
    }
    Some(reason)
}

/// Is this Run *stalled* (#180)? A run with no node currently `running` or
/// `waiting` and no active merge resolver, where at least one node has gone
/// `stale`, has nothing left to drive it forward.
///
/// **VESTIGIAL since #469 (ADR-0032): reserved for historical Runs.** This
/// predicate tests `NodeStatus::Stale` and nothing else, and nothing in the
/// daemon produces that status any more — so it is constantly `false` for every
/// new Run, and **#180's amber dot will never light again**. That is a deliberate
/// removal of functionality, recorded in ADR-0032 § "Ce qu'on ne fait pas": do
/// not wire a producer back in to "fix" the amber dot. What replaced the stale
/// verdict is the absence of one — an agent alive but not progressing stays
/// `Running`, with its session attachable and the human's Stop/Retry to hand.
///
/// The function is kept, live and correct, because the event log is append-only:
/// a Run that recorded a `NodeStale` before #469 still projects `Stale` and must
/// still render as it always did.
pub fn is_stalled(run: &RunState) -> bool {
    if run.status != RunStatus::Running {
        return false;
    }

    let has_active_node = run
        .nodes
        .values()
        .any(|n| matches!(n.status, NodeStatus::Running | NodeStatus::Waiting));
    if has_active_node {
        return false;
    }

    run.nodes.values().any(|n| n.status == NodeStatus::Stale)
}

#[cfg(test)]
mod tests {
    use crate::domain::admission::{
        count_live_node_sessions, count_live_node_sessions_excluding, SlotExclusion,
    };
    use crate::domain::event::{Event, EventKind, EventKind::*};
    use crate::domain::projection::project;
    use crate::domain::state::{NodeStatus, RunState, RunStatus};
    use serde_json::json;

    fn ev(kind: EventKind, iter: Option<i64>, payload: serde_json::Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-25T00:00:00Z".into(),
            kind,
            node_id: iter.map(|_| "item".into()),
            iter,
            payload: Some(payload),
        }
    }

    fn lap(kind: EventKind, iter: i64) -> Event {
        let payload = match kind {
            NodeInterrupted => json!({ "reason": format!("session_died: lap {iter}") }),
            NodeAwaitingUser => json!({ "cause": "declared", "message": "Colour?" }),
            _ => json!({}),
        };
        ev(kind, Some(iter), payload)
    }

    fn skip(iter: i64) -> Event {
        let payload = json!({ "source": "skip_node", "skipped": true, "reason": "not needed" });
        ev(NodeCompleted, Some(iter), payload)
    }

    /// The Run whose `item` went through `laps`, in a region opened by `region`.
    fn after(region: Event, laps: &[Event]) -> RunState {
        let mut log = vec![
            ev(RunStarted, None, json!({ "pipeline_name": "p" })),
            region,
        ];
        log.extend_from_slice(laps);
        project(&log).unwrap()
    }

    fn in_a_collection(laps: &[Event]) -> RunState {
        let region = json!({
            "region_id": "c", "total_items": 3, "entry": "item", "members": ["item"],
        });
        after(ev(CollectionStarted, None, region), laps)
    }

    /// The Run waits for its user on the death of lap `dead`.
    fn assert_waits_for(run: &RunState, dead: i64) {
        let node = &run.nodes["item"];
        assert_eq!(node.status, NodeStatus::Interrupted);
        assert_eq!((&node.completed_at, &node.skip_reason), (&None, &None));
        assert!(node.awaiting.is_none());
        assert_eq!(run.status, RunStatus::AwaitingUser);
        assert_eq!(run.awaiting_reason_code.as_deref(), Some("session_died"));
        let reason = format!("session_died: lap {dead}");
        assert_eq!(run.awaiting_reason.as_deref(), Some(reason.as_str()));
    }

    #[test]
    fn a_dead_lap_shows_whatever_its_siblings_do_before_or_after() {
        let (one, two) = (lap(NodeStarted, 1), lap(NodeStarted, 2));
        let dead = lap(NodeInterrupted, 1);
        for siblings in [
            vec![dead.clone()],
            vec![dead.clone(), lap(NodeCompleted, 2)],
            vec![lap(NodeCompleted, 2), dead.clone()],
            vec![dead.clone(), lap(NodeStopped, 2)],
            vec![dead.clone(), lap(NodeStopped, 2), skip(2)],
        ] {
            let log = [vec![one.clone(), two.clone()], siblings].concat();
            assert_waits_for(&in_a_collection(&log), 1);
        }
    }

    #[test]
    fn the_lowest_dead_lap_left_is_the_one_told() {
        let mut log = vec![lap(NodeStarted, 1), lap(NodeStarted, 2)];
        log.extend([lap(NodeInterrupted, 2), lap(NodeInterrupted, 1)]);
        log.push(skip(2));
        assert_waits_for(&in_a_collection(&log), 1);
        log.push(lap(NodeStarted, 1));
        let run = in_a_collection(&log);
        assert_eq!(run.nodes["item"].status, NodeStatus::Running);
        assert_eq!(run.status, RunStatus::Running);
    }

    #[test]
    fn a_live_question_is_answered_before_the_dead_lap_shows() {
        let mut log = vec![lap(NodeStarted, 1), lap(NodeStarted, 2)];
        log.extend([lap(NodeInterrupted, 1), lap(NodeAwaitingUser, 2)]);
        let run = in_a_collection(&log);
        assert_eq!(run.nodes["item"].status, NodeStatus::AwaitingUser);
        let asked = "Item 2 asks: Colour?";
        assert_eq!(run.awaiting_reason.as_deref(), Some(asked));
        assert_eq!(run.awaiting_reason_code, None);

        log.push(lap(NodeResumed, 2));
        assert_waits_for(&in_a_collection(&log), 1);
    }

    #[test]
    fn a_question_whose_own_lap_died_is_no_longer_live() {
        let run = in_a_collection(&[
            lap(NodeStarted, 1),
            lap(NodeStarted, 2),
            lap(NodeAwaitingUser, 1),
            lap(NodeInterrupted, 1),
        ]);
        assert_waits_for(&run, 1);
    }

    /// The death shows, and the wait is not lost: it is the item's own.
    #[test]
    fn a_lap_waiting_for_a_slot_still_starts() {
        let run = in_a_collection(&[
            lap(NodeStarted, 1),
            lap(NodeInterrupted, 1),
            lap(NodeWaiting, 2),
        ]);
        assert_waits_for(&run, 1);
        assert_eq!(run.nodes["item"].waiting_laps(), [2]);
    }

    /// The item started again waits for its slot at its own lap, whatever the
    /// sibling at work does, and is dead no more.
    #[test]
    fn a_dead_lap_started_again_without_a_slot_waits_at_its_own_lap() {
        let mut log = vec![lap(NodeStarted, 1), lap(NodeStarted, 2)];
        log.extend([lap(NodeInterrupted, 1), lap(NodeWaiting, 1)]);
        let run = in_a_collection(&log);
        let node = &run.nodes["item"];
        assert_eq!((&node.status, node.iter), (&NodeStatus::Running, 2));
        assert!(node.lap_is_at_work(2) && !node.lap_is_at_work(1));
        assert_eq!(node.waiting_laps(), [1]);

        log.push(lap(NodeCompleted, 2));
        let run = in_a_collection(&log);
        let node = &run.nodes["item"];
        assert_eq!((&node.status, node.iter), (&NodeStatus::Waiting, 1));
        assert_eq!(run.status, RunStatus::Running);
    }

    /// What `item`, of a collection of three, reads after `events`, and the laps
    /// that wait.
    #[test]
    fn a_node_speaks_for_its_items_at_work_before_the_ones_that_wait() {
        use NodeStatus::{AwaitingUser, Failed, Running, Stopped, Waiting};
        type Case = (&'static str, Vec<Event>, NodeStatus, i64, Vec<i64>);
        let s = |i| lap(NodeStarted, i);
        let w = |i| lap(NodeWaiting, i);
        let done = |i| lap(NodeCompleted, i);
        let cases: Vec<Case> = vec![
            (
                "all wait",
                vec![w(1), w(2), w(3)],
                Waiting,
                1,
                vec![1, 2, 3],
            ),
            (
                "one at work",
                vec![s(1), w(2), w(3)],
                Running,
                1,
                vec![2, 3],
            ),
            (
                "one ended, nobody took its slot yet",
                vec![s(1), w(2), w(3), done(1)],
                Waiting,
                2,
                vec![2, 3],
            ),
            (
                "the next one started",
                vec![s(1), w(2), w(3), done(1), s(2)],
                Running,
                2,
                vec![3],
            ),
            (
                "a question, then a wait",
                vec![s(1), lap(NodeAwaitingUser, 1), w(2)],
                AwaitingUser,
                1,
                vec![2],
            ),
            (
                "one failed",
                vec![s(1), w(2), lap(NodeFailed, 1)],
                Failed,
                1,
                vec![2],
            ),
            (
                "one stopped",
                vec![s(1), w(2), lap(NodeStopped, 1)],
                Stopped,
                1,
                vec![2],
            ),
        ];
        for (name, events, status, iter, waiting) in cases {
            let run = in_a_collection(&events);
            let node = &run.nodes["item"];
            assert_eq!((&node.status, node.iter), (&status, iter), "{name}");
            assert_eq!(node.waiting_laps(), waiting, "{name}");
        }
    }

    /// A question asked before a sibling began to wait is still the Run's reason.
    #[test]
    fn a_question_survives_the_wait_of_a_sibling() {
        let run = in_a_collection(&[
            lap(NodeStarted, 1),
            lap(NodeAwaitingUser, 1),
            lap(NodeWaiting, 2),
        ]);
        assert_eq!(run.status, RunStatus::AwaitingUser);
        let asked = "Item 1 asks: Colour?";
        assert_eq!(run.awaiting_reason.as_deref(), Some(asked));
    }

    /// One lap at a time: a later one replaces the interrupted one.
    #[test]
    fn a_bounded_loop_reads_its_last_lap() {
        let region = json!({ "loop_node_id": "l", "iter": 2, "max_iter": 3 });
        let run = after(
            ev(LoopIterStarted, None, region),
            &[
                lap(NodeStarted, 1),
                lap(NodeInterrupted, 1),
                lap(NodeStarted, 2),
                lap(NodeCompleted, 2),
            ],
        );
        assert_eq!(run.nodes["item"].status, NodeStatus::Completed);
        assert_eq!(run.status, RunStatus::Running);
    }

    /// Lap `iter` of a bounded loop of three opens, then its node goes through `laps`.
    fn in_a_bounded_loop(iter: i64, laps: &[Event]) -> RunState {
        let region = json!({ "loop_node_id": "l", "iter": iter, "max_iter": 3 });
        after(ev(LoopIterStarted, None, region), laps)
    }

    /// The launch failed before `node_started`: the lap has no row, and the node
    /// stays at it.
    #[test]
    fn a_node_whose_launch_failed_stays_at_the_lap_it_was_launched_for() {
        let run = in_a_bounded_loop(
            2,
            &[
                lap(NodeStarted, 1),
                lap(NodeCompleted, 1),
                lap(NodeInterrupted, 2),
            ],
        );
        let node = &run.nodes["item"];
        assert_eq!((&node.status, node.iter), (&NodeStatus::Interrupted, 2));
        let rows: Vec<_> = node
            .iterations
            .iter()
            .map(|i| (i.iter, &i.status))
            .collect();
        assert_eq!(rows, [(1, &NodeStatus::Completed)]);
        assert_eq!(run.status, RunStatus::AwaitingUser);
        let reason = run.awaiting_reason.as_deref();
        assert_eq!(reason, Some("session_died: lap 2"));
    }

    #[test]
    fn a_node_that_died_behind_a_completed_lap_stays_at_the_lap_that_died() {
        let run = in_a_bounded_loop(
            2,
            &[
                lap(NodeStarted, 1),
                lap(NodeCompleted, 1),
                lap(NodeStarted, 2),
                lap(NodeCompleted, 2),
                lap(NodeStarted, 1),
                lap(NodeInterrupted, 1),
            ],
        );
        let node = &run.nodes["item"];
        assert_eq!((&node.status, node.iter), (&NodeStatus::Interrupted, 1));
    }

    #[test]
    fn a_node_interrupted_for_one_lap_keeps_the_slot_of_the_others() {
        let mut log = vec![lap(NodeStarted, 1), lap(NodeStarted, 2)];
        log.push(lap(NodeInterrupted, 1));
        assert_eq!(count_live_node_sessions([&in_a_collection(&log)]), 1);
        log.push(lap(NodeInterrupted, 2));
        assert_eq!(count_live_node_sessions([&in_a_collection(&log)]), 0);
    }

    /// CORE-675: a collection takes one slot per item at work, whatever its node
    /// reads.
    #[test]
    fn each_item_at_work_takes_a_slot() {
        let mut log = vec![lap(NodeStarted, 1), lap(NodeStarted, 2)];
        assert_eq!(count_live_node_sessions([&in_a_collection(&log)]), 2);
        log.push(lap(NodeWaiting, 3));
        assert_eq!(count_live_node_sessions([&in_a_collection(&log)]), 2);
        log.push(lap(NodeCompleted, 1));
        let run = in_a_collection(&log);
        assert_eq!(count_live_node_sessions([&run]), 1);
        let own = SlotExclusion {
            run_id: "r",
            node_id: "item",
            iter: 2,
        };
        assert_eq!(count_live_node_sessions_excluding([&run], Some(own)), 0);
    }
}
