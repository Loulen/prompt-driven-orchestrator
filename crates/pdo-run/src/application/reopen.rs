//! The re-open a targeted command embeds on a terminal Run (ADR-0049).

use anyhow::Result;

use crate::application::events::append_event;
use crate::application::events::{load_events, reload_run_state};
use crate::application::node::primitives;
use crate::application::paths::{resolve_run_pipeline_path, run_worktree};
use crate::domain::{event, loop_region, projection, state, transition_guard};
use crate::Runs;
use pdo_pipeline::domain::pipeline;

/// What a command that starts a node again does to a Run that ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnEndedRun {
    /// A person's gesture: it re-opens the Run (ADR-0049).
    Reopen,
    /// The relaunch of a Runner provider: only a person re-opens a Run that
    /// ended (ADR-0009 amended), it is refused.
    Refuse,
}

impl OnEndedRun {
    /// Why the command starts nothing in `run`, read now: it ended, or a
    /// cancel paused it on the way to its end. Not [`needs_reopen`], also true
    /// of a Run parked by the loss of its Runner, which a provider relaunches.
    pub(crate) fn refusal(self, run: &state::RunState) -> Option<String> {
        let refused = self == Self::Refuse && !transition_guard::run_accepts_lifecycle(&run.status);
        refused.then(|| {
            format!(
                "run {} is {:?}: nothing relaunched, a person can relaunch the node",
                run.run_id, run.status
            )
        })
    }
}

/// The audit of a command that starts a node again, and what the command does
/// to a Run that ended.
#[derive(Debug)]
pub struct IssuedCommand {
    pub event: event::Event,
    pub on_ended: OnEndedRun,
}

impl IssuedCommand {
    /// Write the re-open an ended Run needs, asked of its log as it reads now,
    /// then the audit. `Err`: refused, or the log refuses it. To call with the
    /// admission lock held, which holds the end of the Run back; its pause,
    /// the first step of a cancel, is held back here.
    pub(crate) async fn write(self, state: &Runs, run_id: &str) -> Result<()> {
        let _pause_held_back = state.hold_pause().await;
        match reload_run_state(state, run_id).await {
            Some((_, run)) => {
                if let Some(why) = self.on_ended.refusal(&run) {
                    anyhow::bail!(why);
                }
                embed_reopen_for_targeted_command(state, run_id, run).await?;
            }
            None if self.on_ended == OnEndedRun::Refuse => {
                anyhow::bail!("run {run_id} cannot be read: nothing relaunched");
            }
            None => {}
        }
        append_event(state, &self.event).await.map(drop)
    }
}

/// Embed a re-open in a **targeted** human command (ADR-0049): retry / restart /
/// start / complete / inject on a terminal (or incident-parked) Run re-open it
/// **atomically** — one round-trip, no "resume then act" race, no re-fail window.
/// This is the human's own gesture reopening the Run; the runtime never reopens of
/// its own initiative (ADR-0009 amended).
///
/// If the Run needs re-opening (terminal & non-archived, or `AwaitingUser` on an
/// incident), it appends the same `reopen_run` `CommandIssued` the global reopen
/// uses — lifting the Run to `Running`, freezing satisfied `(node, iter)` and
/// dropping interrupted nodes so they re-drive (anti-#221) — then returns the
/// **re-projected** state so the caller's own guard runs against a live Run.
/// Otherwise (already live, or `Archived`) it returns the state unchanged and the
/// caller's guard decides. Returns `Err` only on a DB failure.
pub async fn embed_reopen_for_targeted_command(
    state: &Runs,
    run_id: &str,
    run_state: state::RunState,
) -> Result<state::RunState> {
    if !needs_reopen(&run_state) {
        return Ok(run_state);
    }
    append_reopen(state, &run_state, "reopen_run").await?;
    let events = load_events(state, run_id).await?;
    Ok(projection::project(&events).unwrap_or(run_state))
}

/// Write the re-open of `ended`, the Run as projected before it.
///
/// Re-opening a Run that is `Halted`, or parked by its routing, takes back its
/// verdict on the branches not taken (CORE-667): a settled node is never
/// launched again by the routing, so a skip left in place would block the
/// raised cap, the started node or the edited condition the Run is re-opened
/// for. If nothing changed, its next end or park skips them again. A
/// `force_route` takes back its own ([`append_reopen_for_route`]).
pub async fn append_reopen(state: &Runs, ended: &state::RunState, command: &str) -> Result<()> {
    append_reopen_but_for(state, ended, command, &[]).await
}

/// The re-open a command on the bounds of a loop embeds: [`append_reopen`], but
/// for the nodes a person stopped, which only a person starts again.
pub(super) async fn append_reopen_for_loop(state: &Runs, ended: &state::RunState) -> Result<()> {
    let still_stopped = stopped_by_a_person(ended);
    append_reopen_but_for(state, ended, "resume_run", &still_stopped).await
}

