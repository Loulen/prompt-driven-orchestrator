//! The worktree of each Run, as an extension's
//! [`Host::run_worktree`](pdo_extension_api::Host::run_worktree) reads it
//! (API 0.38): its folder and its branch from memory, loaded from the Résumés
//! before the daemon serves ([`Runs::load_run_books`]), then kept current by
//! [`AppendEvent`](super::append_event::AppendEvent) and
//! [`Runs::forget_run`]; its presence from one look at the disk.

use pdo_extension_api::RunWorktree;

use crate::application::paths::{run_dir_of, shared_tree_in};
use crate::domain::run_refs::tip_branch;
use crate::Runs;

impl Runs {
    /// The worktree of `run_id`'s primary repository, the Run's branch, and
    /// whether the worktree is on disk; absent for an archived Run (its
    /// worktree was deleted), `None` for a Run the daemon does not know or
    /// forgot. Synchronous and quick: never reads the store, never runs git,
    /// only looks for the worktree's `.git` on disk.
    pub fn run_worktree(&self, run_id: &str) -> Option<RunWorktree> {
        let held = self.run_worktrees.get(run_id)?;
        // CORE-383: in its run dir, wherever the Racine des Runs put it; a Run
        // sans dépôt's `work/` is no worktree, and answers absent.
        let run_dir = run_dir_of(
            &self.repo_root,
            run_id,
            held.run_dir.as_deref(),
            held.target_repo.as_deref(),
        );
        let path = shared_tree_in(&run_dir, held.no_repo);
        let present = !held.archived && path.join(".git").exists();
        Some(RunWorktree::new(path, tip_branch(run_id), present))
    }
}
