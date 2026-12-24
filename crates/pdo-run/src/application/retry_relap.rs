//! The relance de boucle of a Retry ([`crate::domain::loop_relap`]), as the
//! Retry appends it: the lap still at work stops, then the next lap opens.

use std::sync::{Arc, LazyLock};

use tokio::sync::OwnedMutexGuard;
use tracing::error;

use crate::application::affectation::Rebinding;
use crate::application::events::append_event;
use crate::application::node::primitives as node_primitives;
use crate::domain::event::{Event, EventKind};
use crate::domain::loop_relap::RelapPlan;
use crate::Runs;

/// The Runs a Retry is resetting: its reset is several events, and an advance
/// between two of them would launch again what the Retry just took out.
static RESETS: LazyLock<Rebinding> = LazyLock::new(Default::default);

/// Wait for `run_id`'s turn, held by a Retry from its first event to its
/// launch, and by the relay of a pipeline edit while the Run advances. Its two
/// holders take no other turn before it.
pub(super) async fn reset_turn(run_id: &str) -> OwnedMutexGuard<()> {
    RESETS.turn(run_id).await
}

/// Stop every member still at work in a loop the Retry covers: recorded
/// first, then its session is killed (CORE-526), as the retried node. Its late
/// `pdo complete` is then refused (never started, or an older lap).
pub(super) async fn stop_live_members(state: &Arc<Runs>, run_id: &str, plan: &RelapPlan) {
    for (node_id, iter) in &plan.to_stop {
        let stopped = node_primitives::stop_node(&node_primitives::StopNodeParams {
            run_id,
            node_id,
            iter: *iter,
        });
        for ev in &stopped.events {
            if let Err(e) = append_event(state, ev).await {
                error!("failed to append the stop of loop member {node_id}#{iter}: {e}");
            }
        }
        node_primitives::kill_stopped_session(state.runner(), run_id, node_id, *iter);
    }
}

/// Open the next lap of every relapped loop: its new cap
/// (`set_region_max_iter`, `cause: retry_upstream`), then the lap
/// (`loop_iter_started` with `relap_from`, which reopens a loop ended by hand).
/// Appended once the reset is on the log, before the retried node spawns.
pub(super) async fn open_next_laps(state: &Arc<Runs>, run_id: &str, plan: &RelapPlan) {
    for relap in &plan.relaps {
        let events = [
            run_event(
                run_id,
                EventKind::CommandIssued,
                serde_json::json!({
                    "command": "set_region_max_iter",
                    "region_id": relap.region_id,
                    "max_iter": relap.max_iter,
                    "cause": "retry_upstream",
                }),
            ),
            run_event(
                run_id,
                EventKind::LoopIterStarted,
                serde_json::json!({
                    "loop_node_id": relap.region_id,
                    "iter": relap.iter,
                    "max_iter": relap.max_iter,
                    "relap_from": relap.from_iter,
                }),
            ),
        ];
        for ev in &events {
            if let Err(e) = append_event(state, ev).await {
                error!(
                    "failed to append the relap of loop {}: {e}",
                    relap.region_id
                );
            }
        }
    }
}

fn run_event(run_id: &str, kind: EventKind, payload: serde_json::Value) -> Event {
    Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: None,
        iter: None,
        payload: Some(payload),
    }
}