async fn append_reopen_but_for(
    state: &Runs,
    ended: &state::RunState,
    command: &str,
    still_stopped: &[String],
) -> Result<()> {
    let mut pruned: Vec<String> = Vec::new();
    if ended.status == state::RunStatus::Halted || ended.is_parked_by_routing() {
        pruned.extend(ended.nodes.keys().filter(|id| ended.is_pruned(id)).cloned());
        pruned.sort();
    }
    let mut event = reopen_event(&ended.run_id, command);
    keep_stopped(&mut event, still_stopped);
    take_back_skips(state, ended, &pruned, &mut event);
    append_event(state, &event).await?;
    Ok(())
}

/// The re-open a `force_route` embeds: the route already took back the skips it
/// reaches, and the other branches are still not taken. The nodes `still_stopped`
/// are not run again.
pub(super) async fn append_reopen_for_route(
    state: &Runs,
    run_id: &str,
    still_stopped: &[String],
) -> Result<()> {
    let mut event = reopen_event(run_id, "resume_run");
    keep_stopped(&mut event, still_stopped);
    append_event(state, &event).await?;
    Ok(())
}

/// The stopped nodes of a Run that waits for its user, sorted: a person stopped
/// them. None in a Run that ended, which stopped its nodes itself: they run again.
pub(super) fn stopped_by_a_person(run: &state::RunState) -> Vec<String> {
    if run.status != state::RunStatus::AwaitingUser {
        return Vec::new();
    }
    let mut stopped: Vec<String> = run
        .nodes
        .values()
        .filter(|n| n.status == state::NodeStatus::Stopped)
        .map(|n| n.node_id.clone())
        .collect();
    stopped.sort_unstable();
    stopped
}

/// Have `reopen` leave the nodes `still_stopped` as they are.
fn keep_stopped(reopen: &mut event::Event, still_stopped: &[String]) {
    if let Some(payload) = reopen
        .payload
        .as_mut()
        .filter(|_| !still_stopped.is_empty())
    {
        payload[event::STILL_STOPPED] = serde_json::json!(still_stopped);
    }
}

/// Have `command`, a `CommandIssued` or the `LoopIterStarted` of a lap about to
/// be written, reset the `pruned` nodes of `run` to « not started », and remove
/// the empty outputs their skip left. The event carries the whole reset
/// ([`event::RESET_NODES`]): between two resets, a pruning pass would skip again a node already reset, for the
/// sake of one that is not yet.
///
/// The folders and any other file stay: the command may have written the user's
/// there already (`inject_artifact`, the inputs of a Start). A member of a
/// bounded loop keeps its outputs: they may be an earlier lap's (CORE-681).
pub(crate) fn take_back_skips(
    state: &Runs,
    run: &state::RunState,
    pruned: &[String],
    command: &mut event::Event,
) {
    if pruned.is_empty() {
        return;
    }
    if let Some(payload) = command.payload.as_mut() {
        payload[event::RESET_NODES] = serde_json::json!(pruned);
    }
    let yaml = std::fs::read_to_string(resolve_run_pipeline_path(state, run));
    let Some(parsed) = yaml.ok().and_then(|y| pipeline::parse_pipeline(&y).ok()) else {
        return;
    };
    let artifacts_dir = run_worktree(state, run).join(".pdo").join("artifacts");
    for node_id in pruned {
        if loop_region::bounded_region_for_member(&parsed.pipeline, node_id).is_none() {
            let iter = run.nodes[node_id].iter;
            primitives::remove_skip_outputs(&parsed.pipeline, node_id, iter, &artifacts_dir);
        }
    }
}

/// The state a targeted command's guard would see once its re-open is embedded,
/// **without writing it**. A command that can still be refused asks its guard
/// against this preview first, so a refusal leaves a terminal Run terminal; only
/// an allowed command then calls [`embed_reopen_for_targeted_command`].
pub fn preview_reopen(events: &[event::Event], run_state: state::RunState) -> state::RunState {
    if !needs_reopen(&run_state) {
        return run_state;
    }
    let mut with_reopen = events.to_vec();
    with_reopen.push(reopen_event(&run_state.run_id, "reopen_run"));
    projection::project(&with_reopen).unwrap_or(run_state)
}

/// Does a targeted command on this Run embed a re-open (ADR-0049)?
pub fn needs_reopen(run_state: &state::RunState) -> bool {
    (run_state.status.is_terminal() && run_state.status != state::RunStatus::Archived)
        || (run_state.status == state::RunStatus::AwaitingUser
            && run_state.awaiting_reason.is_some()
            // #588: a declared wait carries a prose reason too, but it is not an
            // incident — nothing to reopen, the agent is simply asking.
            && !run_state.is_declared_wait())
}

/// Does a command on the routing (`force_route`, a region's) re-open this Run?
/// Narrower than [`needs_reopen`]: a completed Run stays completed.
pub fn routing_reopens(run_state: &state::RunState) -> bool {
    matches!(
        run_state.status,
        state::RunStatus::Halted | state::RunStatus::Failed
    ) || (run_state.status == state::RunStatus::AwaitingUser && run_state.awaiting_reason.is_some())
}

fn reopen_event(run_id: &str, command: &str) -> event::Event {
    event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: None,
        iter: None,
        payload: Some(serde_json::json!({ "command": command })),
    }
}
