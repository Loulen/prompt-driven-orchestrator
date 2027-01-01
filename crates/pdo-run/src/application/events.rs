//! A Run's log as the use cases read and write it: append (with the terminal
//! merge-back), emit the scheduler's actions, load and project.

use std::collections::HashSet;

use anyhow::Result;
use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::error;

use crate::application::append_event::Appended;
use crate::application::sandbox as run_sandbox;
use crate::domain::scheduler;
use crate::domain::session_run::scope::Sessions;
use crate::domain::{event, projection, state};
use crate::Runs;

/// Append an event through the run context's use case (guarded, stored, then
/// published on the bus), without the terminal merge-back of [`append_event`]:
/// what `spawn_node` appends is never terminal.
pub async fn append_event_with(run: &Runs, event: &event::Event) -> Result<Appended> {
    run.append_event().execute(event).await
}

/// [`append_event_with`], plus the terminal merge-back — the name every
/// in-process caller uses.
///
/// It is also the single chokepoint for the terminal `merge_back`, the
/// terminal Purge des caches and the Ménage de fin de Run: every emitter of the four terminal Run events
/// funnels through here. After a SUCCESSFUL terminal append, a sandboxed Run's staged
/// transcripts are merged into `~/.claude/projects/` so cost + stale-detection see
/// them once the staging is purged. The walk runs detached, so it never adds latency
/// or a failure mode to the terminal transition; it is idempotent, so a double-fire
/// is safe.
pub async fn append_event(state: &Runs, event: &event::Event) -> Result<Appended> {
    let appended = append_event_with(state, event).await?;
    after_append(state, event).await;
    Ok(appended)
}

/// [`append_event`], for an event decided on `read`, the Run's log: a no-op,
/// with nothing behind it, when another writer appended to it since.
pub async fn append_event_after(
    state: &Runs,
    event: &event::Event,
    read: &[event::Event],
) -> Result<Appended> {
    let Some(last) = read.last().and_then(|e| e.id) else {
        return append_event(state, event).await;
    };
    let appended = state.append_event().execute_after(event, last).await?;
    if appended == Appended::Written {
        after_append(state, event).await;
    }
    Ok(appended)
}

/// What follows an event of the log ([`append_event`]).
async fn after_append(state: &Runs, event: &event::Event) {
    if matches!(
        event.kind,
        event::EventKind::RunCompleted
            | event::EventKind::RunFailed
            | event::EventKind::RunSkipped
            | event::EventKind::RunHalted
    ) {
        run_sandbox::merge_back_best_effort(state, &event.run_id).await;
        // The one durable action the runtime takes of itself (ADR draft « le
        // runtime purge les caches de build d'un Run terminé »): detached too.
        crate::application::purge_caches::purge_on_terminal(state, &event.run_id).await;
        // ADR-0136: what the Run left running on its Runner stops, its
        // Pipeline Manager aside. Detached too.
        crate::application::end_of_run::tidy_on_terminal(state, &event.run_id).await;
        // Its Secrets confiés do not outlive it, archived or not.
        crate::application::run_secrets::erase_on_end(state, &event.run_id).await;
    }
    // ADR-0133: the Point de reprise of a Run on a provided Runner, pushed at
    // each turn end of a node, deleted at the Run's end (at its archive for a
    // session ended while set aside). Both detached.
    match event.kind {
        event::EventKind::NodeAwaitingUser => {
            crate::application::resume_point::push_on_turn_end(state, event).await;
        }
        event::EventKind::RunCompleted
        | event::EventKind::RunFailed
        | event::EventKind::RunSkipped
        | event::EventKind::RunHalted
        | event::EventKind::RunArchived => {
            crate::application::resume_point::delete_on_end(state, event).await;
        }
        _ => {}
    }
}

/// Whether a run_id has been tombstoned by forget (ADR-0024).
pub async fn run_is_forgotten(runs: &Runs, run_id: &str) -> Result<bool> {
    runs.store.is_forgotten(run_id).await
}

