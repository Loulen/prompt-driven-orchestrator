//! The first nodes a stop of the daemon cut between their `NodeStarted` and
//! the opening of their session (CORE-776): no agent of the Run ever left. The
//! mark of each session says so ([`crate::application::node::unopened`]), and
//! its Runner that none is alive. Their starts are given back, on the log, then
//! the creation goes on as any cut one (`cut_creation`).

use std::collections::BTreeSet;

use tracing::{info, warn};

use crate::application::events::{append_event, reload_run_state};
use crate::application::node::unopened;
use crate::application::paths::run_dir;
use crate::domain::attempt::current_key;
use crate::domain::cut_creation::only_reserved;
use crate::domain::event::{Event, EventKind, SESSION_OPENED};
use crate::domain::state::{RunState, RunStatus};
use crate::Runs;
use pdo_runner::{AttemptKey, Runner};
use pdo_session::domain::names::node_session_name;

const NEVER_OPENED: &str = "the daemon stopped before the session of the node opened";

impl Runs {
    /// The `(node, lap)` pairs `run` started, when the session of none of them
    /// opened as far as the daemon's disk says. Empty otherwise.
    pub(crate) fn unopened_starts(&self, events: &[Event], run: &RunState) -> Vec<(String, i64)> {
        let laps = only_reserved(events, run);
        let dir = run_dir(self, run);
        let marked = |(node, iter): &(String, i64)| {
            unopened::is_marked(&dir, &node_session_name(&run.run_id, node, *iter))
        };
        if laps.iter().all(marked) {
            laps
        } else {
            Vec::new()
        }
    }

    /// Whether `run` only has [`Self::unopened_starts`], none of them alive on
    /// its Runner: one that does not answer says they are.
    pub(crate) fn never_opened(&self, events: &[Event], run: &RunState) -> bool {
        let laps = self.unopened_starts(events, run);
        !laps.is_empty() && !any_alive(self.runner(), &candidates(events, run, &laps))
    }

    /// Give back the starts of `run_id` whose session never opened. Whether
    /// its creation may go on: `false` when a session is alive, or may be, or
    /// when the Run is not running.
    pub(crate) async fn give_back_unopened(&self, run_id: &str) -> bool {
        let Some((events, run)) = reload_run_state(self, run_id).await else {
            return false;
        };
        let laps = self.unopened_starts(&events, &run);
        if laps.is_empty() {
            return true;
        }
        // Asked before the pause is held back: a Runner takes its time.
        let (runners, asked) = (self.runners().clone(), candidates(&events, &run, &laps));
        let alive = tokio::task::spawn_blocking(move || any_alive(runners.as_ref(), &asked)).await;
        if alive.unwrap_or(true) {
            info!("run {run_id}: a session of it is alive, or its Runner did not say");
            return false;
        }
        let _held_back = self.hold_pause().await;
        let Some((events, run)) = reload_run_state(self, run_id).await else {
            return false;
        };
        if self.unopened_starts(&events, &run) != laps {
            return false;
        }
        let nodes: BTreeSet<&String> = laps.iter().map(|(node, _)| node).collect();
        for node_id in nodes {
            let given_back = Event {
                id: None,
                run_id: run_id.to_string(),
                ts: pdo_kernel::clock::now_iso(),
                kind: EventKind::NodeInvalidated,
                node_id: Some(node_id.clone()),
                iter: None,
                payload: Some(serde_json::json!({
                    SESSION_OPENED: false,
                    "reason": NEVER_OPENED,
                })),
            };
            if let Err(e) = append_event(self, &given_back).await {
                warn!("run {run_id}: the start of {node_id} could not be given back: {e}");
                return false;
            }
            info!("run {run_id}: {NEVER_OPENED} ({node_id}), it starts again");
        }
        run.status == RunStatus::Running
    }
}

fn candidates(
    events: &[Event],
    run: &RunState,
    laps: &[(String, i64)],
) -> Vec<(AttemptKey, String)> {
    let session = |(node, iter): &(String, i64)| {
        (
            current_key(events, &run.run_id, node, *iter),
            node_session_name(&run.run_id, node, *iter),
        )
    };
    laps.iter().map(session).collect()
}

fn any_alive(runner: &dyn Runner, asked: &[(AttemptKey, String)]) -> bool {
    runner.inventory(asked).iter().any(|s| s.session_alive)
}
