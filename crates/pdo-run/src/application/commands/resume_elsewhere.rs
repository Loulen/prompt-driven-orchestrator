//! A node whose Run left the provided Runner it ran on, lost or set aside
//! (CORE-737), resumes its conversation on the Runner its Run moved to
//! (ADR-0133): its Point de reprise restored there, its conversation sent
//! from the daemon's mirror; one still on its Runner takes it from there too
//! when that Runner no longer has it. And the retry of a node whose Runner was
//! lost (« Relaunch node ») is answered by its recover.

use super::conversation::conversation_in_mirror;
use super::*;
use crate::application::affectation::Moved;
use crate::application::node::launch::{find_launch_session_id, node_run_isolation};
use crate::application::node::resumed_launch::ResumedLaunch;
use crate::application::resume_point::{remake_missing_sub_worktree, restore_isolated_node};
use crate::domain::departure::{Left, Why};
use crate::domain::recovery::{
    resumed_after_lost_runner, resumed_after_set_aside, resumed_in_a_new_sub_worktree,
    resumed_in_place, Conversation, RestoredFrom, Standing,
};
use crate::domain::set_aside::FolderThere;
use pdo_harness::registry::HarnessDescriptor;

/// A `recover_node` refusal of a node whose Run could not move, or whose
/// sub-worktree could not be made again on its new Runner.
pub(super) fn relaunch_refused(message: &str) -> Response {
    super::recover_answer::recover_conflict(
        crate::domain::recovery::RecoveryMechanism::RestartWithArtifacts,
        "relaunch_refused",
        message,
    )
}

/// Whether a node relaunched now must leave its Runner (CORE-528): its
/// iteration was interrupted by that Runner's loss, or the Run's Runner was
/// lost since its last Affectation (a node interrupted otherwise before).
pub(super) fn must_move(events: &[event::Event], node_id: &str, iter: i64) -> bool {
    crate::application::affectation::iteration_lost_its_runner(events, node_id, iter)
        || crate::application::affectation::runner_lost_since_assignment(events).is_some()
}

/// What a recovered node resumes with: the conversation it finds, what its
/// agent reads first, and, when it had to be known before, what its session
/// is launched with.
pub(super) struct Resumed {
    pub conversation: Conversation,
    pub first_message: Option<String>,
    pub launch: Option<ResumedLaunch>,
}

impl Resumed {
    /// The node restarts: a fresh agent reads its whole prompt.
    fn restarts(conversation: Conversation) -> Self {
        Self {
            conversation,
            first_message: None,
            launch: None,
        }
    }

    /// The conversation where its session reads it already; `text` is what the
    /// agent reads first, unless this conversation makes its node restart.
    fn where_it_is(conversation: Conversation, text: &str) -> Self {
        Self {
            first_message: Some(pdo_harness::steering::runtime_message(text)),
            ..Self::restarts(conversation)
        }
    }

    /// The conversation sent from the mirror, and what the agent reads first.
    fn from_mirror(launch: ResumedLaunch, text: &str) -> Self {
        Self {
            launch: Some(launch),
            ..Self::where_it_is(Conversation::SentFromMirror, text)
        }
    }
}

