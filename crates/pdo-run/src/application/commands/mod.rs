//! `RunCommand` (`POST /runs/{id}/commands`): the Pipeline Manager's command
//! surface — the parse ([`parse`]), one file per family of commands, and the
//! post-command re-evaluation they drive ([`reeval`], [`reeval_pass`]).
//!
//! Layer 3 in ADR-0009 terms. Its sibling surface is the per-node route family
//! `POST /runs/{id}/nodes/{node_id}/{start,stop,retry}` (the canvas buttons).

use crate::domain::{event, projection, state};
use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pdo_kernel::Actor;
use tracing::{error, info, warn};

mod cancel;
mod completion;
mod conversation;
mod hand_over;
mod lifecycle;
mod loops;
mod nodes;
mod parse;
mod parse_cost_cap;
mod rearm_sandbox;
mod recover;
mod reeval;
mod reeval_pass;
mod relaunch_dead;
mod request;
mod restart;
mod resume_elsewhere;
mod routing;
mod skip;

pub(crate) use conversation::conversation_on_disk;
pub use parse::RunCommandRequest;
use parse::*;
pub(crate) use rearm_sandbox::Rearming;
use reeval::*;
use reeval_pass::*;

use crate::application::complete_node::{completion_head_gate, duplicate_completion_stop};
use crate::application::events::append_event;
use crate::application::events::load_events;
use crate::application::events::load_projected;
use crate::application::events::reload_run_state;
use crate::application::events::run_is_forgotten;
use crate::application::node::output_validation::check_output_validation_with_retry;
use crate::application::node::reap::reap_node_session;
use crate::application::node::spawn::{spawn_node, SpawnContext, SpawnDeps, SpawnOutcome};
use crate::application::node_known::unknown_node;
use crate::application::paths::effective_repo_root;
use crate::application::paths::resolve_run_pipeline_path;
use crate::application::reopen::append_reopen;
use crate::application::sandbox as run_sandbox;
use crate::application::sandbox_prep::mark_sandbox_prep_ready;
use crate::application::scheduler::advance as run_advance;
use crate::application::scheduler::frontmatter::resolve_completed_frontmatter;
use crate::application::scheduler::frontmatter::resolve_run_variables;
use crate::application::scheduler::frontmatter::resolve_source_frontmatter;
use crate::application::scheduler::interpreter as scheduler_interpreter;
use crate::application::scheduler::interpreter::{ActionOutcome, SpawnDedup};
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::application::start_node::force_spawn_node;
use crate::domain::loop_region;
use crate::domain::restart_verdict;
use crate::domain::scheduler;
use crate::domain::transition_guard;
use crate::Runs;
use pdo_pipeline::domain::pipeline;

/// `RunCommand`: the Pipeline Manager (or the operator through the UI) sends
/// one command on a Run.
impl Runs {
    /// The forgotten-run gate first (ADR-0024), then the parse, then the
    /// Autorisation d'opération on what the command targets — a node for the
    /// node commands, the Run for the others —, then whether that target exists,
    /// and only then the command: none of them ever sees an unknown Run.
    pub async fn run_command(
        self: &Arc<Self>,
        actor: &Actor,
        run_id: String,
        request: RunCommandRequest,
    ) -> Response {
        // ADR-0024: a forgotten run accepts no commands. Reject before any arm can
        // append (extend_cycle appends CommandIssued before its own existence
        // check) or trigger side effects.
        match run_is_forgotten(self, &run_id).await {
            Ok(true) => {
                return (
                    StatusCode::GONE,
                    Json(
                        serde_json::json!({ "error": format!("run {run_id} has been forgotten") }),
                    ),
                )
                    .into_response();
            }
            Ok(false) => {}
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({ "error": format!("error: {e}") })),
                )
                    .into_response();
            }
        }

        // Validation runs AFTER the 410 gate: a malformed command against a
        // forgotten run answers 410, not 400, and that precedence belongs to
        // ADR-0024.
        let cmd = match parse_run_command(request) {
            Ok(cmd) => cmd,
            Err(e) => return e.into_response(),
        };
        if let Err(denied) = self.authorize(actor, &cmd.operation(&run_id)).await {
            return denied.into_response();
        }

        if let Some(refusal) = unknown_target(self, &run_id, &cmd).await {
            return refusal;
        }

        let gesture_run = run_id.clone();
        // Boxed: this future holds every command's. Each frame up to the HTTP
        // handler kept room for it, 600 KB of the 2 MB a debug build has.
        let gesture = Box::pin(dispatch(self.clone(), run_id, cmd));
        crate::application::gesture::by(actor, &gesture_run, gesture).await
    }
}

