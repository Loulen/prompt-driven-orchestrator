//! The run-level stall, reconciled: a Run with nothing left to move ends if it
//! is past its end, or is parked on its user with the reason, never failed
//! (ADR-0049).

use tracing::{error, warn};

use crate::application::events::{append_event, load_events, reload_run_state};
use crate::application::node::spawn::SpawnContext;
use crate::application::paths::{effective_repo_root, resolve_run_pipeline_path, run_worktree};
use crate::application::scheduler::advance::ready_to_spawn;
use crate::application::scheduler::frontmatter::{
    resolve_completed_frontmatter, resolve_run_variables,
};
use crate::application::scheduler::interpreter::{interpret, SpawnDedup};
use crate::application::scheduler::node_completion::{reevaluate_end, retry_waiting_nodes};
use crate::application::scheduler::with_loop_costs_for_caps;
use crate::domain::scheduler::{LeftToRoute, SchedulerAction};
use crate::domain::stall_cause::{rest_reason, stall_cause};
use crate::domain::{event, projection, run_stall, scheduler, state};
use crate::Runs;
use pdo_pipeline::domain::pipeline;

/// Seconds elapsed since the run's most recent event, or `None` when no event
/// carries a parseable RFC3339 timestamp. The most recent event has the *smallest*
/// age, hence the `min` — the name says `max` because it is the largest timestamp.
pub fn max_event_age_secs(events: &[event::Event]) -> Option<i64> {
    let now = chrono::Utc::now();
    events
        .iter()
        .filter_map(|e| chrono::DateTime::parse_from_rfc3339(&e.ts).ok())
        .map(|t| (now - t.with_timezone(&chrono::Utc)).num_seconds())
        .min()
}

/// Who looks at the Run, which says how soon its end can be read off its
/// routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StallPass {
    /// The start of the daemon: nothing routes any more, so at once.
    Boot,
    /// The daemon at work: the tail of a completion may still be routing, so
    /// only once the Run is idle past the grace.
    Live,
    /// The tail of a completion, done routing (CORE-750): at once, unless a node
    /// that ended meanwhile still has something to start.
    Routed,
}

/// Reconcile a Run at rest: no live node, nothing the scheduler can start, yet
/// still `Running` (CORE-645). One past its end ends. Any other is parked
/// `AwaitingUser` by a `RunInterrupted` that says why, **never `RunFailed`**
/// (ADR-0049: the runtime never declares forfeit of its own initiative).
pub async fn reconcile_run_level_stall(state: &Runs, run_id: &str, pass: StallPass) {
    // Its creation, or what resumes it, is about to start its first nodes.
    if pass == StallPass::Live && state.starts.contains(run_id) {
        return;
    }
    let still = state.hold_still(run_id);
    let Some((events, run_state)) = reload_run_state(state, run_id).await else {
        return;
    };
    if run_state.status != state::RunStatus::Running || run_stall::is_at_work(&run_state) {
        return;
    }

    let pipeline_path = resolve_run_pipeline_path(state, &run_state);
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        return;
    };
    let Ok(parse_result) = pipeline::parse_pipeline(&yaml) else {
        return;
    };
    let pipeline = parse_result.pipeline;
    let vars = resolve_run_variables(&pipeline, &events);
    let artifacts_dir = run_worktree(state, &run_state)
        .join(".pdo")
        .join("artifacts");

    let ready = ready_to_spawn(&pipeline, &run_state, &vars, &artifacts_dir);
    let frontmatter = resolve_completed_frontmatter(&pipeline, &run_state, &artifacts_dir);
    let loop_seed = scheduler::seed_pending_loops(&pipeline, &run_state, &frontmatter, &vars);
    // A Run being advanced is not idle, however old its last event.
    let idle_secs = still.as_ref().and_then(|_| max_event_age_secs(&events));

    // An end that could not be written is tried again at the next sweep: a park
    // would say something else than what happened.
    let at_rest = still.is_some() && run_stall::nothing_moves(&run_state, &ready, &loop_seed);
    let cause = || stall_cause(&pipeline, &run_state, &frontmatter, &vars);
    let stalled = |reason: String| projection::park_payload("run_stalled", &reason, None);
    let left = || {
        let settled = projection::settled_last_first(&run_state, &events);
        scheduler::left_to_route(&pipeline, &run_state, &settled, &frontmatter, &vars)
    };
    let decided = match pass {
        StallPass::Boot | StallPass::Live => None,
        StallPass::Routed if !at_rest => return,
        // A node that ended meanwhile may have yet to route. What it is about to
        // start is no stall, and the park it is about to ask for is the one to
        // write: `run_end::park` then finds it there.
        StallPass::Routed => match left() {
            LeftToRoute::Park(SchedulerAction::Interrupt {
                reason_code,
                message,
                region_id,
                ..
            }) => {
                let region_id = region_id.as_deref();
                Some(projection::park_payload(&reason_code, &message, region_id))
            }
            LeftToRoute::Work | LeftToRoute::Park(_) => return,
            LeftToRoute::Nothing => {
                let reason = rest_reason(&pipeline, &run_state, &frontmatter, &vars);
                Some(stalled(reason))
            }
        },
    };
    // Never with a failed node, whose Run waits for its user instead.
    let may_end = !run_stall::has_failure(&run_state)
        && (pass != StallPass::Live || run_stall::is_past_spawn_grace(idle_secs));
    if at_rest && may_end && reevaluate_end(state, run_id).await {
        return;
    }

    let payload = decided.or_else(|| {
        run_stall::run_stall_reason(&run_state, &ready, &loop_seed, idle_secs, cause).map(stalled)
    });
    let Some(payload) = payload else {
        return;
    };
    let reason = payload["reason"].to_string();
    let last_seen = events.last().and_then(|e| e.id);
    let parked = park_if_unchanged(state, run_id, last_seen, payload).await;
    drop(still);
    if parked {
        warn!("Run {run_id} reconciled to AwaitingUser (interrupted): {reason}");
        // Freed slots: re-drive throttled `waiting` nodes in other runs.
        retry_waiting_nodes(state).await;
    }
}