/// A node whose Run left the Runner it ran on: `left`, or lost and moved just
/// now (`moved`), or by an earlier relaunch (ADR-0133). On the Runner the Run
/// is on now, a provided one or the embedded one (CORE-528): its isolated
/// sub-worktree made there again and its Point de reprise restored in it;
/// then, when its harness resumes by identity and the daemon's mirror holds
/// its conversation (`found`, looked for before the Run was assigned again),
/// that conversation put where its session reads it on that Runner.
/// `SentFromMirror` with the message the resumed agent reads first, by its
/// `standing`, and its launch when it was; `AbsentFromDaemon` or `NotSent`
/// when the node restarts. The refusal when the sub-worktree cannot be made again.
pub(super) async fn resume_elsewhere(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    descriptor: Option<&HarnessDescriptor>,
    (node_id, iter): (&str, i64),
    (found, standing): (Conversation, &Standing),
    (left, moved): (Option<Left>, Option<Moved>),
) -> Result<Resumed, Box<Response>> {
    let run_id = &run_state.run_id;
    // The Runner may have come back while this relaunch waited for the Run's
    // turn (CORE-502): its node then runs on again there, and relaunching it
    // would stop the session it just got back.
    let now = crate::application::events::load_events(state, run_id)
        .await
        .unwrap_or_default();
    if crate::domain::runner_loss::came_back_meanwhile(moved.is_some(), &now, node_id, iter) {
        return Err(Box::new(relaunch_refused(
            "its Runner came back meanwhile and the node runs on again there: nothing relaunched",
        )));
    }
    let ran_on = left
        .as_ref()
        .map(|left| left.runner.clone())
        .or_else(|| crate::application::affectation::runner_lost_by(events, node_id, iter))
        .map(pdo_extension_api::RunnerId::new);
    // The provided Runner the Run left last: on the embedded Runner, its
    // Point de reprise is fetched with the Run's credentials there.
    let last = moved.as_ref().map(|m| m.lost.clone());
    let last = last.or_else(|| ran_on.clone());
    let restored = restore_isolated_node(state, events, run_state, (node_id, iter), last.as_ref())
        .await
        .map_err(|message| Box::new(relaunch_refused(&message)))?;
    match found {
        Conversation::OnDisk => {}
        // PDO reads no conversation of this harness: none it can move.
        Conversation::Unknown => return Ok(Resumed::restarts(Conversation::Unmovable)),
        _ => return Ok(Resumed::restarts(Conversation::AbsentFromDaemon)),
    }
    let sent = send_from_mirror(state, events, run_state, descriptor, (node_id, iter)).await;
    let launch = match sent {
        Ok(launch) => launch,
        Err(conversation) => return Ok(Resumed::restarts(conversation)),
    };
    let isolated = node_run_isolation(events, run_state, node_id, iter);
    let shared = moved.as_ref().map(|m| m.resume_point.clone());
    let from_point = match (isolated, &restored, &shared) {
        _ if run_state.place.no_repo => RestoredFrom::Folder {
            kept: state.folder_on(run_state, false) == FolderThere::AsLeft,
        },
        (true, Some(commit), _) | (false, _, Some(Some(commit))) => {
            RestoredFrom::ResumePoint(commit)
        }
        (true, None, _) | (false, _, Some(None)) => RestoredFrom::LastPush,
        (false, _, None) => RestoredFrom::EarlierRelaunch,
    };
    // The Runner the session ran on, not the one its Run was lost on since.
    let from = match (&left, &moved) {
        (None, Some(moved)) => moved.from.clone(),
        _ => ran_on
            .map(|id| state.runners().name_of(&id))
            .unwrap_or_else(|| "unknown".to_string()),
    };
    let now_on = runner_name_of(state, run_id);
    let why = left.map(|left| left.why);
    let text = match why.or_else(|| moved.as_ref().map(|moved| moved.why)) {
        Some(Why::SetAside) => {
            resumed_after_set_aside(&from, now_on.as_deref(), from_point, standing)
        }
        Some(Why::RunnerLost) | None => {
            resumed_after_lost_runner(&from, now_on.as_deref(), from_point, standing)
        }
    };
    let folders = state.folders_there(events, run_state, node_id, iter);
    Ok(Resumed::from_mirror(launch, &format!("{text} {folders}")))
}

/// A node whose Run is on the Runner it ran on, its conversation `found`
/// there: resumed in place, its agent told so, by its `standing` (CORE-563).
/// When that provided Runner no longer has it and the daemon's mirror does, it
/// is sent there first (CORE-737). The node's files are left as they stand,
/// unless its isolated sub-worktree is gone too: made again from its Point de
/// reprise, and its agent told that instead. The refusal when it cannot be.
pub(super) async fn resume_in_place(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    descriptor: Option<&HarnessDescriptor>,
    (node_id, iter): (&str, i64),
    (found, standing): (Conversation, &Standing),
) -> Result<Resumed, Box<Response>> {
    let runner = runner_name_of(state, &run_state.run_id);
    let runner = match runner.filter(|_| {
        found == Conversation::Missing
            && descriptor.is_some_and(|d| d.can_resume())
            && conversation_in_mirror(state, events, run_state, node_id, iter)
                == Conversation::OnDisk
    }) {
        Some(runner) => runner,
        None => return Ok(Resumed::where_it_is(found, &resumed_in_place(standing))),
    };
    let made = remake_missing_sub_worktree(state, events, run_state, (node_id, iter))
        .await
        .map_err(|message| Box::new(relaunch_refused(&message)))?;
    let sent = send_from_mirror(state, events, run_state, descriptor, (node_id, iter)).await;
    let launch = match sent {
        Ok(launch) => launch,
        Err(conversation) => return Ok(Resumed::restarts(conversation)),
    };
    let text = match made.as_ref().map(|made| made.restored.as_deref()) {
        Some(Some(commit)) => {
            resumed_in_a_new_sub_worktree(&runner, RestoredFrom::ResumePoint(commit), standing)
        }
        Some(None) => resumed_in_a_new_sub_worktree(&runner, RestoredFrom::LastPush, standing),
        None => resumed_in_place(standing),
    };
    Ok(Resumed::from_mirror(launch, &text))
}

