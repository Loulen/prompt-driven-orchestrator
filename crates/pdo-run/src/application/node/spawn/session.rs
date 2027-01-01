//! The spawn of a Run de session's agent, at its opening and at each relaunch.
//! It works in the folder it was opened in, or in its Run's tree; it reads what
//! the extensions say, then its initial prompt, and nothing of the core: no
//! preamble, no skill, no declared variable; but that its folder may not last,
//! without a repository on a Runner that may take its place back. A relaunch goes back into its
//! conversation when it can be found, else starts a new one.

use pdo_runner::domain::contract::HostedLaunch;
use pdo_session::domain::hosted::{relaunch_of, HostedRecord, Relaunch, RelaunchHarness};

use super::guards::Loaded;
use super::interrupts::interrupt_spawn_before_start;
use super::*;
use crate::application::events::append_event_with;
use crate::application::node::extension_launch as ext;
use crate::application::session_run::book::place_of;
use crate::application::session_run::conversation::{self, Wanted};
use crate::domain::event;
use crate::domain::session_run::record::{Place, QUESTION_HOOKS};
use crate::domain::set_aside::session_folder_may_not_last;
use crate::domain::state::RunState;

/// What a session is launched with, before its reservation.
struct Prepared {
    plan: Plan,
    /// What its agent reads first; nothing when it resumes its conversation.
    prompt: String,
    resumed: bool,
    question_hooks: bool,
}

/// Launch the agent of the Run de session `loaded`, admitted.
pub(super) async fn spawn(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    iter: i64,
    loaded: &Loaded,
    admission_guard: tokio::sync::MutexGuard<'_, ()>,
) -> SpawnOutcome {
    let run_id = spawn_ctx.run_id;
    let launched = match loaded {
        Some((events, run)) => {
            reserve_and_launch(deps, spawn_ctx, node, iter, (events, run), admission_guard).await
        }
        None => Err(SpawnOutcome::Failed {
            reason: format!("run {run_id} cannot be read"),
        }),
    };
    match launched {
        Ok(()) => SpawnOutcome::Spawned {
            reused_sub_worktree: false,
            base_sha: None,
            interrupted_git_ops: Vec::new(),
        },
        Err(outcome) => {
            // A session that does not start is over: so is its Run.
            if matches!(outcome, SpawnOutcome::Failed { .. }) {
                Box::pin(deps.runs.settle_session(run_id)).await;
            }
            outcome
        }
    }
}

async fn reserve_and_launch(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    iter: i64,
    (events, run): agent::RunLog<'_>,
    admission_guard: tokio::sync::MutexGuard<'_, ()>,
) -> Result<(), SpawnOutcome> {
    let run_id = spawn_ctx.run_id;
    let prepared = Box::pin(prepare(deps, spawn_ctx, node, iter, (events, run))).await;
    let reserved = match prepared {
        Ok(prepared) => match reserve(deps, spawn_ctx, node, iter, &prepared).await {
            Ok(()) => Ok(prepared),
            Err(reason) => Err(Refused::Aborted(reason)),
        },
        Err(refused) => Err(refused),
    };
    drop(admission_guard);
    let prepared = match reserved {
        Ok(prepared) => prepared,
        Err(Refused::Harness(refusal)) => {
            return Err(refusal.interrupt(deps, spawn_ctx, node, iter).await)
        }
        Err(Refused::Aborted(reason)) => {
            let root = spawn_ctx.repo_root;
            interrupt_spawn_before_start(deps, root, run_id, &node.id, iter, None, &reason).await;
            return Err(SpawnOutcome::Failed { reason });
        }
    };
    let Prepared {
        plan,
        prompt,
        resumed,
        ..
    } = prepared;
    launch::launch(deps, spawn_ctx, node, iter, &plan, prompt, Vec::new()).await?;
    if let Some(session) = &run.session {
        deps.runs.sessions().started(
            ext::session_ref_of(run_id, &session.extension, &session.open.key),
            session.starter.clone(),
        );
    }
    // Back in its conversation it reads nothing: its last turn is over, and
    // it waits for a person.
    if resumed {
        let waits = &deps.runs.waits;
        waits.on_swept_turn_end(run_id, &node.id, iter).await;
    }
    Ok(())
}

/// Why a session does not launch.
enum Refused {
    Harness(agent::HarnessRefusal),
    Aborted(String),
}

