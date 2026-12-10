//! Where the conversation a `recover_node` would resume is (ADR-0049 §3,
//! CORE-401, CORE-528): on the daemon's disk, on the provided Runner the node
//! ran on, or, for a node whose Run leaves a lost Runner, in the daemon's
//! Miroir des transcripts.

use super::*;
use crate::application::node::transcript::TranscriptLookup;

/// The question about the conversation `wanted` names, in the Run `run_id`.
fn query_of(
    run_id: &str,
    wanted: TranscriptLookup,
) -> pdo_runner::domain::contract::ConversationQuery {
    pdo_runner::domain::contract::ConversationQuery {
        run_id: run_id.to_string(),
        harness: wanted.harness,
        working_dir: wanted.working_dir,
        claude_root: wanted.claude_root,
        session_id: wanted.session_id,
    }
}

/// What the harness's store says about the conversation a re-attach would resume.
pub(crate) fn conversation_on_disk(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> crate::domain::recovery::Conversation {
    use crate::application::node::transcript::{locate, TranscriptSource};
    use crate::domain::recovery::Conversation;
    if state.runner().home_roots().is_err() {
        return Conversation::Unknown;
    }
    let roots = state
        .runner()
        .transcript_locations(&run_state.run_id, !run_state.sandbox.is_off());
    let run_dir = crate::application::paths::run_dir(state, run_state);
    match locate(events, run_state, &run_dir, node_id, iter, &roots) {
        TranscriptSource::File { path, .. } if path.is_file() => Conversation::OnDisk,
        TranscriptSource::File { .. } | TranscriptSource::NotWritten { .. } => {
            Conversation::Missing
        }
        TranscriptSource::Unavailable { .. } => Conversation::Unknown,
    }
}

/// What the daemon's Miroir des transcripts holds of the conversation of a
/// node whose Run leaves a lost Runner (CORE-528): read on the daemon's disk,
/// before any new Affectation, whichever Runner the Run goes to. `OnDisk`
/// when it holds it, `AbsentFromDaemon` when the node's harness writes a
/// conversation the mirror never got, `Unknown` when PDO reads none for it.
pub(crate) fn conversation_in_mirror(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> crate::domain::recovery::Conversation {
    use crate::application::node::transcript::{lookup, TranscriptSource};
    use crate::domain::recovery::Conversation;
    let run_dir = crate::application::paths::run_dir(state, run_state);
    let wanted = match lookup(events, run_state, &run_dir, node_id, iter) {
        Ok(wanted) => wanted,
        Err(TranscriptSource::NotWritten { .. }) => return Conversation::AbsentFromDaemon,
        Err(_) => return Conversation::Unknown,
    };
    let query = query_of(&run_state.run_id, wanted);
    let repo = effective_repo_root(state, run_state);
    if state.runners().mirror_holds_conversation(&query, &repo) {
        Conversation::OnDisk
    } else {
        Conversation::AbsentFromDaemon
    }
}

/// What the provided Runner of the Run says about the conversation a
/// re-attach would resume (CORE-401): it stayed on that Runner's disk, the
/// daemon's mirror only gets it at the node's end. `None` when the Run is on
/// the embedded Runner.
pub(super) async fn conversation_on_runner(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> Option<crate::domain::recovery::Conversation> {
    use crate::application::node::transcript::{lookup, TranscriptSource};
    use crate::domain::recovery::Conversation;
    let run_id = &run_state.run_id;
    state.runners().provided_for(run_id)?;
    let run_dir = crate::application::paths::run_dir(state, run_state);
    let wanted = match lookup(events, run_state, &run_dir, node_id, iter) {
        Ok(wanted) => wanted,
        Err(TranscriptSource::NotWritten { .. }) => return Some(Conversation::Missing),
        Err(_) => return Some(Conversation::Unknown),
    };
    let query = query_of(run_id, wanted);
    let runners = state.runners().clone();
    let answer = tokio::task::spawn_blocking(move || runners.conversation_on_runner(&query))
        .await
        .ok()??;
    Some(match answer {
        Ok(Some(_)) => Conversation::OnDisk,
        Ok(None) => Conversation::Missing,
        Err(e) => {
            warn!("recover_node: the Runner of run {run_id} could not say where {node_id} iter {iter}'s conversation is: {e:#}");
            Conversation::UntoldByRunner
        }
    })
}
