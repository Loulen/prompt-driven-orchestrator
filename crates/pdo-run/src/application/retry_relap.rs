//! The relance de boucle of a Retry ([`crate::domain::loop_relap`]), as the
//! Retry appends it: the next lap opens.

use std::sync::Arc;

use tracing::error;

use crate::application::events::append_event;
use crate::domain::event::{Event, EventKind};
use crate::domain::loop_relap::RelapPlan;
use crate::Runs;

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
