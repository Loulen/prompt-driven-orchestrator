//! What a completion releases beyond its own edges: in the lap in progress of a
//! bounded loop, at the entry of a collection, and through the forced routes.

use crate::application::events::reload_run_state;
use crate::application::node::spawn::SpawnContext;
use crate::application::scheduler::frontmatter::resolve_completed_frontmatter;
use crate::application::scheduler::interpreter::{self, ActionOutcome, SpawnDedup};
use crate::domain::scheduler;
use crate::Runs;

/// Start the nodes that `completed` held back in the lap in progress
/// ([`scheduler::released_in_lap`]), the collections it was the last to hold
/// ([`scheduler::released_collections`]) and the targets the forced routes still owe
/// ([`scheduler::owed_by_forced_routes`]), on the Run as its routing left it.
/// Returns whether the Run left the driver's hands (completed, halted, parked).
pub(super) async fn release_the_lap(
    state: &Runs,
    ctx: &SpawnContext<'_>,
    completed: &str,
    source_iter: i64,
) -> bool {
    let Some((_, run_state)) = reload_run_state(state, ctx.run_id).await else {
        return true;
    };
    let frontmatter_by_node =
        resolve_completed_frontmatter(ctx.pipeline, &run_state, ctx.artifacts_dir);
    let mut actions = scheduler::released_in_lap(
        ctx.pipeline,
        &run_state,
        completed,
        &frontmatter_by_node,
        ctx.resolved_vars,
    );
    let collections = scheduler::released_collections(
        ctx.pipeline,
        &run_state,
        &frontmatter_by_node,
        ctx.resolved_vars,
    );
    let owed = scheduler::owed_by_forced_routes(
        ctx.pipeline,
        &run_state,
        &frontmatter_by_node,
        ctx.resolved_vars,
    );
    // A collection a forced route leads to may be in both.
    for action in collections.into_iter().chain(owed) {
        if !actions.contains(&action) {
            actions.push(action);
        }
    }
    for action in &actions {
        // `GuardSuperfluous`: only MISSING work, never a node the routing of
        // `completed` has just launched.
        match interpreter::interpret(
            state,
            ctx,
            &run_state,
            SpawnDedup::GuardSuperfluous,
            source_iter,
            action,
        )
        .await
        {
            ActionOutcome::Completed
            | ActionOutcome::Halted { .. }
            | ActionOutcome::Interrupted { .. } => return true,
            ActionOutcome::Spawned { .. }
            | ActionOutcome::Progressed
            | ActionOutcome::SpawnSkipped { .. } => {}
        }
    }
    false
}