async fn prepare(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    iter: i64,
    (events, run): agent::RunLog<'_>,
) -> Result<Prepared, Refused> {
    let run_id = spawn_ctx.run_id;
    let aborted = |why: String| Refused::Aborted(why);
    let session = run
        .session
        .as_ref()
        .ok_or_else(|| aborted(format!("run {run_id} executes no session")))?;
    let Place { cwd, live_dir } = place_of(&deps.runs.repo_root, run)
        .ok_or_else(|| aborted(format!("run {run_id} executes no session")))?;
    if session.in_place.is_some() {
        // A floor imposed since it was opened, or while it waited for a place.
        if let Some(why) = deps.runs.path_refused() {
            return Err(aborted(why));
        }
        if !cwd.is_dir() {
            return Err(aborted(format!("there is no folder {}", cwd.display())));
        }
    }
    let mut agent = agent::resolve(deps, spawn_ctx, node, Some((events, run)))
        .await
        .map_err(Refused::Harness)?
        .ok_or_else(|| aborted("a session has an agent work".into()))?;
    agent.skills = Default::default();
    // Its Run leaves a lost Runner before its conversation is looked for.
    Box::pin(deps.runs.move_off_a_lost_runner(run_id)).await;

    let contribution = ext::hosted_contribution(deps.runs, run, session, &cwd);
    let relaunch = match deps.runs.session_runs.record(run_id) {
        Some(record) => conversation_of(deps, run, &record, &agent, &contribution, &cwd).await,
        None => Relaunch::Fresh {
            conversation_id: agent.session_id.clone(),
        },
    };
    let initial = session.open.config.prompt.as_deref().unwrap_or_default();
    let (prompt, resumed) = match relaunch {
        Relaunch::Resume { conversation_id } => {
            agent.session_id = Some(conversation_id);
            (String::new(), true)
        }
        Relaunch::Fresh { conversation_id } => {
            agent.session_id = conversation_id;
            let read = match may_not_last(deps, run, &live_dir) {
                Some(note) if initial.trim().is_empty() => note,
                Some(note) => format!("{note}\n\n{initial}"),
                None => initial.to_string(),
            };
            (contribution.above(read), false)
        }
    };
    let question_hooks = agent.descriptor.has_settings_hole()
        && crate::application::node::prompt::question_tool_framed(Some(agent.harness()));
    Ok(Prepared {
        plan: Plan {
            iterations: pdo_runner::domain::contract::Iterations::InSequence,
            role_prompt: String::new(),
            foreach_context: None,
            run_sandboxed: !run.sandbox.is_off(),
            wt: worktree::Worktree::of_session(cwd, run.place.no_repo),
            agent: Some(agent),
            skipped_skills: Vec::new(),
            extension: contribution,
            attempt: crate::domain::attempt::next_attempt(events, &node.id, iter),
            secondary_repos: Vec::new(),
            declared_env: Vec::new(),
            hosted: Some(HostedLaunch {
                files_in: spawn_ctx.worktree_dir.to_path_buf(),
                live_dir,
                resume: resumed,
            }),
        },
        prompt,
        resumed,
        question_hooks,
    })
}

/// What the agent of `run` is told of its folder when it may be empty after a
/// Mise de côté: only a Run without a repository, on a provided Runner.
fn may_not_last(deps: SpawnDeps<'_>, run: &RunState, live_dir: &std::path::Path) -> Option<String> {
    let provided = deps.runs.runners().runner_of(&run.run_id).is_some();
    (provided && run.place.no_repo).then(|| {
        let note = session_folder_may_not_last(&live_dir.to_string_lossy());
        pdo_harness::steering::runtime_message(&note)
    })
}

/// Whether the session of `record` goes back into its conversation.
async fn conversation_of(
    deps: SpawnDeps<'_>,
    run: &RunState,
    record: &HostedRecord,
    agent: &NodeAgent,
    contribution: &pdo_kernel::extension_host::NodeContribution,
    cwd: &std::path::Path,
) -> Relaunch {
    let descriptor = &agent.descriptor;
    let harness = RelaunchHarness::new(
        agent.harness(),
        descriptor.can_resume() && !descriptor.resume_by_id.is_empty(),
        descriptor.pins_session_id(),
    );
    let written = match &record.conversation_id {
        Some(id) if harness.resumes_by_id => {
            let wanted = Wanted {
                harness: agent.harness(),
                cwd,
                claude_config_dir: contribution
                    .env
                    .get(ext::CLAUDE_CONFIG_DIR)
                    .map(String::as_str),
                id,
            };
            conversation::written(deps.runs, run, wanted).await
        }
        _ => None,
    };
    relaunch_of(record, harness, written, || {
        uuid::Uuid::new_v4().to_string()
    })
}

/// Record its start, under the admission lock its caller holds.
async fn reserve(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    iter: i64,
    prepared: &Prepared,
) -> Result<(), String> {
    let run_id = spawn_ctx.run_id;
    let plan = &prepared.plan;
    let mut started = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::NodeStarted,
        node_id: Some(node.id.clone()),
        iter: Some(iter),
        payload: Some(serde_json::json!({
            "node_type": node.node_type.as_str(),
            "interactive": node.interactive,
            "orchestrator": false,
            "isolated_worktree": false,
            "attempt": plan.attempt,
            "resumed": prepared.resumed,
            QUESTION_HOOKS: prepared.question_hooks,
        })),
    };
    agent::freeze(&mut started, plan.agent.as_ref(), &[]);
    ext::freeze_extension_env(&mut started, &plan.extension);
    deps.runner.expect_launch(
        &pdo_runner::AttemptKey::new(run_id, &node.id, iter, plan.attempt),
        &pdo_session::domain::names::node_session_name(run_id, &node.id, iter),
    );
    append_event_with(deps.runs, &started)
        .await
        .map(drop)
        .map_err(|e| format!("its start could not be recorded: {e:#}"))
}
