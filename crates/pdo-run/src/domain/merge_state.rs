//! Where to read the **État de fusion** of a Run (CONTEXT.md): for each
//! repository it may have written to, the branch its work is read against,
//! its fork point, and where its head is: the Run's branch or snapshot while
//! they exist, else the last head its event log knows. Pure: git answers
//! the rest (`application::merge_state`).

use std::collections::HashMap;

use crate::domain::event::{Event, EventKind};
use crate::domain::run_refs::tip_branch;
use crate::domain::state::RunState;

/// The key of the `RunArchived` payload that keeps, by repository, the head
/// the Run had there when its branch and snapshots were cleaned.
pub const ARCHIVED_HEADS: &str = "heads";

/// Where the head of a Run lives in a repository while it is not archived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveHead {
    /// The Run's branch in its primary repository (`pdo/run-<id>`).
    Branch(String),
    /// The detached snapshot of a secondary repository, by its alias under
    /// `<run dir>/repos/`.
    Snapshot(String),
}

/// A repository whose Fusion is read for a Run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeSubject {
    /// The repository, its absolute path.
    pub repo: String,
    /// The branch the Run forked from; `None` when it named none (the
    /// repository's `HEAD` then).
    pub source_branch: Option<String>,
    /// The Run's fork point there; `None` for a Run older than its freeze.
    pub fork: Option<String>,
    pub live: LiveHead,
    /// The last head the event log knows there: the one kept at the archive,
    /// else (primary) the last delivery's.
    pub last_known_head: Option<String>,
}

/// The repositories of `run` whose Fusion is read, the primary
/// (`primary_repo`, its effective root) first, then each writable secondary.
/// A read-only secondary takes no commit (ADR-0047): it is left out. A Run
/// sans dépôt (CORE-383) has no git at all: none, its État de fusion is
/// « no deliverable », never « unreadable » (its run dir is no repository).
pub fn merge_subjects(run: &RunState, events: &[Event], primary_repo: &str) -> Vec<MergeSubject> {
    if run.place.no_repo {
        return Vec::new();
    }
    let archived = archived_heads(events);
    let primary = MergeSubject {
        repo: primary_repo.to_string(),
        source_branch: run.source_branch.clone(),
        fork: run.fork_sha.clone(),
        live: LiveHead::Branch(tip_branch(&run.run_id)),
        last_known_head: archived
            .get(primary_repo)
            .cloned()
            .or_else(|| last_delivered_head(events)),
    };
    let secondaries = run
        .target_repos
        .iter()
        .filter(|pin| !pin.read_only)
        .map(|pin| MergeSubject {
            repo: pin.repo.clone(),
            source_branch: pin.base_branch.clone(),
            fork: Some(pin.sha.clone()),
            live: LiveHead::Snapshot(pin.alias.clone()),
            last_known_head: archived.get(&pin.repo).cloned(),
        });
    std::iter::once(primary).chain(secondaries).collect()
}

/// The heads the last `RunArchived` kept, by repository.
fn archived_heads(events: &[Event]) -> HashMap<String, String> {
    events
        .iter()
        .rev()
        .find(|e| e.kind == EventKind::RunArchived)
        .and_then(|e| e.payload.as_ref())
        .and_then(|p| p.get(ARCHIVED_HEADS))
        .and_then(|heads| heads.as_object())
        .map(|heads| {
            heads
                .iter()
                .filter_map(|(repo, sha)| Some((repo.clone(), sha.as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default()
}

/// The Run's branch after its last delivery (`NodeDelivered.after`).
pub fn last_delivered_head(events: &[Event]) -> Option<String> {
    events
        .iter()
        .rev()
        .filter(|e| e.kind == EventKind::NodeDelivered)
        .find_map(|e| {
            e.payload
                .as_ref()?
                .get("after")?
                .as_str()
                .map(str::to_string)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::RepoPin;

    fn event(kind: EventKind, payload: Option<serde_json::Value>) -> Event {
        Event {
            id: None,
            run_id: "r1".into(),
            ts: "2026-11-30T10:00:00Z".into(),
            kind,
            node_id: Some("worker".into()),
            iter: Some(1),
            payload,
        }
    }

    fn delivered(after: &str) -> Event {
        event(
            EventKind::NodeDelivered,
            Some(serde_json::json!({ "before": "0", "after": after })),
        )
    }

    fn pin(repo: &str, alias: &str, read_only: bool) -> RepoPin {
        RepoPin {
            repo: repo.into(),
            alias: alias.into(),
            sha: format!("{alias}-fork"),
            base_branch: Some("dev".into()),
            read_only,
        }
    }

    fn run() -> RunState {
        let mut run = RunState::new("r1".into(), "solo".into());
        run.source_branch = Some("main".into());
        run.fork_sha = Some("fork".into());
        run
    }

    #[test]
    fn the_primary_is_read_against_its_source_from_its_branch_or_its_last_delivery() {
        let subjects = merge_subjects(&run(), &[delivered("a1"), delivered("a2")], "/repo");
        assert_eq!(
            subjects,
            [MergeSubject {
                repo: "/repo".into(),
                source_branch: Some("main".into()),
                fork: Some("fork".into()),
                live: LiveHead::Branch("pdo/run-r1".into()),
                last_known_head: Some("a2".into()),
            }]
        );
        assert_eq!(
            merge_subjects(&run(), &[], "/repo")[0].last_known_head,
            None
        );
    }

    #[test]
    fn the_heads_kept_at_the_archive_win_and_reach_the_writable_secondaries() {
        let mut run = run();
        run.target_repos = vec![pin("/lib", "lib", false), pin("/docs", "docs", true)];
        let archived = event(
            EventKind::RunArchived,
            Some(serde_json::json!({ "heads": { "/repo": "p9", "/lib": "l9" } })),
        );
        let subjects = merge_subjects(&run, &[delivered("a2"), archived], "/repo");
        assert_eq!(subjects.len(), 2, "the read-only secondary is left out");
        assert_eq!(subjects[0].last_known_head.as_deref(), Some("p9"));
        assert_eq!(
            subjects[1],
            MergeSubject {
                repo: "/lib".into(),
                source_branch: Some("dev".into()),
                fork: Some("lib-fork".into()),
                live: LiveHead::Snapshot("lib".into()),
                last_known_head: Some("l9".into()),
            }
        );
    }

    #[test]
    fn a_run_without_repository_has_no_repository_to_read() {
        let mut run = run();
        run.place.no_repo = true;
        run.fork_sha = None;
        assert_eq!(
            merge_subjects(&run, &[event(EventKind::RunArchived, None)], "/runs/r1"),
            [],
            "no git: nothing to read, never its run dir"
        );
    }
}
