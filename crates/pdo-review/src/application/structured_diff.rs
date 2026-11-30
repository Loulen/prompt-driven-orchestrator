//! `GET /runs/{run_id}/diff/structured[?from=<ref>&to=<ref>]` (#748, ADR-0067).

use pdo_run::domain::run_refs;

use super::failure::{Failure, Outcome};
use super::review::{RefTarget, Review};
use crate::domain::diff::StructuredDiff;

impl Review {
    /// Files → hunks → lines for a pair of Run refs, computed in the Run's
    /// **effective** repository. With no pair it is fork → worktree while the
    /// Run's worktree exists (#835: commits *and* uncommitted edits, so a
    /// running node needs no commit to be reviewed), fork → tip once it is
    /// gone; either way the range is three-dot with `.pdo/` excluded — the
    /// bounds of the LOC stat, so "counted" and "shown" agree. An explicit pair
    /// is compared two-dot (two arbitrary Run refs: a node's `before`/`after`, …).
    ///
    /// CORE-384: `repo` names a writable secondary by its alias (absent: the
    /// primary); its refs are its own (`run_refs::collect_secondary`).
    pub async fn structured_diff(
        &self,
        run_id: &str,
        repo: Option<&str>,
        from: Option<&str>,
        to: Option<&str>,
    ) -> Outcome<StructuredDiff> {
        let run = self.run(run_id).await?;
        let repo = self.repo(&run, repo)?;
        // #749: a side is a stable Run ref id (`fork`, `tip`, `worktree`,
        // `node:<id>:<iter>:before`, `live:<id>`) resolved against the log, or —
        // compatibility — a raw git ref.
        let from_ref = match repo.resolve_ref(run_id, &run, from, run_refs::FORK_ID)? {
            RefTarget::Git(r) => r,
            RefTarget::Worktree => {
                return Err(Failure::Text(
                    400,
                    "the working tree can only be the destination of a diff".into(),
                ));
            }
        };
        let to_ref = repo.resolve_ref(run_id, &run, to, repo.default_to_id())?;
        // Three-dot only for the fork → tip/worktree default (the LOC bounds);
        // any other pair is two arbitrary Run refs compared two-dot.
        let three_dot = run_refs::is_default_pair(from, to);
        let result = match to_ref {
            RefTarget::Git(to_ref) => self
                .git
                .structured(repo.path, &from_ref, &to_ref, three_dot),
            RefTarget::Worktree => {
                let Some(dir) = repo.worktree else {
                    return Err(Failure::Text(404, "run worktree not found".into()));
                };
                self.git
                    .structured_worktree(dir, &from_ref, run_refs::WORKTREE_ID, three_dot)
            }
        };
        // CORE-231: a side the caller gave as a raw revision is the likelier
        // culprit of an unknown revision than a gone branch: name it.
        let raw_revisions: Vec<&str> = [from, to]
            .into_iter()
            .flatten()
            .filter(|value| {
                matches!(
                    repo.resolve_id(run_id, &run, value),
                    run_refs::Resolved::NotAnId
                )
            })
            .collect();
        result.map_err(|e| {
            if e.unknown_revision && !raw_revisions.is_empty() {
                Failure::Text(
                    404,
                    format!(
                        "unknown ref: {}, or the Run's branch is gone (a side is a Run \
                         ref: fork, tip, worktree, node:<id>:<iter>:before, \
                         node:<id>:<iter>:after, live:<id>; or a revision of the Run's \
                         repository)",
                        raw_revisions.join(", ")
                    ),
                )
            } else if e.unknown_revision {
                Failure::Text(404, "run branch not found".into())
            } else {
                Failure::Text(500, e.message)
            }
        })
    }
}
