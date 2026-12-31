//! The Run's side of its sandbox: what the run context hands the Runner —
//! a Run's frozen choice and paths — to bring its container up, stage a
//! harness, merge its transcripts back. The container itself, its staged
//! home and Docker are the Runner's (CORE-387).

use std::path::Path;

use anyhow::Result;
use pdo_runner::application::sandboxes::{SandboxPrepError, SandboxRequest};
use pdo_sandbox::domain::frozen::FrozenSandbox;

use crate::domain::state::RunState;
use crate::Runs;

/// The sandbox half of a Run's projection.
fn frozen(run_state: &RunState) -> FrozenSandbox {
    FrozenSandbox {
        run_id: run_state.run_id.clone(),
        entries: run_state.sandbox_entries.clone(),
        entries_raw_error: run_state.sandbox_raw_errors.entries.clone(),
        env: run_state.sandbox_env.clone(),
        env_raw_error: run_state.sandbox_raw_errors.env.clone(),
        image: run_state.sandbox_image.clone(),
        image_raw_error: run_state.sandbox_raw_errors.image.clone(),
    }
}

/// What the Runner prepares a Run's container from.
pub fn request(state: &Runs, run_state: &RunState) -> SandboxRequest {
    let repo_root = crate::application::paths::effective_repo_root(state, run_state);
    let run_worktree = crate::application::paths::run_worktree(state, run_state);
    // CORE-383: a run dir the repository mount does not cover (under the
    // Racine des Runs) is mounted at its identical path too, like a writable
    // secondary's `.git`.
    let run_dir = crate::application::paths::run_dir(state, run_state);
    // ADR-0047: the `.git` of every WRITABLE secondary — outside `repo_root`, so the
    // single repo mount does not cover it. Read-only secondaries get nothing.
    let writable_secondary_gitdirs = run_state
        .target_repos
        .iter()
        .filter(|pin| !pin.read_only)
        .map(|pin| Path::new(&pin.repo).join(".git"))
        .chain((!run_dir.starts_with(&repo_root)).then_some(run_dir))
        .collect();
    SandboxRequest {
        run_id: run_state.run_id.clone(),
        mode: run_state.sandbox.clone(),
        frozen: frozen(run_state),
        repo_root,
        run_worktree,
        writable_secondary_gitdirs,
    }
}

/// Bring a sandboxed Run's container up; `for_nodes` also checks that the
/// mounted `pdo` starts in it and that it reaches the daemon (what a Run needs
/// before its container receives a node).
///
/// Fails (loud) when the Run's **frozen** staging-profile selection cannot be
/// resolved (#432) — a sandboxed Run must never fall back to a half-configured
/// container, or to a *different* home content, silently.
pub async fn prepare(
    state: &Runs,
    run_state: &RunState,
    for_nodes: bool,
) -> Result<(), SandboxPrepError> {
    state
        .runner()
        .prepare_sandbox(request(state, run_state), for_nodes)
        .await
}

/// Merge a Run's staged transcripts back at its terminal transition (#408), so
/// cost + stale-detection see them once the staging is eventually purged. No-op
/// for `off`. Never fails / slows the caller: the Runner merges detached
/// (ADR-0023).
pub async fn merge_back_best_effort(state: &Runs, run_id: &str) {
    let Some((_, run_state)) = crate::application::events::reload_run_state(state, run_id).await
    else {
        return;
    };
    if run_state.sandbox.is_off() {
        return;
    }
    state.runner().merge_back_transcripts(run_id);
}

/// Fill `harness`'s staging set into a sandboxed Run's staging **once per Run**, and
/// return the env the session's `docker exec` must carry (#708, ADR-0063 §3). A
/// no-op (empty env) for `off`. Hard error when the set cannot be copied: a session
/// on an unfillable home would hang on a dialog.
pub fn stage_harness_set(
    state: &Runs,
    run_state: &RunState,
    harness: &str,
    trusted_root: &Path,
) -> Result<Vec<(String, String)>> {
    if run_state.sandbox.is_off() {
        return Ok(Vec::new());
    }
    state
        .runner()
        .stage_harness_set(&run_state.run_id, harness, trusted_root)
}
