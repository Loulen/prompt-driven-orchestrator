//! The scheduler after a node's completion, and the retry of the nodes the
//! session cap holds `waiting`.

use tracing::warn;

use crate::application::events::load_live_run_ids;
use crate::application::events::reload_run_state;
use crate::application::node::spawn::{SpawnContext, SpawnOutcome};
use crate::application::paths::effective_repo_root;
use crate::application::paths::resolve_pipeline_path;
use crate::application::paths::resolve_run_pipeline_path;
use crate::application::paths::run_scoped_pipeline_path;
use crate::application::scheduler::frontmatter::resolve_completed_frontmatter;
use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::application::scheduler::frontmatter::resolve_source_frontmatter;
use crate::application::scheduler::interpreter::{ActionOutcome, SpawnDedup};
use crate::application::scheduler::lap_release::release_the_lap;
use crate::application::scheduler::{advance as run_advance, interpreter as scheduler_interpreter};
use crate::domain::scheduler;
use crate::domain::scheduler::dispatcher as scheduler_dispatcher;
use crate::domain::{event, state};
use crate::Runs;
use pdo_pipeline::domain::pipeline;

pub async fn handle_node_completion(
    state: &Runs,
    run_state: &state::RunState,
    run_id: &str,
    completed_node_id: &str,
    events: &[event::Event],
) {
    let repo_root = effective_repo_root(state, run_state);
    let pipeline_path = {
        let run_scoped =
            run_scoped_pipeline_path(&crate::application::paths::run_dir(state, run_state));
        if run_scoped.exists() {
            run_scoped
        } else {
            resolve_pipeline_path(&repo_root, &run_state.pipeline_name)
        }
    };
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        return;
    };
    let Ok(parse_result) = pipeline::parse_pipeline(&yaml) else {
        return;
    };

    let pipeline = parse_result.pipeline;

    let worktree_dir = crate::application::paths::run_worktree(state, run_state);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");

    let resolved_vars = resolve_run_variables(&pipeline, events);

    let source_iter = run_state
        .nodes
        .get(completed_node_id)
        .map(|n| n.iter)
        .unwrap_or(1);
    let frontmatter_fields =
        resolve_source_frontmatter(&pipeline, completed_node_id, source_iter, &artifacts_dir);

    // Per-node frontmatter for EVERY completed producer, not just the source: it is
    // what lets convergence suppression (ADR-0011) re-evaluate upstream conditional
    // edges and avoid a silent stall at a `Merge` fed by a suppressed branch.
    let frontmatter_by_node = resolve_completed_frontmatter(&pipeline, run_state, &artifacts_dir);

    // The Coût de boucle is the scheduler's input for a capped region.
    let scheduler_state =
        super::with_loop_costs_for_caps(state, run_state, events, &pipeline).await;
    let actions = scheduler::evaluate_outgoing_edges_full(
        &pipeline,
        &scheduler_state,
        completed_node_id,
        &resolved_vars,
        &frontmatter_fields,
        &frontmatter_by_node,
    );

    let spawn_ctx = SpawnContext {
        pipeline: &pipeline,
        run_id,
        pipeline_path: &pipeline_path,
        worktree_dir: &worktree_dir,
        artifacts_dir: &artifacts_dir,
        resolved_vars: &resolved_vars,
        repo_root: &repo_root,
    };

    // Pass 1 runs on the caller's `run_state` snapshot under `InternalOnly`: the
    // completion path applies NO scheduler-side dedup, because a same-iter-live
    // spawn is a legal restart inside `spawn_node`'s own guard.
    for action in &actions {
        match scheduler_interpreter::interpret(
            state,
            &spawn_ctx,
            run_state,
            SpawnDedup::InternalOnly,
            source_iter,
            action,
        )
        .await
        {
            // A terminal action unwinds the WHOLE driver, not just this loop.
            ActionOutcome::Completed
            | ActionOutcome::Halted { .. }
            | ActionOutcome::Interrupted { .. } => return,
            // `SpawnSkipped` is unreachable under `InternalOnly`.
            ActionOutcome::Spawned { .. }
            | ActionOutcome::Progressed
            | ActionOutcome::SpawnSkipped { .. } => {}
        }
    }

    if release_the_lap(state, &spawn_ctx, completed_node_id, source_iter).await {
        return;
    }
    settle_loops_collections_and_end(state, &spawn_ctx, source_iter).await;
}

