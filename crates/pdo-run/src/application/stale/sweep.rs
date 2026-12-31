//! One liveness sweep over every live Run (a transition of the daemon).

use std::path::Path;
use std::sync::Arc;

use tracing::{error, info, warn};

use crate::application::complete_node::complete_node_iteration;
use crate::application::complete_node::CompletionAttempt;
use crate::application::complete_node::CompletionSource;
use crate::application::events::append_event;
use crate::application::events::load_events;
use crate::application::events::load_live_run_ids;
use crate::application::node::launch::find_launch_harness;
use crate::application::node::launch::find_launch_session_id;
use crate::application::node::launch::node_run_isolation;
use crate::application::node::reap::reap_node_session;
use crate::application::paths::resolve_run_pipeline_path;
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::application::scheduler::stall::{reconcile_run_level_stall, StallPass};
use crate::application::stale::death_probe::gather_session_death_diagnostics;
use crate::application::stale::detector as stale_detector;
use crate::application::stale::restart_race::restarted_since_snapshot;
use crate::application::supervision::run_isolated;
use crate::domain::{projection, state};
use crate::Runs;
use pdo_runner::application::sessions::Sessions;

/// Run one stale-detection sweep under panic isolation. The ~30 s background loop
/// *and* the [`DaemonHandle::run_stale_detection_tick`] test seam both go through
/// here, so a single stray panic cannot silently disable stall / idle /
/// session-death detection daemon-wide.
pub async fn run_stale_detection_supervised(state: &Arc<Runs>) {
    let sweep_state = state.clone();
    run_isolated("stale detector", async move {
        run_stale_detection(&sweep_state).await
    })
    .await;
}

/// Sweep-time [`stale_detector::NodeProbes`] adapter: binds one running node's session (the Runner's)
/// and filesystem context so [`stale_detector::assess_node`] can run the whole
/// detection pipeline with real I/O injected. Every method MUST stay a
/// side-effect-free read; the sweep performs the reap/spawn side effects itself.
pub struct SweepNodeProbes<'a> {
    sessions: &'a dyn Sessions,
    session_name: &'a str,
    working_dir: &'a Path,
    /// The transcript store root: the sandboxed Run's staged home while it is live,
    /// the host root otherwise. The encoded cwd segment is still derived from
    /// `working_dir`, the single source of truth, never re-encoded here.
    projects_root: &'a Path,
    /// The agent session id this iteration was launched with, from its latest
    /// `NodeStarted` payload. `Some` ⇒ resolve the transcript by identity; `None`
    /// (a legacy row, a script node) ⇒ the newest-mtime fallback.
    session_id: Option<&'a str>,
    /// The node's frozen-at-spawn harness. Transcript resolution dispatches on it,
    /// so this adapter never applies claude's resolution to a foreign harness.
    harness: &'a str,
    pipeline_path: &'a Path,
    artifacts_dir: &'a Path,
    run_id: &'a str,
    node_id: &'a str,
    iter: i64,
    running: &'a [(String, i64)],
}

impl stale_detector::NodeProbes for SweepNodeProbes<'_> {
    fn session_alive(&self) -> bool {
        !self.sessions.session_dead(self.session_name)
    }

    fn transcript_tail(&self) -> Option<stale_detector::TranscriptTail> {
        // Dispatch to the resolved harness's own implementation: a data-declared
        // harness resolves `None` and no tail is read.
        pdo_harness::adapters::transcripts::resolve_transcript(
            self.harness,
            self.projects_root,
            self.working_dir,
            self.session_id,
        )
        .as_deref()
        .and_then(stale_detector::read_transcript_tail)
    }

    fn outputs_valid(&self) -> bool {
        stale_detector::validate_outputs(
            self.pipeline_path,
            self.node_id,
            self.iter,
            self.artifacts_dir,
        )
    }

    fn capture_pane(&self) -> Option<String> {
        self.sessions.capture(self.session_name)
    }

    fn session_closed_at(&self) -> Option<std::time::SystemTime> {
        self.sessions.session_closed_at(self.session_name)
    }

    fn session_death_diagnostics(&self) -> stale_detector::SessionDeathDiagnostics {
        gather_session_death_diagnostics(
            self.sessions,
            self.run_id,
            self.node_id,
            self.iter,
            self.running,
        )
    }
}