/// Put a Run at rest back on the wait of a loop its cost cap stops
/// ([`scheduler::refused_loop_at_rest`]), rather than leave it `Running` with nobody
/// at work until the stall is seen. After a completion, its advance released: while
/// another pass still routes the Run, that one looks when it is over.
pub(super) async fn wait_for_a_refused_lap(state: &Runs, run_id: &str) {
    let Some(_still) = state.hold_still(run_id) else {
        return;
    };
    let Some((events, run_state)) = reload_run_state(state, run_id).await else {
        return;
    };
    if run_state.status != state::RunStatus::Running || run_stall::is_at_work(&run_state) {
        return;
    }
    let pipeline_path = resolve_run_pipeline_path(state, &run_state);
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        return;
    };
    let Ok(pipeline) = pipeline::parse_pipeline(&yaml).map(|parsed| parsed.pipeline) else {
        return;
    };
    let mut loops = pipeline.loops.iter();
    if !loops.any(|region| scheduler::region_has_cost_cap(&run_state, region)) {
        return;
    }
    let vars = resolve_run_variables(&pipeline, &events);
    let worktree_dir = run_worktree(state, &run_state);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");
    let ready = ready_to_spawn(&pipeline, &run_state, &vars, &artifacts_dir);
    let frontmatter = resolve_completed_frontmatter(&pipeline, &run_state, &artifacts_dir);
    let loop_seed = scheduler::seed_pending_loops(&pipeline, &run_state, &frontmatter, &vars);
    if !run_stall::nothing_moves(&run_state, &ready, &loop_seed) {
        return;
    }
    let with_costs = with_loop_costs_for_caps(state, &run_state, &events, &pipeline).await;
    let Some(wait) = scheduler::refused_loop_at_rest(&pipeline, &with_costs, &frontmatter, &vars)
    else {
        return;
    };
    let ctx = SpawnContext {
        pipeline: &pipeline,
        run_id,
        pipeline_path: &pipeline_path,
        worktree_dir: &worktree_dir,
        artifacts_dir: &artifacts_dir,
        resolved_vars: &vars,
        repo_root: &effective_repo_root(state, &run_state),
    };
    interpret(state, &ctx, &run_state, SpawnDedup::InternalOnly, 1, &wait).await;
}

/// Park the Run on `payload`, unless its log moved on since `last_seen`, its
/// last event when the reason was found: a ▶ launched a node, or a pause came.
/// Returns whether it did.
async fn park_if_unchanged(
    state: &Runs,
    run_id: &str,
    last_seen: Option<i64>,
    payload: serde_json::Value,
) -> bool {
    // Held from this read to the write: no launch and no pause in between.
    let _end_held = state.hold_end().await;
    let now = match load_events(state, run_id).await {
        Ok(events) => events.last().and_then(|e| e.id),
        Err(e) => {
            error!("run {run_id} not parked, its log unread: {e}");
            return false;
        }
    };
    if now != last_seen {
        return false;
    }
    let run_interrupted = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::RunInterrupted,
        node_id: None,
        iter: None,
        payload: Some(payload),
    };
    if let Err(e) = append_event(state, &run_interrupted).await {
        error!("reconcile_run_level_stall: failed to park run {run_id}: {e}");
        return false;
    }
    true
}