/// The structures a settled node may close, evaluated on a fresh projection:
/// the body of each legacy `loop` node, the barrier of each `collection`
/// region, then the end of the Run (ADR-0086). The tail of a node's completion,
/// and of a pruning (a pruned member settles a lap like a completed one).
pub(super) async fn settle_loops_collections_and_end(
    state: &Runs,
    ctx: &SpawnContext<'_>,
    source_iter: i64,
) {
    let (pipeline, run_id) = (ctx.pipeline, ctx.run_id);
    let (pipeline_path, worktree_dir, artifacts_dir, repo_root) = (
        ctx.pipeline_path,
        ctx.worktree_dir,
        ctx.artifacts_dir,
        ctx.repo_root,
    );
    // Pass 1 may have appended events (e.g. LoopBreakReceived). Re-project, or
    // `evaluate_loop_body_completion` races its own predecessors and advances the
    // loop one extra iteration after a break.
    let Some((fresh_events, fresh_run_state)) = reload_run_state(state, run_id).await else {
        return;
    };
    let fresh_resolved_vars = resolve_run_variables(pipeline, &fresh_events);
    let fresh_spawn_ctx = SpawnContext {
        pipeline,
        run_id,
        pipeline_path,
        worktree_dir,
        artifacts_dir,
        resolved_vars: &fresh_resolved_vars,
        repo_root,
    };

    // The barrier's exit may be a convergence: its other branches are read
    // resolved off every completed producer's frontmatter (ADR-0082).
    let fresh_frontmatter_by_node =
        resolve_completed_frontmatter(pipeline, &fresh_run_state, artifacts_dir);
    // A loop or a barrier that reaches `End` ends the Run like an ordinary edge:
    // not over a node it launches itself, nor over a deferred `reason:`.
    let defer_end = |actions| {
        scheduler::defer_end_for_started_nodes(
            pipeline,
            &fresh_run_state,
            actions,
            &fresh_frontmatter_by_node,
            &fresh_resolved_vars,
        )
    };

    for loop_node in pipeline
        .nodes
        .iter()
        .filter(|n| n.node_type == pipeline::NodeType::Loop)
    {
        let loop_actions = defer_end(scheduler::evaluate_loop_body_completion(
            pipeline,
            &fresh_run_state,
            &loop_node.id,
            &fresh_resolved_vars,
        ));
        // Pass 2 runs on the reloaded `fresh_run_state`. `source_iter` is irrelevant
        // here (SwitchRouted is never produced) and is forwarded verbatim.
        for action in &loop_actions {
            match scheduler_interpreter::interpret(
                state,
                &fresh_spawn_ctx,
                &fresh_run_state,
                SpawnDedup::InternalOnly,
                source_iter,
                action,
            )
            .await
            {
                ActionOutcome::Completed
                | ActionOutcome::Halted { .. }
                | ActionOutcome::Interrupted { .. } => return,
                ActionOutcome::Spawned { .. }
                | ActionOutcome::Progressed
                | ActionOutcome::SpawnSkipped { .. } => {}
            }
        }
    }

    for region in pipeline
        .loops
        .iter()
        .filter(|r| r.kind == pipeline::LoopKind::Collection)
    {
        let collection_actions = defer_end(scheduler::evaluate_collection_barrier(
            pipeline,
            &fresh_run_state,
            region,
            &fresh_frontmatter_by_node,
            &fresh_resolved_vars,
        ));
        for action in &collection_actions {
            match scheduler_interpreter::interpret(
                state,
                &fresh_spawn_ctx,
                &fresh_run_state,
                SpawnDedup::InternalOnly,
                source_iter,
                action,
            )
            .await
            {
                ActionOutcome::Completed
                | ActionOutcome::Halted { .. }
                | ActionOutcome::Interrupted { .. } => return,
                ActionOutcome::Spawned { .. }
                | ActionOutcome::Progressed
                | ActionOutcome::SpawnSkipped { .. } => {}
            }
        }
    }

    // ADR-0086: this completion may be the one a Run past `End` waits for —
    // the last started node of a Run that waits for them, or a node launched
    // after the Run went past `End`, which re-opened it.
    reevaluate_end(state, run_id).await;
}

/// Evaluate the end of a Run again (ADR-0086), on its state as it is now:
/// once no started node is alive, a Run whose routing went past `End` ends
/// (`Complete`, or `Halt` for an edge into `End` with a `reason:`), and so does
/// one without `End` whose nodes are all done. Called after a node completes,
/// after a node is stopped (the gestures that can leave the last started node of
/// a Run past `End` settled), and on a Run found at rest (CORE-645).
///
/// Returns whether the Run was past its end, written or not: what follows is
/// then this end, never a wait for the user.
pub async fn reevaluate_end(state: &Runs, run_id: &str) -> bool {
    let Some((events, run_state)) = reload_run_state(state, run_id).await else {
        return false;
    };
    if run_state.status != state::RunStatus::Running {
        return false;
    }
    let repo_root = effective_repo_root(state, &run_state);
    let pipeline_path = resolve_run_pipeline_path(state, &run_state);
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        return false;
    };
    let Ok(parse_result) = pipeline::parse_pipeline(&yaml) else {
        return false;
    };
    let pipeline = parse_result.pipeline;
    let worktree_dir = crate::application::paths::run_worktree(state, &run_state);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");
    let frontmatter = resolve_completed_frontmatter(&pipeline, &run_state, &artifacts_dir);
    let vars = resolve_run_variables(&pipeline, &events);
    let Some(action) = scheduler::end_reached_action(&pipeline, &run_state, &frontmatter, &vars)
    else {
        let expected = run_advance::current_node_ids(&pipeline, &run_state);
        let is_done = run_advance::should_complete_run(&run_state, &expected, false);
        run_advance::maybe_complete_run(state, run_id, &expected, &run_state, false).await;
        return is_done;
    };
    let spawn_ctx = SpawnContext {
        pipeline: &pipeline,
        run_id,
        pipeline_path: &pipeline_path,
        worktree_dir: &worktree_dir,
        artifacts_dir: &artifacts_dir,
        resolved_vars: &vars,
        repo_root: &repo_root,
    };
    let _ = scheduler_interpreter::interpret(
        state,
        &spawn_ctx,
        &run_state,
        SpawnDedup::InternalOnly,
        1,
        &action,
    )
    .await;
    true
}

