//! The **Point de reprise** of a Run on a provided Runner (ADR-0133): at
//! every turn end of one of its agents (the node hands over: a wait declared,
//! a turn ended), its Runner pushes the node's work in progress on a hidden
//! ref of the Run's remote; a node relaunched on another Runner starts from
//! it; the Run's end deletes those refs, or its archive when it ended while
//! set aside: whatever starts it again starts from them. A Run on the embedded
//! Runner has none: its work is on the daemon's disk.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use pdo_extension_api::RunnerId;
use pdo_runner::application::registry::FormerRunner;
use pdo_runner::application::workspaces::Workspaces;
use pdo_runner::domain::contract::ConversationQuery;
use pdo_runner::domain::resume_point::{commit_message, resume_point_ref};
use pdo_workspace::domain::worktree_layout::sub_worktree_branch;
use tracing::{info, warn};

use crate::application::events::load_events;
use crate::application::node::launch::{
    find_launch_claude_root, find_launch_harness, find_launch_session_id, frozen_node_rules,
    node_run_isolation,
};
use crate::application::paths::{effective_repo_root, node_working_dir, run_worktree};
use crate::domain::departure::{iterations_set_aside, work_still_aside};
use crate::domain::event::{Event, EventKind};
use crate::domain::{merge_action, projection, state::RunState};
use crate::Runs;

/// One Run's pushes and deletion, in turn: a push still on its way when the
/// Run ends never lands after the deletion (it would leave a ref for good).
#[derive(Default)]
struct RunGate {
    turn: Mutex<()>,
    ended: AtomicBool,
}

static GATES: LazyLock<Mutex<HashMap<String, Arc<RunGate>>>> = LazyLock::new(Default::default);

fn gate(run_id: &str) -> Arc<RunGate> {
    let mut gates = GATES.lock().unwrap_or_else(|e| e.into_inner());
    gates.entry(run_id.to_string()).or_default().clone()
}

/// A node of a Run on a provided Runner handed over (`NodeAwaitingUser`):
/// its Runner pushes the Point de reprise of its working directory, on its
/// own thread. Nothing for a Run on the embedded Runner; a failure is a
/// warning in the daemon's log (the next turn end pushes again).
pub async fn push_on_turn_end(state: &Runs, event: &Event) {
    let (Some(node_id), run_id) = (event.node_id.as_deref(), event.run_id.as_str()) else {
        return;
    };
    if state.runners().runner_of(run_id).is_none() {
        return;
    }
    let Ok(events) = load_events(state, run_id).await else {
        return;
    };
    let Some(run_state) = projection::project(&events) else {
        return;
    };
    let iter = event
        .iter
        .or_else(|| run_state.nodes.get(node_id).map(|n| n.iter))
        .unwrap_or(1);
    let push = push_job(state, &events, &run_state, node_id, iter);
    let node = node_id.to_string();
    let run = run_id.to_string();
    tokio::task::spawn_blocking(move || match push() {
        Some(Ok(Some(commit))) => {
            info!("run {run}: {node}'s turn end, its Point de reprise {commit} pushed")
        }
        Some(Ok(None)) | None => {}
        Some(Err(e)) => {
            warn!("run {run}: {node}'s Point de reprise not pushed at its turn end: {e:#}")
        }
    });
}

/// Push the Point de reprise of `(node, iter)` now and wait for it (the Mise
/// de côté, ADR-0133): the commit pushed, `None` when its Runner keeps none
/// or the Run is on the embedded Runner. Its conversation, annexes included,
/// is completed in the mirror on the way.
pub(crate) async fn push_now(
    state: &Runs,
    events: &[Event],
    run_state: &RunState,
    node_id: &str,
    iter: i64,
) -> anyhow::Result<Option<String>> {
    let push = push_job(state, events, run_state, node_id, iter);
    match tokio::task::spawn_blocking(push).await? {
        Some(pushed) => pushed,
        None => Ok(None),
    }
}

