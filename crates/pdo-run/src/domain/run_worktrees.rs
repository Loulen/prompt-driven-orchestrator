//! Where the worktree of each Run is, by Run id, in memory (API 0.38): what
//! an extension's [`Host::run_worktree`](pdo_extension_api::Host::run_worktree)
//! reads, synchronously, even from its own `authorize`.
//!
//! Fed from the Résumés de Run only (ADR-0084): every Résumé at boot, then the
//! Résumé of a Run each time it starts or is archived. It holds the target
//! repository a Run works in and whether it is archived; the worktree's
//! folder and its presence on disk are the application's to work out.
//! Unlike the names, an archived Run stays held: it answers its worktree
//! absent, not unknown. Only a forgotten Run leaves. Nothing here does I/O.

use std::collections::HashMap;
use std::sync::RwLock;

use crate::domain::run_summary::RunSummary;
use crate::domain::state::RunStatus;

/// What the book holds of a Run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldWorktree {
    /// The repository the Run works in, as its Résumé records it; `None` for
    /// an old Run that recorded none (the daemon's repository, ADR-0033).
    pub target_repo: Option<String>,
    /// The run dir its Résumé records (CORE-383): `None` in its repository.
    pub run_dir: Option<String>,
    /// A Run sans dépôt (CORE-383): no worktree, its nodes work in `work/`.
    pub no_repo: bool,
    /// Whether the Run is archived: its worktree was deleted.
    pub archived: bool,
}

/// Run id → its repository and whether it is archived.
#[derive(Debug, Default)]
pub struct RunWorktreeBook(RwLock<HashMap<String, HeldWorktree>>);

impl RunWorktreeBook {
    /// What the book holds of `run_id`; `None` for a Run it does not hold.
    pub fn get(&self, run_id: &str) -> Option<HeldWorktree> {
        self.read().get(run_id).cloned()
    }

    /// Hold what `summary` says of its Run.
    pub fn apply(&self, summary: &RunSummary) {
        self.write()
            .insert(summary.run_id.clone(), held_of(summary));
    }

    /// Forget `run_id`.
    pub fn remove(&self, run_id: &str) {
        self.write().remove(run_id);
    }

    /// Hold exactly the Runs of `summaries`, dropping every other one: the
    /// loading at boot.
    pub fn replace<'a>(&self, summaries: impl IntoIterator<Item = &'a RunSummary>) {
        *self.write() = summaries
            .into_iter()
            .map(|summary| (summary.run_id.clone(), held_of(summary)))
            .collect();
    }

    // A panic while holding the lock leaves a table that is still a table:
    // keep serving it.
    fn read(&self) -> std::sync::RwLockReadGuard<'_, HashMap<String, HeldWorktree>> {
        self.0
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, HeldWorktree>> {
        self.0
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn held_of(summary: &RunSummary) -> HeldWorktree {
    HeldWorktree {
        target_repo: summary.target_repo.clone(),
        run_dir: summary.run_dir.clone(),
        no_repo: summary.no_repo,
        archived: summary.status == RunStatus::Archived,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::{Event, EventKind};
    use crate::domain::run_summary::summarize;

    fn summary(run: &str, target_repo: Option<&str>) -> RunSummary {
        let mut payload = serde_json::json!({ "pipeline_name": "p" });
        if let Some(repo) = target_repo {
            payload["target_repo"] = serde_json::json!(repo);
        }
        summarize(&[Event {
            id: None,
            run_id: run.into(),
            ts: "2026-11-30T10:00:00Z".into(),
            kind: EventKind::RunStarted,
            node_id: None,
            iter: None,
            payload: Some(payload),
        }])
        .unwrap()
    }

    fn archived(run: &str) -> RunSummary {
        RunSummary {
            status: RunStatus::Archived,
            ..summary(run, Some("/repo"))
        }
    }

    fn held(target_repo: Option<&str>, archived: bool) -> HeldWorktree {
        HeldWorktree {
            target_repo: target_repo.map(str::to_owned),
            run_dir: None,
            no_repo: false,
            archived,
        }
    }

    #[test]
    fn a_run_under_the_racine_des_runs_is_held_with_its_run_dir() {
        let book = RunWorktreeBook::default();
        let mut payload = serde_json::json!({
            "pipeline_name": "p",
            "no_repo": true,
            "run_dir": "/runs-root/r1",
        });
        payload["target_repo"] = serde_json::Value::Null;
        book.apply(
            &summarize(&[Event {
                id: None,
                run_id: "r1".into(),
                ts: "2026-11-30T10:00:00Z".into(),
                kind: EventKind::RunStarted,
                node_id: None,
                iter: None,
                payload: Some(payload),
            }])
            .unwrap(),
        );
        let held = book.get("r1").unwrap();
        assert_eq!(held.run_dir.as_deref(), Some("/runs-root/r1"));
        assert!(held.no_repo);
    }

    #[test]
    fn a_run_is_held_with_its_repository_and_an_archived_one_as_archived() {
        let book = RunWorktreeBook::default();
        book.replace(&[
            summary("r1", Some("/repo")),
            summary("r2", None),
            archived("r3"),
        ]);
        assert_eq!(book.get("r1"), Some(held(Some("/repo"), false)));
        assert_eq!(book.get("r2"), Some(held(None, false)));
        assert_eq!(book.get("r3"), Some(held(Some("/repo"), true)));
        assert_eq!(book.get("unknown"), None);
    }

    #[test]
    fn an_archiving_is_held_and_a_forgotten_run_leaves() {
        let book = RunWorktreeBook::default();
        book.apply(&summary("r1", Some("/repo")));
        book.apply(&archived("r1"));
        assert_eq!(book.get("r1"), Some(held(Some("/repo"), true)));
        book.remove("r1");
        assert_eq!(book.get("r1"), None);
        book.remove("never");
    }

    #[test]
    fn replacing_drops_every_run_not_listed() {
        let book = RunWorktreeBook::default();
        book.apply(&summary("r1", Some("/repo")));
        book.replace(&[summary("r2", None)]);
        assert_eq!(book.get("r1"), None);
        assert!(book.get("r2").is_some());
    }
}
