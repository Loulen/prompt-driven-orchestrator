//! Whether the conversation of a session can be gone back into where it is
//! launched now: on the daemon's disk, on the provided Runner of its Run, or
//! sent there from the daemon's mirror when its Run left the Runner it was on.

use std::path::{Path, PathBuf};

use pdo_runner::domain::contract::ConversationQuery;
use tracing::warn;

use crate::application::paths::effective_repo_root;
use crate::domain::state::RunState;
use crate::Runs;

/// The conversation a relaunch looks for.
pub(crate) struct Wanted<'a> {
    pub harness: &'a str,
    /// Where the session works, on the daemon's side.
    pub cwd: &'a Path,
    /// The `CLAUDE_CONFIG_DIR` it is launched with now, if any.
    pub claude_config_dir: Option<&'a str>,
    pub id: &'a str,
}

/// Whether its harness wrote the conversation `wanted` where the session of
/// `run` reads it at this launch; `None` when the core cannot tell.
pub(crate) async fn written(runs: &Runs, run: &RunState, wanted: Wanted<'_>) -> Option<bool> {
    if !pdo_harness::probes::can_read_transcript(wanted.harness) {
        return None;
    }
    let claude_root = wanted
        .claude_config_dir
        .filter(|dir| !dir.trim().is_empty())
        .map(|dir| PathBuf::from(dir).join("projects"));
    let on_daemon = runs.runners().provided_for(&run.run_id).is_none();
    if on_daemon && on_disk(runs, run, &wanted, claude_root.as_deref())? {
        return Some(true);
    }
    let query = ConversationQuery {
        run_id: run.run_id.clone(),
        harness: wanted.harness.to_string(),
        working_dir: wanted.cwd.to_path_buf(),
        claude_root,
        session_id: Some(wanted.id.to_string()),
    };
    let (runners, repo) = (runs.runners().clone(), effective_repo_root(runs, run));
    let found = tokio::task::spawn_blocking(move || {
        if on_daemon {
            return runners.place_conversation_on_daemon(&query, &repo);
        }
        match runners.conversation_on_runner(&query) {
            Some(Ok(Some(_))) => Ok(true),
            Some(Err(e)) => Err(e),
            // Not there: from what the daemon kept of it, if it did.
            Some(Ok(None)) | None => runners.send_conversation(&query),
        }
    })
    .await;
    match found {
        Ok(Ok(found)) => Some(found),
        Ok(Err(e)) => {
            warn!(
                "run {}: where the conversation of its session is cannot be told: {e:#}",
                run.run_id
            );
            // On the daemon, its disk was read: it is not there.
            on_daemon.then_some(false)
        }
        Err(_) => None,
    }
}

/// Whether the daemon's disk holds it, in the store its harness writes for
/// this Run; `None` when that store cannot be found.
fn on_disk(
    runs: &Runs,
    run: &RunState,
    wanted: &Wanted<'_>,
    claude_root: Option<&Path>,
) -> Option<bool> {
    runs.runner().home_roots().ok()?;
    let roots = runs
        .runner()
        .transcript_locations(&run.run_id, !run.sandbox.is_off());
    let claude_root = claude_root
        .filter(|_| !roots.ignores_config_dirs)
        .unwrap_or(&roots.projects_root);
    let path = pdo_harness::adapters::transcripts::resolve_transcript(
        wanted.harness,
        roots.stores.root_for(wanted.harness, claude_root),
        wanted.cwd,
        Some(wanted.id),
    );
    Some(path.is_some_and(|path| path.is_file()))
}