/// The provided Runner `run_id` is on, as people read it; `None` on the
/// embedded one.
fn runner_name_of(state: &Runs, run_id: &str) -> Option<String> {
    let runner = state.runners().runner_of(run_id)?;
    Some(state.runners().name_of(&runner))
}

/// Put the conversation of `(node, iter)` that the daemon's mirror holds where
/// its session reads it on the Runner the Run is on now: what that session is
/// launched with. `Err`, what is known of the conversation then:
/// `AbsentFromDaemon` for a session without an identity, else `NotSent`.
async fn send_from_mirror(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    descriptor: Option<&HarnessDescriptor>,
    (node_id, iter): (&str, i64),
) -> Result<ResumedLaunch, Conversation> {
    let run_id = &run_state.run_id;
    let session_id =
        find_launch_session_id(events, node_id, iter).ok_or(Conversation::AbsentFromDaemon)?;
    let Some(descriptor) = descriptor.filter(|d| d.can_resume()) else {
        return Err(Conversation::NotSent);
    };
    let isolated = node_run_isolation(events, run_state, node_id, iter);
    let working_dir =
        crate::application::paths::node_working_dir(state, run_state, node_id, iter, isolated);
    let repo = crate::application::paths::effective_repo_root(state, run_state);
    // Where the resumed session reads it: under the `CLAUDE_CONFIG_DIR` its
    // launch is given now, if any — asked once, handed to the resume.
    let launch = crate::application::node::resumed_launch::resumed_launch(
        state,
        run_state,
        (node_id, iter),
        (&working_dir, &repo),
        (&descriptor.env, &[]),
    )
    .await;
    let query = pdo_runner::domain::contract::ConversationQuery {
        run_id: run_id.clone(),
        harness: descriptor.name.clone(),
        working_dir,
        claude_root: launch.claude_root(),
        session_id: Some(session_id),
    };
    let runners = state.runners().clone();
    let on_embedded = runners.runner_of(run_id).is_none();
    let sent = tokio::task::spawn_blocking(move || {
        if on_embedded {
            runners.place_conversation_on_daemon(&query, &repo)
        } else {
            runners.send_conversation(&query)
        }
    })
    .await;
    let why = match sent {
        Ok(Ok(true)) => return Ok(launch),
        Ok(Ok(false)) => return Err(Conversation::NotSent),
        Ok(Err(e)) => format!("{e:#}"),
        Err(e) => e.to_string(),
    };
    warn!("recover_node: {node_id} iter {iter}'s conversation not put on its Runner: {why}");
    Err(Conversation::NotSent)
}

/// The iteration a retry of `node_id` acts on: `iter` when it names the node's
/// current one or an item of its collection, else the current one. `None` when
/// the retry is refused, or the node absent.
pub(super) fn retried_iter(
    run_state: &state::RunState,
    node_id: &str,
    iter: Option<i64>,
) -> Option<i64> {
    let current = run_state.nodes.get(node_id)?.iter;
    let asked = iter.unwrap_or(current);
    let mut collections = run_state.collection_states.values();
    let has_item = collections.any(|collection| collection.governs(node_id));
    (asked == current || has_item).then_some(asked)
}

