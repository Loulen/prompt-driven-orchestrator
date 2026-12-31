//! The *Cache de build* and the *Purge des caches* (CONTEXT.md, ADR-0112): what
//! marks a cache and what a purge reports are the runner contract's
//! ([`pdo_runner::domain::build_cache`]); which Runs a `purge_caches` command
//! may purge is the decision's. Pure.

pub use pdo_runner::domain::build_cache::{
    is_valid_cachedir_tag, PurgeReport, CACHEDIR_TAG, CACHEDIR_TAG_SIGNATURE,
};

use crate::domain::state::RunStatus;

/// Why a `purge_caches` command is refused, `None` when it may purge. A
/// `running` Run is building: its caches are its own. A Run en préparation
/// (CORE-441) is still getting its workspace on its Runner. An `archived` Run has no
/// worktree left. Every other status (`awaiting_user`, `paused`, a terminal
/// one) may purge, as the ticket asks: a Run that waits on its user or is
/// paused is taken as idle, though a Node already launched may still finish
/// (CONTEXT.md, *Pause*); purging under it costs that Node a rebuild.
pub fn purge_refusal(status: &RunStatus) -> Option<&'static str> {
    match status {
        RunStatus::Running => Some("run is running: its build caches are in use"),
        RunStatus::Preparing => Some("run is being prepared: its Runner is getting its workspace"),
        RunStatus::Archived => Some("run is archived: its worktrees are gone"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_running_preparing_or_archived_run_refuses_the_purge() {
        assert!(purge_refusal(&RunStatus::Running).is_some());
        assert!(purge_refusal(&RunStatus::Preparing).is_some());
        assert!(purge_refusal(&RunStatus::Archived).is_some());
        for status in [
            RunStatus::AwaitingUser,
            RunStatus::Paused,
            RunStatus::Completed,
            RunStatus::Failed,
            RunStatus::Skipped,
            RunStatus::Halted,
        ] {
            assert_eq!(purge_refusal(&status), None, "{status:?}");
        }
    }
}