// Takes `&Arc<Runs>`, not `&Runs`: the turn-end arm calls the shared
// node-completion body, whose detached tail must own a clone of the state that
// outlives this sweep.
pub async fn run_stale_detection(state: &Arc<Runs>) {
    // Record liveness at sweep START: a wedged sweep then freezes the value while an
    // isolated panic has already advanced it, so `/stale/health` answers "is the
    // sweep loop alive?".
    state.last_stale_tick_ms.store(
        chrono::Utc::now().timestamp_millis(),
        std::sync::atomic::Ordering::Relaxed,
    );

    // One-shot poison pill. Checked *after* the heartbeat, so a test can assert
    // liveness advanced through a panicking sweep.
    if state
        .panic_on_stale_sweep
        .swap(false, std::sync::atomic::Ordering::Relaxed)
    {
        panic!("PDO_DEBUG_PANIC_STALE fault injection (#251)");
    }

    let run_ids = match load_live_run_ids(state).await {
        Ok(ids) => ids,
        Err(e) => {
            warn!("Stale detector: failed to load the live runs: {e}");
            return;
        }
    };

    let runner = state.runner();
    let now = std::time::SystemTime::now();

    // Recomputed each sweep, so a node leaving the live set drops out naturally.
    // Published to the `blocked_on_limit` gauge after the loop.
    let mut blocked_on_limit_count: i64 = 0;

    // Resolved ONCE PER SWEEP, not at boot, so ticking the box takes effect within
    // one sweep interval with no restart — and one read per sweep, not one per node.
    // A DB read error degrades the *stored* tier to unset, never to an assumed "on":
    // guessing "on" would take a terminal action nobody asked for.
    let autocomplete_turn_end = stale_detector::autocomplete_turn_end_with(
        state
            .settings
            .defaults()
            .await
            .and_then(|c| c.autocomplete_turn_end),
    );

    for run_id in &run_ids {
        let events = match load_events(state, run_id).await {
            Ok(e) => e,
            Err(_) => continue,
        };
        let run_state = match projection::project(&events) {
            Some(s) => s,
            None => continue,
        };

        if run_state.status != state::RunStatus::Running
            && run_state.status != state::RunStatus::AwaitingUser
        {
            continue;
        }

        let run_dir = crate::application::paths::run_dir(state, &run_state);
        let worktree_dir = crate::application::paths::run_worktree(state, &run_state);
        let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");
        let pipeline_path = resolve_run_pipeline_path(state, &run_state);

        // The staged home while a sandboxed Run is live, the host root otherwise.
        // The per-node encoded dirname is still derived from the node's
        // `working_dir` inside the probe; this seam only swaps the base.
        // HOME absent must NOT abort the sweep, unlike the sandbox prep at create:
        // the Runner degrades to the host root and logs.
        // `copilot` resolves from the host journal; `pi` from the sandbox-aware store
        // (#708). Picked per node below by the frozen harness
        // (`HarnessStores::root_for`).
        let pdo_runner::application::sandboxes::TranscriptLocations {
            projects_root,
            stores,
            ignores_config_dirs,
        } = runner.transcript_locations(run_id, !run_state.sandbox.is_off());

        // The laps holding a session: the running ones, and the ones whose
        // agent waits in its session for its user, probed for death only.
        let holding = stale_detector::session_holding_nodes(&events, &run_state);
        let running: Vec<(String, i64)> = holding
            .iter()
            .map(|(node_id, iter, _)| (node_id.clone(), *iter))
            .collect();
        for (node_id, iter, awaiting_user) in &holding {
            // #653/ADR-0060: the sweep probes where the NodeRun actually works —
            // its frozen isolation, not a type that no longer implies a directory.
            let working_dir = if node_run_isolation(&events, &run_state, node_id, *iter) {
                crate::application::paths::sub_worktree(state, &run_state, node_id, *iter)
            } else {
                let folder = run_state.session_folder().unwrap_or(&worktree_dir);
                folder.to_path_buf()
            };

            let session_name =
                pdo_session::domain::names::node_session_name(run_id, node_id, *iter);

            // The session id this iteration was launched with, so the probe resolves
            // the transcript by identity. `None` ⇒ legacy newest-mtime pick.
            let launch_session_id = find_launch_session_id(&events, node_id, *iter);

            // The node's FROZEN-at-spawn harness (ADR-0046), never the current YAML.
            // Every capability — transcript resolution, turn-end, usage-limit —
            // dispatches on this name, so the sweep never reads another harness's
            // store with claude's parser.
            let node_harness = find_launch_harness(&events, node_id, *iter)
                .unwrap_or_else(|| pdo_harness::registry::CLAUDE.to_string());

            // The store ROOT is the resolved harness's own; the per-harness
            // `resolve_transcript` joins the right leaf.
            // API 0.8: a node given a `CLAUDE_CONFIG_DIR` writes its transcripts
            // under it — its liveness is read there.
            let claude_root =
                crate::application::node::launch::find_launch_claude_root(&events, node_id, *iter)
                    .filter(|_| !ignores_config_dirs)
                    .unwrap_or_else(|| projects_root.clone());
            let node_store_root: &Path = stores.root_for(&node_harness, &claude_root);

            // CORE-400: what the dialog watch forgot in a restart of the daemon.
            crate::application::harness_dialog::rewatch(
                state.dialog_watch(),
                &events,
                &run_state,
                crate::domain::attempt::current_key(&events, run_id, node_id, *iter),
                &session_name,
                &node_harness,
                now,
            );

            let probes = SweepNodeProbes {
                sessions: runner,
                session_name: &session_name,
                working_dir: &working_dir,
                projects_root: node_store_root,
                session_id: launch_session_id.as_deref(),
                harness: &node_harness,
                pipeline_path: &pipeline_path,
                artifacts_dir: &artifacts_dir,
                run_id,
                node_id,
                iter: *iter,
                running: &running,
            };

            let assessment = stale_detector::assess_node(
                &probes,
                &events,
                run_id,
                node_id,
                *iter,
                now,
                // A turn that ended on a question to the user never completes it,
                // nor does any turn a session.
                autocomplete_turn_end && !awaiting_user && run_state.session.is_none(),
                &node_harness,
            );

            if assessment.blocked_on_limit {
                blocked_on_limit_count += 1;
            }
            // A restart of this iteration since the snapshot: the death is its kill (restart_race).
            if assessment.detection == stale_detector::Detection::SessionDied
                && restarted_since_snapshot(state, &events, run_id, node_id, *iter).await
            {
                continue;
            }

            for event in &assessment.events {
                // `append_event` re-validates against the freshly projected state, so
                // a node that terminated organically since this loop's snapshot never
                // receives a late NodeFailed.
                if let Err(e) = append_event(state, event).await {
                    error!("Stale detector: failed to append event: {e}");
                }
            }

            // CORE-495 / CORE-498: the agent's turn, on a node left running by
            // its assessment — a resumed turn lifts its `turn_ended` wait, a
            // turn end no hook reports declares it.
            if assessment.detection == stale_detector::Detection::Ok {
                super::turn_end_wait::follow_turn(
                    state,
                    &probes,
                    &events,
                    &run_state,
                    (node_id, *iter, *awaiting_user),
                    &node_harness,
                    now,
                )
                .await;
            }

            match assessment.detection {
                stale_detector::Detection::SessionDied => {
                    let diag = assessment.session_death_diagnostics.unwrap_or_default();
                    info!(
                        "Stale detector: node {node_id} in run {run_id} — session died \
                         (tmux_server_alive={:?}, correlated_deaths={}, \
                         mem_available_kb={:?}, swap_free_kb={:?})",
                        diag.tmux_server_alive,
                        diag.correlated_deaths,
                        diag.mem_available_kb,
                        diag.swap_free_kb,
                    );
                    // The session is already gone; reaping captures whatever remains
                    // and is a no-op otherwise. Its slot is freed, so re-drive
                    // throttled `waiting` nodes.
                    reap_node_session(
                        state,
                        &run_dir,
                        run_id,
                        node_id,
                        *iter,
                        !run_state.sandbox.is_off(),
                    );
                    retry_waiting_nodes(state).await;
                }
                stale_detector::Detection::TurnEnded => {
                    // #469 §3: complete through the SAME body `POST …/done`
                    // runs, not by appending a terminal event here. On a
                    // isolated node a bare append would record a
                    // `Completed` whose commit stayed on `pdo/sub-…`, leaving the
                    // downstream with nothing — the exact defect of the old
                    // observe-only design's `Act` half.
                    match complete_node_iteration(
                        state,
                        run_id.clone(),
                        node_id.clone(),
                        *iter,
                        CompletionSource::TurnEnded,
                    )
                    .await
                    {
                        // Reads the VARIANT, never the status, so a change to the
                        // wire status cannot silently reroute this.
                        CompletionAttempt::Completed => info!(
                            "Stale detector: node {node_id} in run {run_id} — agent finished its \
                             turn without signalling; auto-completed (#469)"
                        ),
                        noop @ CompletionAttempt::NoOp { .. } => info!(
                            "Stale detector: node {node_id} in run {run_id} — turn ended but \
                             auto-completion was a legal no-op: {}",
                            noop.reason()
                        ),
                        refused @ CompletionAttempt::Refused { .. } => warn!(
                            "Stale detector: node {node_id} in run {run_id} — turn ended but \
                             auto-completion was refused: {}",
                            refused.reason()
                        ),
                    }
                }
                stale_detector::Detection::Ok => {}
            }
        }

        // After node-level detection a run may have no live node and nothing
        // schedulable. Re-reads fresh state so it observes any failure appended above.
        //
        // Safe under a turn-end auto-completion whose detached tail has not yet
        // spawned the successor: both the end of the Run and a park with no node
        // to blame wait for `idle_secs >= SPAWN_STALL_GRACE_SECS`, which the
        // `NodeAutoCompleted` just appended resets to ~0, and for no one to be
        // advancing the Run.
        reconcile_run_level_stall(state, run_id, StallPass::Live).await;
    }

    // Recomputed from scratch each sweep, so a node that completed since the last
    // one simply isn't recounted — no stale set to prune.
    state
        .blocked_on_limit
        .store(blocked_on_limit_count, std::sync::atomic::Ordering::Relaxed);
}
