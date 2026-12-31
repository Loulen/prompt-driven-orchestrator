//! The Runner's end of the Point de reprise (ADR-0133, revision 2): a node's
//! work in progress pushed on its hidden ref at its turn end, restored on
//! this Runner's clone of a Run that comes from a lost one, and the
//! conversation the daemon's mirror sends, written where its harness reads it.

use std::path::Path;
use std::time::Duration;

use tracing::info;

use super::RunnerSide;
use crate::adapters::{files, resume_point};
use crate::application::sandboxes::Sandboxes;
use crate::domain::contract::{ConversationQuery, FileBlob, PushedResumePoint};

/// The longest a push waits for the daemon to hold the whole conversation.
const RELAYED_AT_MOST: Duration = Duration::from_secs(10);

/// Commit `working_dir`'s work in progress and push it as `git_ref`, with
/// the remote and credentials of the Run's clone, and relay `conversation`
/// whole to the daemon's mirror (CORE-763). The commit, and the annexes of that
/// conversation. Refused when the mirror does not hold it all: the Run would
/// leave without what was said last.
pub(super) fn push(
    side: &RunnerSide,
    run_id: &str,
    (working_dir, git_ref, message): (&Path, &str, &str),
    conversation: Option<&ConversationQuery>,
) -> anyhow::Result<PushedResumePoint> {
    let run = side.run(run_id)?;
    // The outputs travel apart from the Point de reprise (git only, ADR-0133):
    // relayed now, the daemon holds them at the latest at this turn end.
    side.relay_folders_of_run(run_id);
    // Without a repository, no commit: the conversation and the artifacts
    // alone reach the daemon.
    let commit = match &run.url {
        Some(url) => {
            let commit = resume_point::commit_work(working_dir, message)?;
            resume_point::push(working_dir, url, &commit, git_ref, &run.git_env)?;
            info!("run {run_id}: Point de reprise {commit} pushed as {git_ref}");
            commit
        }
        None => String::new(),
    };
    let annexes = conversation
        .map(|query| annexes_of(side, query))
        .unwrap_or_default();
    // Last, so that the mirror holds what was said up to the answer.
    let session = conversation.and_then(|query| query.session_id.as_deref());
    let relayed = session.is_none_or(|session| {
        side.transcripts.relay_conversation(
            &side.home,
            (run_id, session),
            &|m| side.send(m),
            RELAYED_AT_MOST,
        )
    });
    anyhow::ensure!(
        relayed,
        "the daemon does not hold its whole conversation after {} s",
        RELAYED_AT_MOST.as_secs()
    );
    Ok(PushedResumePoint { commit, annexes })
}

/// The annex conversations of the conversation `query` names on this
/// Runner (`claude`'s subagents), compressed, relative to its folder.
fn annexes_of(side: &RunnerSide, query: &ConversationQuery) -> Vec<FileBlob> {
    let Some(session_id) = query.session_id.as_deref() else {
        return Vec::new();
    };
    let locations = side.embedded.transcript_locations(&query.run_id, false);
    let claude_root = query
        .claude_root
        .clone()
        .unwrap_or_else(|| locations.projects_root.clone());
    let store = locations.stores.root_for(&query.harness, &claude_root);
    pdo_harness::adapters::transcripts::conversation_files(
        &query.harness,
        store,
        &query.working_dir,
        session_id,
    )
    .into_iter()
    // The first is the transcript itself, relayed whole by the push.
    .skip(1)
    .filter_map(|(path, rel)| files::gzip_blob(&path, &rel))
    .collect()
}

/// Restore into `working_dir` the newest of `refs` that carries its HEAD.
pub(super) fn restore(
    side: &RunnerSide,
    run_id: &str,
    working_dir: &Path,
    refs: &[String],
) -> anyhow::Result<Option<String>> {
    let run = side.run(run_id)?;
    let Some(url) = &run.url else {
        return Ok(None);
    };
    let restored = resume_point::restore(working_dir, url, refs, &run.git_env)?;
    match &restored {
        Some(commit) => info!(
            "run {run_id}: Point de reprise {commit} restored in {}",
            working_dir.display()
        ),
        None => info!(
            "run {run_id}: no Point de reprise newer than {} to restore",
            working_dir.display()
        ),
    }
    Ok(restored)
}

/// Write `files` into the folder where `harness` keeps the conversations of
/// `working_dir` on this Runner, under `claude_root` when the node has its
/// own. A file that goes on from the one received is kept: the mirror may
/// miss the end of a conversation this Runner held (CORE-763). How many were
/// written.
pub(super) fn write_conversation(
    side: &RunnerSide,
    run_id: &str,
    harness: &str,
    (working_dir, claude_root): (&Path, Option<&Path>),
    files: &[FileBlob],
) -> anyhow::Result<usize> {
    let folder = pdo_harness::adapters::transcripts::conversation_dir_name(harness, working_dir)
        .ok_or_else(|| anyhow::anyhow!("`{harness}` keeps no conversation by working directory"))?;
    let locations = side.embedded.transcript_locations(run_id, false);
    let store = locations
        .stores
        .root_for(harness, claude_root.unwrap_or(&locations.projects_root))
        .join(folder);
    let mut behind = Vec::with_capacity(files.len());
    for file in files {
        if !files::goes_on_from(&store, file)? {
            behind.push(file.clone());
        }
    }
    let written = files::write_all(&store, &behind)?;
    info!(
        "run {run_id}: {written} file(s) of a `{harness}` conversation written under {}",
        store.display()
    );
    Ok(written)
}
