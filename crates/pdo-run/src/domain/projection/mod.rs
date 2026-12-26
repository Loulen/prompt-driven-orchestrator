//! Run state as an event-sourced projection.
//!
//! A Run's canonical state lives in its append-only event log; [`project`] folds
//! that log into a [`RunState`]. The fold is a thin dispatch loop that routes
//! each event, by concern, to exactly one per-concern sub-applier (`apply_run_event`,
//! `apply_node_event`, `apply_switch_event`, `apply_loop_event`,
//! `apply_foreach_event`, `apply_merge_event`, `apply_pipeline_event`,
//! `apply_command_event`), then runs a single [`finalize`] reconciliation pass.
//! The dispatch `match` is exhaustive over every [`EventKind`] with no wildcard,
//! so adding a variant fails to compile until it is routed (#238).
//!
//! `project` is pure and MUST NOT panic: besides every read, it also runs inside
//! `append_event` (before the transition guard) to compute the current state fed
//! to that guard, so a panic here would break event appends — hence each
//! applier's inner match ends in a silent `_ => {}` rather than `unreachable!()`.

mod command;
mod finalize;
mod merge;
mod node_completion;
mod node_events;
mod node_incident;
mod node_start;
mod reasons;
mod regions;
mod routes;
mod run_events;
mod run_started;
mod set_aside;
mod support;

pub use finalize::is_stalled;
pub use reasons::{interrupt_payload, parse_reason_code};
pub use routes::{collect_cycle_extensions, collect_region_routes, RegionRoute};

use command::apply_command_event;
use finalize::finalize;
use merge::{apply_merge_event, apply_pipeline_event};
use node_events::apply_node_event;
use regions::{apply_collection_event, apply_foreach_event, apply_loop_event, apply_switch_event};
use run_events::apply_run_event;

use crate::domain::declared_wait::DeclaredWaitLedger;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::RunState;

pub fn project(events: &[Event]) -> Option<RunState> {
    if events.is_empty() {
        return None;
    }

    let run_id = events[0].run_id.clone();
    let mut state = RunState::new(run_id, String::new());
    let mut waits = DeclaredWaitLedger::default();

    for event in events {
        waits.observe(event);
        match event.kind {
            EventKind::RunStarted
            | EventKind::RunCompleted
            | EventKind::RunFailed
            | EventKind::RunSkipped
            | EventKind::RunHalted
            | EventKind::RunPaused
            | EventKind::RunResumed
            | EventKind::RunRenamed
            | EventKind::RunReposEdited
            | EventKind::RunAssigned
            | EventKind::RunWaitingForRunner
            | EventKind::RunPreparing
            | EventKind::RunArchived
            | EventKind::RunArchiveIncomplete
            | EventKind::RunTeardownDone
            | EventKind::RunInterrupted
            | EventKind::SandboxPrepStarted
            | EventKind::SandboxPrepReady => {
                apply_run_event(&mut state, event);
                set_aside::end_with_run(&mut state);
            }
            EventKind::RunSetAside
            | EventKind::RunResumeAsked
            | EventKind::RunResumeWaits
            | EventKind::RunResuming
            | EventKind::RunResumeRefused
            | EventKind::RunResumeDone
            | EventKind::NodeRelaunchAsked => set_aside::apply(&mut state, event),

            EventKind::NodeWaiting
            | EventKind::NodeStarted
            | EventKind::NodeCompletionReleased
            | EventKind::NodeResumed
            | EventKind::NodeCompleted
            | EventKind::NodeAutoCompleted
            | EventKind::NodeAwaitingUser
            | EventKind::NodeFailed
            | EventKind::NodeInterrupted
            | EventKind::NodeDelivered
            | EventKind::NodeStopped
            | EventKind::NodeStale
            | EventKind::NodeInvalidated
            | EventKind::FrontmatterRetryPending => {
                apply_node_event(&mut state, event);
                set_aside::settle(&mut state, event);
            }

            EventKind::MergeConflictDetected
            | EventKind::MergeResolvedInNodeFavour
            | EventKind::MergeResolverStarted
            | EventKind::MergeResolverCompleted
            | EventKind::MergeResolverFailed => apply_merge_event(&mut state, event),

            EventKind::SwitchRouted => apply_switch_event(&mut state, event),

            EventKind::LoopIterStarted
            | EventKind::LoopBreakReceived
            | EventKind::LoopMaxReached
            | EventKind::LoopDone => apply_loop_event(&mut state, event),

            EventKind::ForEachStarted
            | EventKind::ForEachEmpty
            | EventKind::ForEachBreakReceived
            | EventKind::ForEachDone => apply_foreach_event(&mut state, event),
            EventKind::CollectionStarted
            | EventKind::CollectionEmpty
            | EventKind::CollectionDone => apply_collection_event(&mut state, event),

            EventKind::PipelineLint | EventKind::PipelineModified => {
                apply_pipeline_event(&mut state, event)
            }

            // Informational only: the node stays Running, no node/run state touched.
            EventKind::NodeBlockedOnLimit | EventKind::NodeAutoCompleteObserved => {}

            // The audit of a node's terminal (who took the hand, who spoke):
            // a trace, never a transition.
            EventKind::NodeTakenOver | EventKind::NodeTyped => {}

            // Informational only (manager on demand): the manager's existence is
            // an observed tmux fact, never projected — see the variants' docs.
            EventKind::ManagerStarted | EventKind::ManagerStopped => {}

            // #750: review comments are additive metadata — folded whatever the
            // Run's status (review is a post-mortem gesture), never a transition.
            EventKind::ReviewCommentSent
            | EventKind::ReviewCommentReplied
            | EventKind::ReviewCommentResolved
            | EventKind::ReviewCommentReopened
            | EventKind::ReviewCommentDelivery => {
                crate::domain::review_comment::fold(&mut state.review_comments, event)
            }

            EventKind::CommandIssued => apply_command_event(&mut state, event),
        }
    }

    // #328: a log with no RunStarted is an invalid fragment (e.g. a late event
    // appended after a forget) — never surface it as a phantom Running run.
    state.started_at.as_ref()?;

    // Each iteration carries its declared waits — the closed ones Stats ›
    // Performance subtracts, and the one still open — so the node panel
    // derives the Active duration by the same rule.
    for node in state.nodes.values_mut() {
        for iteration in &mut node.iterations {
            iteration.waited_ms = waits.waited_ms(&node.node_id, iteration.iter).round() as i64;
            iteration.open_wait_since = waits
                .open_since(&node.node_id, iteration.iter)
                .map(str::to_string);
        }
    }

    finalize(&mut state, events);

    Some(state)
}

#[cfg(test)]
mod tests;