/// The push of `(node, iter)`'s Point de reprise, to run off the runtime's
/// workers, in turn with the Run's other pushes and its deletion.
fn push_job(
    state: &Runs,
    events: &[Event],
    run_state: &RunState,
    node_id: &str,
    iter: i64,
) -> impl FnOnce() -> Option<anyhow::Result<Option<String>>> + Send + 'static {
    let run_id = run_state.run_id.as_str();
    let isolated = node_run_isolation(events, run_state, node_id, iter);
    let working_dir = node_working_dir(state, run_state, node_id, iter, isolated);
    let runners = state.runners().clone();
    let (run, node) = (run_id.to_string(), node_id.to_string());
    let git_ref = resume_point_ref(&run, &node, isolated.then_some(iter));
    let message = commit_message(&run, &node, iter);
    let conversation =
        find_launch_session_id(events, node_id, iter).map(|session_id| ConversationQuery {
            run_id: run.clone(),
            harness: find_launch_harness(events, node_id, iter)
                .unwrap_or_else(|| pdo_harness::registry::CLAUDE.to_string()),
            working_dir: working_dir.clone(),
            claude_root: find_launch_claude_root(events, node_id, iter),
            session_id: Some(session_id),
        });
    // A turn end: the Run lives (again, after a retry of its end).
    let gate = gate(run_id);
    gate.ended.store(false, Ordering::SeqCst);
    move || {
        let _turn = gate.turn.lock().unwrap_or_else(|e| e.into_inner());
        if gate.ended.load(Ordering::SeqCst) {
            return None;
        }
        runners.push_resume_point(
            &run,
            &working_dir,
            &git_ref,
            &message,
            conversation.as_ref(),
        )
    }
}

/// The Run ended (completed, failed, stopped, skipped, archived), as `end`
/// says: its hidden refs are deleted from its remote, on their own thread.
/// Nothing for a Run never on a provided Runner, nor for one ended while its
/// work is set aside: starting it again takes it from there, which its archive
/// rules out.
pub async fn delete_on_end(state: &Runs, end: &Event) {
    let run_id = end.run_id.as_str();
    if !state.runners().has_provider() {
        return;
    }
    let Ok(events) = load_events(state, run_id).await else {
        return;
    };
    let Some(run_state) = projection::project(&events) else {
        return;
    };
    let Some(last) = last_provided_runner(&events) else {
        return;
    };
    if end.kind != EventKind::RunArchived && work_still_aside(&events) {
        info!("run {run_id}: ended while set aside, its Point de reprise kept for a relaunch");
        return;
    }
    let last = former(state, &run_state, last);
    let runners = state.runners().clone();
    let run = run_id.to_string();
    let gate = gate(run_id);
    gate.ended.store(true, Ordering::SeqCst);
    tokio::task::spawn_blocking(move || {
        let _turn = gate.turn.lock().unwrap_or_else(|e| e.into_inner());
        match runners.delete_resume_points(&run, &last) {
            Ok(0) => {}
            Ok(n) => info!("run {run}: ended, its {n} Point(s) de reprise deleted"),
            Err(e) => warn!("run {run}: ended, its Points de reprise left on its remote: {e:#}"),
        }
    });
}

/// The provided Runner `id` the Run left, with what its remote is reached with
/// from there.
pub(crate) fn former(state: &Runs, run_state: &RunState, id: RunnerId) -> FormerRunner {
    FormerRunner {
        id,
        owner: crate::application::affectation::owner_of(run_state),
        repo: effective_repo_root(state, run_state),
    }
}

/// The last provided Runner the Run's journal assigned it to.
pub(crate) fn last_provided_runner(events: &[Event]) -> Option<RunnerId> {
    events
        .iter()
        .filter(|e| e.kind == EventKind::RunAssigned)
        .filter_map(|e| e.payload.as_ref()?.get("runner")?.as_str())
        .next_back()
        .map(RunnerId::new)
}

/// The Run just moved to the Runner it is on: its worktree there takes the
/// newest Point de reprise of the nodes that work in it (not isolated), when
/// one carries the last commit delivered. On the embedded Runner, fetched
/// with the Run's credentials on `last`, the provided Runner it left
/// (CORE-528). The commit restored; `None` when none applies, or on the
/// embedded Runner without `last`.
pub(crate) async fn restore_run_worktree(
    state: &Runs,
    run_state: &RunState,
    last: Option<&RunnerId>,
) -> Option<String> {
    let run_id = run_state.run_id.clone();
    let refs: Vec<String> = run_state
        .nodes
        .keys()
        .map(|id| resume_point_ref(&run_id, id, None))
        .collect();
    let working_dir = run_worktree(state, run_state);
    let runners = state.runners().clone();
    let run = run_id.clone();
    let last = last.cloned().map(|id| former(state, run_state, id));
    let restored = tokio::task::spawn_blocking(move || {
        runners.restore_resume_point(&run, &working_dir, &refs, last.as_ref())
    })
    .await;
    match restored {
        Ok(Ok(commit)) => commit,
        Ok(Err(e)) => {
            warn!("run {run_id}: its Point de reprise not restored: {e:#}");
            None
        }
        Err(e) => {
            warn!("run {run_id}: its Point de reprise not restored: {e}");
            None
        }
    }
}