/// The `404` of a command whose Run, or whose node in that Run, does not exist:
/// a mistyped id is refused before anything is written (ADR-0025 §2). Asked once
/// for every kind, so a new one is covered from the start.
async fn unknown_target(state: &Runs, run_id: &str, cmd: &RunCommand) -> Option<Response> {
    let run_state = match load_projected(state, run_id).await {
        Ok((_, run_state)) => run_state,
        Err(refusal) => return Some(*refusal),
    };
    unknown_node(state, &run_state, cmd.target_node()?)
}

/// Run one validated command and answer for it.
///
/// **Returns an `axum::Response` deliberately, not a semantic `CommandOutcome`
/// mapped to HTTP by a central mapper.** This surface emits twenty-two distinct
/// (status, content-type, body-shape) triplets — including `404`s in both
/// text/plain and JSON, and the `201 {run_id}` of `create_run_core` forwarded
/// verbatim by `retry_all`, which the frontend reads to navigate to the retried
/// Run. A single mapper must pick one content-type per verdict, and each pick
/// rewrites the other half. See the ADR-0009 addendum.
///
/// `dispatch` is a DRIVER, not a leaf: it reaches across sqlite, tmux, docker,
/// worktrees and Run creation, so it takes the whole `Runs`. Dependency
/// injection à la `SpawnDeps` is reserved for leaves (`node_spawn`).
async fn dispatch(state: Arc<Runs>, run_id: String, cmd: RunCommand) -> Response {
    // Read before the match consumes `cmd`: the region arm logs its wire kind after
    // two `.await`s.
    let kind_str = cmd.kind_str();

    match cmd {
        RunCommand::ReleaseNodeCompletion { node_id, iter } => {
            // The Manager's command: no person answered. The node's button
            // goes through `Runs::release_completion`, which names its Actor.
            crate::application::release_completion::release_node_completion(
                &state, &run_id, &node_id, iter, None,
            )
            .await
        }
        // Boxed as the restart below: the delivery and the advance it awaits
        // overflow a debug build's small stack.
        RunCommand::MarkNodeDone { node_id, iter } => {
            Box::pin(completion::mark_node_done(state, run_id, node_id, iter)).await
        }
        RunCommand::ExtendCycle {
            node_id,
            additional_iter,
        } => loops::extend_cycle(state, run_id, node_id, additional_iter).await,
        RunCommand::Region { region_id, action } => {
            loops::region(state, run_id, region_id, action, kind_str).await
        }
        RunCommand::SetRegionMaxIter {
            region_id,
            max_iter,
        } => loops::set_region_max_iter(state, run_id, region_id, max_iter).await,
        RunCommand::SetRegionMaxCost {
            region_id,
            max_cost_usd,
        } => loops::set_region_max_cost(state, run_id, region_id, max_cost_usd).await,
        RunCommand::ForceRoute { from, target } => {
            routing::force_route(state, run_id, from, target).await
        }
        RunCommand::SkipNode {
            node_id,
            iter,
            overrides,
        } => skip::skip_node(state, run_id, node_id, iter, overrides).await,
        RunCommand::PauseRun => lifecycle::pause_run(state, run_id).await,
        RunCommand::ResumeRun => lifecycle::resume_run(state, run_id).await,
        RunCommand::CancelRun => cancel::cancel_run(state, run_id).await,
        RunCommand::ReopenRun => lifecycle::reopen_run(state, run_id).await,
        RunCommand::KillNode { node_id, iter } => {
            nodes::kill_node(state, run_id, node_id, iter).await
        }
        // Boxed: their futures are the largest of the dispatch, which a debug
        // build polls on a small stack.
        RunCommand::RestartNode { node_id, iter } => {
            Box::pin(restart::restart_node(state, run_id, node_id, iter, None)).await
        }
        RunCommand::RecoverNode { node_id, iter } => {
            Box::pin(recover::recover_node(state, run_id, node_id, iter)).await
        }
        // Boxed, like the retry below: a spawn's future is large, and
        // `dispatch` reserves room for every arm's on a debug build's stack.
        RunCommand::StartNode { node_id, overrides } => {
            Box::pin(nodes::start_node(state, run_id, node_id, overrides)).await
        }
        RunCommand::InjectArtifact { path, content } => {
            lifecycle::inject_artifact(state, run_id, path, content).await
        }
        RunCommand::RenameRun { name: new_name } => {
            lifecycle::rename_run(state, run_id, new_name).await
        }
        // Archiving a Run and retrying it whole answer as the Run's surfaces
        // do: their answers are forwarded verbatim.
        RunCommand::CleanupRun(options) => {
            crate::application::archive::cleanup_run_with(&state, &run_id, options).await
        }
        RunCommand::RetryTeardown => {
            Box::pin(crate::application::archive::retry_teardown(&state, &run_id)).await
        }
        RunCommand::PurgeCaches => {
            crate::application::purge_caches::purge_caches(&state, &run_id).await
        }
        RunCommand::RetryAll { force } => {
            Box::pin(crate::application::retry_all::retry_all_run_with(
                &state, &run_id, force,
            ))
            .await
        }
    }
}

