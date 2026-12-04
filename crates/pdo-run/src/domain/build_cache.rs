//! The *Cache de build* and the *Purge des caches* (CONTEXT.md, ADR draft « le
//! runtime purge les caches de build d'un Run terminé »): what marks a
//! directory as a cache, what a purge reports, and which Runs a `purge_caches`
//! command may purge. Pure: the walk of the disk is the Runner's
//! ([`crate::application::ports::BuildCaches`]).

use std::path::PathBuf;

use serde::Serialize;

use crate::domain::state::RunStatus;

/// The file that marks a directory as a cache (Cache Directory Tagging,
/// <https://bford.info/cachedir/>).
pub const CACHEDIR_TAG: &str = "CACHEDIR.TAG";

/// What a valid `CACHEDIR.TAG` begins with, byte for byte. The norm says
/// nothing of what follows (Cargo writes a comment line).
pub const CACHEDIR_TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// Whether the first bytes of a `CACHEDIR.TAG` carry the norm's signature. A tag
/// without it marks nothing: its directory is not a *Cache de build*.
pub fn is_valid_cachedir_tag(head: &[u8]) -> bool {
    head.starts_with(CACHEDIR_TAG_SIGNATURE)
}

/// What one purge did: the caches removed, the bytes they held, and the
/// directories it could not remove or read (the purge goes on past them).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct PurgeReport {
    pub bytes_freed: u64,
    pub purged: Vec<PathBuf>,
    pub errors: Vec<String>,
}

/// Why a `purge_caches` command is refused, `None` when it may purge. A
/// `running` Run is building: its caches are its own. A Run en préparation
/// (CORE-441) is being cloned on its Runner. An `archived` Run has no
/// worktree left. Every other status (`awaiting_user`, `paused`, a terminal
/// one) may purge, as the ticket asks: a Run that waits on its user or is
/// paused is taken as idle, though a Node already launched may still finish
/// (CONTEXT.md, *Pause*); purging under it costs that Node a rebuild.
pub fn purge_refusal(status: &RunStatus) -> Option<&'static str> {
    match status {
        RunStatus::Running => Some("run is running: its build caches are in use"),
        RunStatus::Preparing => Some("run is being prepared: its Runner is cloning it"),
        RunStatus::Archived => Some("run is archived: its worktrees are gone"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_with_the_signature_marks_a_cache_whatever_follows() {
        assert!(is_valid_cachedir_tag(
            b"Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n"
        ));
        assert!(is_valid_cachedir_tag(CACHEDIR_TAG_SIGNATURE));
    }

    #[test]
    fn a_tag_without_the_exact_signature_marks_nothing() {
        assert!(!is_valid_cachedir_tag(b""));
        assert!(!is_valid_cachedir_tag(b"not a cache"));
        // One hex digit off, a leading blank, a truncated signature.
        assert!(!is_valid_cachedir_tag(
            b"Signature: 8a477f597d28d172789f06886806bc56"
        ));
        assert!(!is_valid_cachedir_tag(
            b" Signature: 8a477f597d28d172789f06886806bc55"
        ));
        assert!(!is_valid_cachedir_tag(b"Signature: 8a477f597d28d172789f"));
    }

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
