//! The worktree of each Run, as an extension's
//! [`Host::run_worktree`](pdo_extension_api::Host::run_worktree) reads it
//! (API 0.38): its folder and its branch from memory, loaded from the Résumés
//! before the daemon serves ([`Runs::load_run_books`]), then kept current by
//! [`AppendEvent`](super::append_event::AppendEvent) and
//! [`Runs::forget_run`]; its presence from one look at the disk.

use pdo_extension_api::RunWorktree;
use pdo_workspace::adapters::git::worktrees::worktree_dir_for_run;

use crate::application::paths::effective_repo_of;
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
        let path = worktree_dir_for_run(
            &effective_repo_of(self, held.target_repo.as_deref()),
            run_id,
        );
        let present = !held.archived && path.join(".git").exists();
        Some(RunWorktree::new(path, tip_branch(run_id), present))
    }
}
