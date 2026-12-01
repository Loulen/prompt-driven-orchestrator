//! Where a Run's folders are (CONTEXT.md § *Racine des Runs*), and whether it
//! has a repository at all (*Run sans dépôt*), as its `RunStarted` froze them
//! (CORE-383).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The place of a Run, flattened into [`super::RunState`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct RunPlace {
    /// The Run's own folder, FROZEN from the `RunStarted` payload key
    /// `run_dir`: where its worktree (or `work/`), sub-worktrees, snapshots
    /// and run-scoped pipeline are. Written only when it is not the default
    /// `<target_repo>/.pdo/runs/<id>/`, so every Run created with no Racine
    /// des Runs (every historical one included) keeps its payload
    /// byte-identical and is read at the default. Every reader goes through
    /// `paths::run_dir`, never the instance setting: a Run never moves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub run_dir: Option<String>,
    /// A **Run sans dépôt** (ADR draft-le-run-sans-depot): launched with no
    /// repository, by choice. Its nodes work in `work/` under its run dir: no
    /// branch, commit, merge-back, delivery, Diff nor Review; only its
    /// artifacts remain. Its `target_repo` is `None` and is NEVER resolved to
    /// the daemon's root. Frozen from the `RunStarted` payload key `no_repo`,
    /// absent (and `false`) for every other Run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub no_repo: bool,
}