/// The single-pass advancement tick owned by [`run_advance::advance_run`],
/// outside any reset of the Run. Never call it from a completion's tail, which
/// holds the Run's advance already.
pub async fn spawn_ready_after_event(state: &Runs, run_id: &str) -> Vec<run_advance::Launch> {
    let _advance = state.begin_advance(run_id).await;
    run_advance::advance_run(state, run_id).await
}

/// Re-drive nodes throttled into `waiting` by the session cap, across *all* runs.
///
/// Called whenever a slot may have freed. The cap is daemon-wide, so a slot freed
/// in one Run can let a `waiting` node in a *different* Run start — hence the scan
/// over every live run. `spawn_node` re-checks admission per node, so a node that still
/// can't get a slot simply stays `waiting`.
pub async fn retry_waiting_nodes(state: &Runs) {
    let run_ids = match load_live_run_ids(state).await {
        Ok(ids) => ids,
        Err(e) => {
            warn!("retry_waiting_nodes: failed to load the live runs: {e}");
            return;
        }
    };
    for run_id in run_ids {
        retry_waiting_nodes_of(state, &run_id, &[]).await;
    }
}

/// Ask a session slot again for the `waiting` nodes of `run_id` alone, but for
/// the `(node, lap)` pairs of `except`, and return what it tried to launch.
///
/// For a command that brings a Run back, the sweep of [`retry_waiting_nodes`]
/// having passed over it while it was stopped. Don't take the Run's advance
/// here: that command holds it already.
pub(crate) async fn retry_waiting_nodes_of(
    state: &Runs,
    run_id: &str,
    except: &[(String, i64)],
) -> Vec<run_advance::Launch> {
    let Some((events, run_state)) = reload_run_state(state, run_id).await else {
        return Vec::new();
    };
    if run_state.status != state::RunStatus::Running
        && run_state.status != state::RunStatus::AwaitingUser
    {
        return Vec::new();
    }
    let mut waiting = scheduler_dispatcher::waiting_nodes(&run_state);
    waiting.retain(|w| !except.iter().any(|(n, i)| *n == w.node_id && *i == w.iter));
    if waiting.is_empty() {
        return Vec::new();
    }

    let repo_root = effective_repo_root(state, &run_state);
    let pipeline_path = resolve_run_pipeline_path(state, &run_state);
    let Ok(yaml) = std::fs::read_to_string(&pipeline_path) else {
        return Vec::new();
    };
    let Ok(parse_result) = pipeline::parse_pipeline(&yaml) else {
        return Vec::new();
    };
    let pipeline = parse_result.pipeline;
    let resolved_vars = resolve_run_variables(&pipeline, &events);
    let worktree_dir = crate::application::paths::run_worktree(state, &run_state);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");
    let spawn_ctx = SpawnContext {
        pipeline: &pipeline,
        run_id,
        pipeline_path: &pipeline_path,
        worktree_dir: &worktree_dir,
        artifacts_dir: &artifacts_dir,
        resolved_vars: &resolved_vars,
        repo_root: &repo_root,
    };
    // Shares the spawn loop with `advance_run` but must stay out of
    // `maybe_complete_run`: only the per-run single-pass path ends a Run.
    let mut launches: Vec<run_advance::Launch> = Vec::new();
    for lap in &waiting {
        // An item refused its slot: the ones after it would be too, and each ask
        // counts every live Run and writes its wait again.
        let refused = |l: &run_advance::Launch| {
            l.node_id == lap.node_id && matches!(l.outcome, SpawnOutcome::Throttled)
        };
        if !launches.iter().any(refused) {
            let asked = std::slice::from_ref(lap);
            launches.extend(run_advance::spawn_each(state, &spawn_ctx, asked).await);
        }
    }
    launches
}