/// Whether a retry of `node_id` is its recover (ADR-0133, CORE-528): it is
/// an interrupted agent node, must leave its lost provided Runner
/// ([`must_move`]), and its frozen harness resumes by identity. [`recover_node`] then resumes its
/// conversation from the daemon's mirror, or restarts it from its Point de
/// reprise with the reason it could not, never an ordinary retry that says
/// nothing.
pub(super) fn retry_is_recover(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> bool {
    let interrupted = run_state
        .nodes
        .get(node_id)
        .and_then(|ns| ns.lap_status(iter))
        == Some(&state::NodeStatus::Interrupted)
        // Started again at the session cap: its row still reads as it died.
        && !crate::domain::transition_guard::node_waiting(run_state, node_id, iter);
    // A script holds no conversation: its relaunch stays an ordinary retry.
    let script =
        crate::application::node::launch::find_node_type(run_state, node_id) == Some("script");
    if !interrupted
        || script
        || !state.runners().has_provider()
        || !must_move(events, node_id, iter)
    {
        return false;
    }
    let home = state.runner().host_home();
    match crate::application::node::launch::find_launch_harness(events, node_id, iter) {
        Some(name) => pdo_harness::adapters::descriptor_file::load(&home)
            .resolve(&name)
            .is_some_and(|d| d.can_resume()),
        None => true,
    }
}

/// The retry of a node whose Runner was lost (« Relaunch node »): its
/// recover ([`retry_is_recover`]) on its iteration, answered in a retry's
/// shape (`iter`, nothing invalidated) with the mechanism and, for a
/// fallback, its reason. `None` when it is an ordinary retry.
pub(super) async fn retry_as_resume(
    state: Arc<Runs>,
    run_id: &str,
    node_id: &str,
    iter: Option<i64>,
    on_ended: OnEndedRun,
) -> Option<Response> {
    let events = load_events(&state, run_id).await.ok()?;
    let run_state = projection::project(&events)?;
    let iter = retried_iter(&run_state, node_id, iter)?;
    if !retry_is_recover(&state, &events, &run_state, node_id, iter) {
        return None;
    }
    info!("retry of {node_id} in {run_id}: its Runner was lost, it is recovered");
    let response = Box::pin(super::recover::recover_node(
        state,
        run_id.to_string(),
        node_id.to_string(),
        iter,
        on_ended,
    ))
    .await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap_or_default();
    let mut body = match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(serde_json::Value::Object(map)) => map,
        _ => serde_json::Map::new(),
    };
    if !status.is_success() {
        // Refused: told in a retry's shape, as the canvas reads it.
        let message = body
            .get("message")
            .and_then(|m| m.as_str())
            .map(String::from)
            .unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
        let refusal = crate::domain::retry_verdict::RetryRefusal::RetryRejected {
            message,
            session_killed: false,
        };
        return Some(crate::adapters::http::verdicts::retry_response(
            &crate::domain::retry_verdict::RetryVerdict::Refused(refusal),
        ));
    }
    body.insert("ok".into(), true.into());
    body.insert("iter".into(), iter.into());
    body.insert("invalidated".into(), serde_json::json!([]));
    Some((status, Json(serde_json::Value::Object(body))).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use serde_json::json;

    /// `item` ran three items of a collection, `gen` two iterations outside it.
    fn run() -> state::RunState {
        let event = |kind, node: Option<&str>, iter, payload| Event {
            id: None,
            run_id: "r".into(),
            ts: "t0".into(),
            kind,
            node_id: node.map(String::from),
            iter,
            payload: Some(payload),
        };
        let started = |node, iter| event(EventKind::NodeStarted, Some(node), Some(iter), json!({}));
        let fan = json!({ "region_id": "fan", "entry": "item", "total_items": 3 });
        projection::project(&[
            event(
                EventKind::RunStarted,
                None,
                None,
                json!({ "pipeline_name": "p" }),
            ),
            started("gen", 1),
            started("gen", 2),
            event(EventKind::CollectionStarted, None, None, fan),
            started("item", 1),
            started("item", 2),
            started("item", 3),
        ])
        .unwrap()
    }

    #[test]
    fn a_retry_acts_on_the_item_it_names_else_on_the_latest() {
        let run = run();
        assert_eq!(retried_iter(&run, "item", Some(1)), Some(1));
        assert_eq!(retried_iter(&run, "item", None), Some(3));
    }

    #[test]
    fn outside_a_collection_a_retry_acts_on_the_current_iteration_only() {
        let run = run();
        assert_eq!(retried_iter(&run, "gen", None), Some(2));
        assert_eq!(retried_iter(&run, "gen", Some(2)), Some(2));
        assert_eq!(retried_iter(&run, "gen", Some(1)), None);
        assert_eq!(retried_iter(&run, "absent", None), None);
    }
}