pub async fn emit_run_event(
    state: &Runs,
    run_id: &str,
    kind: event::EventKind,
    payload: Option<serde_json::Value>,
) {
    let event = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind,
        node_id: None,
        iter: None,
        payload,
    };
    if let Err(e) = append_event(state, &event).await {
        error!("failed to append {:?}: {e}", event.kind);
    }
}

/// The event that opens the lap `iter` of the loop `loop_node_id`.
pub(crate) fn loop_iter_started(
    run_id: &str,
    loop_node_id: &str,
    iter: i64,
    max_iter: i64,
) -> event::Event {
    event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::LoopIterStarted,
        node_id: None,
        iter: None,
        payload: Some(serde_json::json!({
            "loop_node_id": loop_node_id,
            "iter": iter,
            "max_iter": max_iter,
        })),
    }
}

pub async fn emit_loop_action(state: &Runs, run_id: &str, action: &scheduler::SchedulerAction) {
    match action {
        scheduler::SchedulerAction::LoopIterStarted {
            loop_node_id,
            iter,
            max_iter,
        } => {
            let opened = loop_iter_started(run_id, loop_node_id, *iter, *max_iter);
            emit_run_event(state, run_id, opened.kind, opened.payload).await;
        }
        scheduler::SchedulerAction::LoopBreakReceived { loop_node_id } => {
            emit_run_event(
                state,
                run_id,
                event::EventKind::LoopBreakReceived,
                Some(serde_json::json!({
                    "loop_node_id": loop_node_id,
                })),
            )
            .await;
        }
        scheduler::SchedulerAction::LoopMaxReached {
            loop_node_id,
            max_iter,
        } => {
            emit_run_event(
                state,
                run_id,
                event::EventKind::LoopMaxReached,
                Some(serde_json::json!({
                    "loop_node_id": loop_node_id,
                    "max_iter": max_iter,
                })),
            )
            .await;
        }
        scheduler::SchedulerAction::LoopDone { loop_node_id } => {
            emit_run_event(
                state,
                run_id,
                event::EventKind::LoopDone,
                Some(serde_json::json!({
                    "loop_node_id": loop_node_id,
                })),
            )
            .await;
        }
        _ => {}
    }
}

pub async fn emit_collection_action(
    state: &Runs,
    run_id: &str,
    action: &scheduler::SchedulerAction,
) {
    match action {
        scheduler::SchedulerAction::CollectionStarted { .. } => {
            emit_run_event(
                state,
                run_id,
                event::EventKind::CollectionStarted,
                scheduler::collection_started_payload(action),
            )
            .await;
        }
        scheduler::SchedulerAction::CollectionEmpty { region_id } => {
            emit_run_event(
                state,
                run_id,
                event::EventKind::CollectionEmpty,
                Some(serde_json::json!({
                    "region_id": region_id,
                })),
            )
            .await;
        }
        scheduler::SchedulerAction::CollectionDone { region_id } => {
            emit_run_event(
                state,
                run_id,
                event::EventKind::CollectionDone,
                Some(serde_json::json!({
                    "region_id": region_id,
                })),
            )
            .await;
        }
        _ => {}
    }
}

/// Every event of `run_id`, in append order.
pub async fn load_events(runs: &Runs, run_id: &str) -> Result<Vec<event::Event>> {
    runs.store.events(run_id).await
}

/// The id of every Run of the log, newest first.
pub async fn load_all_run_ids(runs: &Runs) -> Result<Vec<String>> {
    runs.store.run_ids(Sessions::Shown).await
}

/// The id of every archived Run, off the Résumés (ADR-0084); none when they
/// cannot be read: the caller then looks at every Run.
pub async fn archived_run_ids(runs: &Runs) -> HashSet<String> {
    let summaries = runs
        .store
        .summaries(Sessions::Shown)
        .await
        .unwrap_or_default();
    summaries
        .into_iter()
        .filter(|s| s.status == state::RunStatus::Archived)
        .map(|s| s.run_id)
        .collect()
}

