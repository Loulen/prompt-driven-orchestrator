//! The target repository a write names (ADR-0033): required, trimmed, and a
//! git repository on this machine.

use std::path::PathBuf;

use crate::adapters::git::repository::validate_target_repo;

/// The message every write boundary returns when no target repo was named.
/// Actionable on purpose: the caller must learn *what* to pass.
pub const TARGET_REPO_REQUIRED: &str =
    "target_repo is required: name the absolute path of the git \
    repository this must work in — the daemon's own working directory is not a default";

/// Resolve a **required** target repo at a write boundary (ADR-0033).
///
/// Trims once and treats the trimmed value as canonical. The single source of the
/// rule for every write surface; the read side (`effective_repo_root`) deliberately
/// does NOT use it and keeps its fallback for historical runs.
pub fn required_target_repo(field: Option<&str>) -> Result<PathBuf, String> {
    match field.map(str::trim) {
        Some(p) if !p.is_empty() => validate_target_repo(p),
        _ => Err(TARGET_REPO_REQUIRED.to_string()),
    }
}