/// Whether a retry of `node_id`, on the item `iter` when given, is its recover,
/// after the loss of its provided Runner (CORE-528): it invalidates nothing.
pub(crate) fn retry_is_recover(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: Option<i64>,
) -> bool {
    resume_elsewhere::retried_iter(run_state, node_id, iter).is_some_and(|iter| {
        resume_elsewhere::retry_is_recover(state, events, run_state, node_id, iter)
    })
}

/// The retry of a node interrupted by the loss of its provided Runner: its
/// recover, which resumes its conversation on its new Runner or restarts it
/// with the reason (ADR-0133, CORE-528); `None` for an ordinary retry.
pub(crate) async fn retry_as_resume(
    state: Arc<Runs>,
    run_id: &str,
    node_id: &str,
    iter: Option<i64>,
) -> Option<Response> {
    resume_elsewhere::retry_as_resume(state, run_id, node_id, iter).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::graph_text;

    /// What a command answers once the Run was looked at again: what started, else how the Run ended,
    /// else why nothing did. The commands themselves are played in `tests/use_cases/commands.rs`.
    #[test]
    fn a_command_answers_what_started_or_why_nothing_did() {
        let answer = |spawns: Vec<SpawnOutcome>, terminal| {
            let mut summary = ReEvalSummary {
                terminal,
                ..Default::default()
            };
            for (outcome, iter) in spawns.into_iter().zip(1..) {
                summary.record_spawn("a", iter, outcome);
            }
            summary.into_response_body()
        };
        let started = || SpawnOutcome::Spawned {
            reused_sub_worktree: false,
            base_sha: None,
            interrupted_git_ops: Vec::new(),
        };
        let not_started = || {
            let reason = |reason: &str| reason.to_string();
            vec![
                SpawnOutcome::Throttled,
                SpawnOutcome::Refused {
                    reason: reason("live already"),
                },
                SpawnOutcome::Deferred {
                    reason: reason("no container yet"),
                },
                SpawnOutcome::Failed {
                    reason: reason("no tmux"),
                },
            ]
        };
        let nothing =
            |reason: &str| serde_json::json!({ "ok": true, "noop": true, "reason": reason });
        let laps = [1, 2].map(|iter| serde_json::json!({ "iter": iter, "node_id": "a" }));
        let spawned = serde_json::json!({ "ok": true, "spawned": laps });
        let refused = "node 'a' iter 1 throttled into waiting (session cap); live already; \
                       no container yet; no tmux";
        assert_eq!(answer(vec![], None), nothing("no eligible spawn"));
        assert_eq!(answer(not_started(), None), nothing(refused));
        let completed = Some(ReEvalTerminal::Completed);
        assert_eq!(answer(vec![started(), started()], completed), spawned);
        // Left open: whether a command that ended the Run, or parked it, answers `noop` too.
        let why = |spawns, ended| answer(spawns, Some(ended))["reason"].clone();
        assert_eq!(
            why(not_started(), ReEvalTerminal::Completed),
            "run completed"
        );
        let halted = ReEvalTerminal::Halted("no way".into());
        assert_eq!(why(vec![], halted), "run halted: no way");
        let parked = ReEvalTerminal::Interrupted("no way".into());
        assert_eq!(
            why(vec![], parked),
            "run interrupted (awaiting user): no way"
        );
    }

    /// The variables an extended cycle raises: those its node's outgoing edges are bounded by.
    #[test]
    fn the_variables_that_bound_what_follows_a_node() {
        let graph = r#"
start -> check
check -> sw
check -> again
check -> plain
other -> far
again -> end
node {"id": "check", "outputs": [{"name": "out", "frontmatter": {"score": {"type": "number"}}}]}
node {"id": "sw", "type": "switch", "inputs": [{"name": "in"}], "outputs": [{"name": "more", "when": {"score": {"lt": "$LAPS", "in": ["$ALSO", 3]}}}]}
node {"id": "again", "max_iter": "$LAPS"}
node {"id": "plain", "max_iter": 3}
node {"id": "far", "max_iter": "$FAR"}
"#;
        let file = graph_text::pipeline(graph);
        let pipeline = pipeline::parse_pipeline(&file.to_string())
            .unwrap()
            .pipeline;
        let of = |node| extract_variable_refs_from_outgoing_edges(&pipeline, node);
        assert_eq!(of("check"), ["ALSO", "LAPS"]);
        assert!(of("start").is_empty());
    }
}
