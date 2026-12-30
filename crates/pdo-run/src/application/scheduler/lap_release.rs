//! What a completion releases beyond its own edges: the nodes that waited only
//! for it, in a loop or out of one, and through the forced routes.

use crate::application::events::reload_run_state;
use crate::application::node::spawn::SpawnContext;
use crate::application::scheduler::frontmatter::resolve_completed_frontmatter;
use crate::application::scheduler::interpreter::{self, ActionOutcome, SpawnDedup};
use crate::domain::scheduler;
use crate::Runs;

/// Start the nodes that `completed` held back
/// ([`scheduler::released_by_completion`]) and the targets the forced routes still owe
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
    let mut actions = scheduler::released_by_completion(
        ctx.pipeline,
        &run_state,
        completed,
        &frontmatter_by_node,
        ctx.resolved_vars,
    );
    actions.extend(scheduler::owed_by_forced_routes(
        ctx.pipeline,
        &run_state,
        &frontmatter_by_node,
        ctx.resolved_vars,
    ));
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