/// An isolated node relaunched on the Runner its Run moved to: its
/// sub-worktree made there again (provisioned when new), then its Point de
/// reprise restored in it (on the embedded Runner, through `last`, the
/// provided Runner it left). The commit restored; `None` for a node that is
/// not isolated, or when none applies. `Err` when the sub-worktree cannot be
/// made.
pub(crate) async fn restore_isolated_node(
    state: &Runs,
    events: &[Event],
    run_state: &RunState,
    node: (&str, i64),
    last: Option<&RunnerId>,
) -> Result<Option<String>, String> {
    let made = make_sub_worktree(state, events, run_state, node, last, Restore::Always).await?;
    Ok(made.and_then(|made| made.restored))
}

/// A Run that ended set aside was just placed again: each isolated iteration
/// its Mise de côté held, not finished since, finds its sub-worktree there, as
/// it left it, whichever node starts first and whenever the others do: its
/// Point de reprise goes with the next end of the Run. One still there is left
/// as it stands. A failure is a warning: that node starts from its last commit
/// delivered.
pub(crate) async fn restore_nodes_set_aside(
    state: &Runs,
    events: &[Event],
    run_state: &RunState,
    last: &RunnerId,
) {
    use crate::domain::state::NodeStatus::{Completed, Skipped};
    for (node_id, iter) in iterations_set_aside(events) {
        let status = run_state.nodes.get(&node_id);
        let status = status.and_then(|node| node.lap_status(iter));
        if matches!(status, Some(Completed | Skipped)) {
            continue;
        }
        let node = (node_id.as_str(), iter);
        let made =
            make_sub_worktree(state, events, run_state, node, Some(last), Restore::WhenNew).await;
        if let Err(e) = made {
            warn!("run {}: {node_id} iter {iter}: {e}", run_state.run_id);
        }
    }
}

/// The sub-worktree of an isolated node made again on the Runner its Run is
/// still on, when it is no longer there, and its Point de reprise restored in
/// it; one still there is left as it stands. `None` when nothing was made.
pub(crate) async fn remake_missing_sub_worktree(
    state: &Runs,
    events: &[Event],
    run_state: &RunState,
    node: (&str, i64),
) -> Result<Option<SubWorktreeMade>, String> {
    let made = make_sub_worktree(state, events, run_state, node, None, Restore::WhenNew).await?;
    Ok(made.filter(|made| made.new))
}

/// When a sub-worktree takes the node's Point de reprise back, which resets
/// what it holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Restore {
    Always,
    WhenNew,
}

/// The sub-worktree of an isolated node, there for its session.
pub(crate) struct SubWorktreeMade {
    /// It was not there before.
    new: bool,
    /// The Point de reprise restored in it.
    pub restored: Option<String>,
}

/// `None` for a node that is not isolated.
async fn make_sub_worktree(
    state: &Runs,
    events: &[Event],
    run_state: &RunState,
    (node_id, iter): (&str, i64),
    last: Option<&RunnerId>,
    restore: Restore,
) -> Result<Option<SubWorktreeMade>, String> {
    if !node_run_isolation(events, run_state, node_id, iter) {
        return Ok(None);
    }
    let run_id = run_state.run_id.clone();
    let repo = effective_repo_root(state, run_state);
    let dir = node_working_dir(state, run_state, node_id, iter, true);
    let sub_branch = sub_worktree_branch(&run_id, node_id, iter);
    let base_branch = format!("pdo/run-{run_id}");
    let previous_base = merge_action::spawn_base_sha(events, node_id, iter);
    let rules = frozen_node_rules(events, node_id, iter).unwrap_or_default();
    let inherited = run_state.provisioning_rules.clone();
    let refs = vec![resume_point_ref(&run_id, node_id, Some(iter))];
    let runners = state.runners().clone();
    let (run, node) = (run_id.clone(), node_id.to_string());
    let last = last.cloned().map(|id| former(state, run_state, id));
    tokio::task::spawn_blocking(move || -> Result<Option<SubWorktreeMade>, String> {
        let made = (|| -> anyhow::Result<bool> {
            let ensured = runners.ensure_sub_worktree(
                &repo,
                &dir,
                &sub_branch,
                &base_branch,
                previous_base.as_deref(),
            )?;
            if ensured.created {
                runners.provision_node_worktree(&repo, &dir, &inherited, &rules, &base_branch)?;
            }
            Ok(ensured.created)
        })();
        let new =
            made.map_err(|e| format!("the node's sub-worktree could not be made again: {e:#}"))?;
        let mut made = SubWorktreeMade {
            new,
            restored: None,
        };
        if !new && restore == Restore::WhenNew {
            return Ok(Some(made));
        }
        // Its Point de reprise out of reach: it starts from its last commit
        // delivered, like a node of the Run's worktree.
        made.restored = runners
            .restore_resume_point(&run, &dir, &refs, last.as_ref())
            .unwrap_or_else(|e| {
                warn!("run {run}: {node}'s Point de reprise not restored: {e:#}");
                None
            });
        Ok(Some(made))
    })
    .await
    .map_err(|e| e.to_string())?
}