/// The id of every live Run, newest first, off the Résumés (ADR-0084): the
/// only Runs that may hold a session, wait for a slot or go stale.
pub async fn load_live_run_ids(runs: &Runs) -> Result<Vec<String>> {
    runs.store.live_run_ids(Sessions::Shown).await
}

/// Reload events and re-project the run state; `None` (logged) when the log
/// cannot be read or holds no started Run.
pub async fn reload_run_state_with(
    runs: &Runs,
    run_id: &str,
) -> Option<(Vec<event::Event>, state::RunState)> {
    let events = match load_events(runs, run_id).await {
        Ok(e) => e,
        Err(e) => {
            error!("reload_run_state: failed to load events for {run_id}: {e}");
            return None;
        }
    };
    let run_state = projection::project(&events)?;
    Some((events, run_state))
}

/// Reload events and re-project the run state.
///
/// Use after appending events inside a multi-pass dispatch so the next pass
/// observes the projection it would produce on the next tick. Without this,
/// flags like `loop_states[id].break_received` stay stale within the function
/// and downstream evaluators take decisions on stale state.
pub async fn reload_run_state(
    state: &Runs,
    run_id: &str,
) -> Option<(Vec<event::Event>, state::RunState)> {
    reload_run_state_with(state, run_id).await
}

/// Load a Run's events and project its state, or hand back the `Response` the
/// caller must return: `500 text/plain` on a DB failure, `404 text/plain` when
/// the projection is `None`.
///
/// The 404-preserving half of the pair it sits next to. `reload_run_state_with`
/// (just above) collapses both failure modes into an `Option` — logging the
/// `Err` and dropping the Err/None distinction — because its callers only ask
/// "is there state to advance?". This one keeps `Err` and `None` apart and maps
/// each to its own status, because its callers are HTTP surfaces that owe the
/// client a code. Do NOT rewrite either as a wrapper of the other: the merge
/// would throw away exactly the information each keeps for its own callers.
///
/// `None` means one of two things, both "there is no such Run": an empty log,
/// or a log carrying no `RunStarted` — an invalid fragment, e.g. an event
/// appended after a forget (`event_log.rs`, #328). Either way `404` is the
/// right answer; a Run that exists always has its `RunStarted` first.
///
/// `Box<Response>` rather than `Response`: `size_of::<Response>()` is 128, exactly
/// the `clippy::result_large_err` threshold, and CI runs `-D warnings`.
///
/// **Opt-in per call site, never a global preamble.** Several load-and-project
/// blocks deliberately do NOT route here, and folding them in would silently change
/// a wire contract: the ones wanting the raw `Option<RunState>` because their guard
/// maps `None -> Allow`; the sandbox probes, which treat `Err` and `None` alike as
/// "no container to kill"; and the quasi-twins answering a different shape (`404`-in-JSON,
/// `get_run_events`'s `200 []` for an unknown run, the bulk-projecting filter loops).
///
/// Do NOT absorb the `410` tombstone check either: ADR-0024 §3 places that gate at
/// exactly three boundaries, and folding it in would flip every GET reaching here
/// from `404` to `410`.
pub async fn load_projected(
    state: &Runs,
    run_id: &str,
) -> Result<(Vec<event::Event>, state::RunState), Box<Response>> {
    let events = match load_events(state, run_id).await {
        Ok(e) => e,
        Err(e) => {
            // Error bodies are JSON, so a front `.catch(() => null)` on
            // `resp.json()` can read the reason instead of swallowing text.
            return Err(Box::new(
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": format!("error: {e}") })),
                )
                    .into_response(),
            ));
        }
    };
    match projection::project(&events) {
        Some(run_state) => Ok((events, run_state)),
        None => Err(Box::new(
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "run not found" })),
            )
                .into_response(),
        )),
    }
}
