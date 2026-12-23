//! Pure reads of a node's frozen spawn facts off the event log: the merge-back
//! decision #503 needed (*may a conflicting merge-back be resolved in the node's
//! favour?*) and the isolation frozen at spawn (#653).
//!
//! The Merge node and its resolver are gone (ADR-0082): every isolated node
//! merges its own sub-worktree back into the Run branch when it finishes, so the
//! only merge decisions left are the merge-back ones below.
//!
//! This module is the *decision* half of the split `worktree_ops` documents: the
//! git **effect** (`MergeResult`, the shell-outs) lives there, the pure verdict
//! lives here. `spawn_base_sha` follows that rule — it reads the event log and
//! nothing else; comparing its answer to the branch's actual tip is the effect
//! layer's job.

use pdo_workspace::domain::commit_identity::CommitIdentity;

use crate::domain::event::Event;
use crate::domain::event::EventKind;

/// The commit a node's sub-worktree was cut from, as its `NodeStarted` recorded
/// it (#503, ADR-0036) — the `base_sha` payload key written by both spawn paths.
///
/// This is the whole basis of the merge-back adoption rule: the pipeline branch is
/// created from the run's base and only ever receives this run's own work, so if
/// its tip is *still* this commit, then every commit the tip has and the node's
/// branch lacks is a commit the node **started from** and rewrote (a `Ship It`
/// node rebasing onto a moved `main` rewrites exactly that). Resolving the
/// conflict in the node's favour then supersedes the run's own history and
/// nothing else.
///
/// Deliberately **structural**, not content-based: no predicate over trees or
/// paths can tell "the same work, rewritten" from "different work" — the three
/// candidates were measured against the real occurrence and all three refuse it
/// (ADR-0036 §3).
///
/// Anchored on the **last** `NodeStarted` for `(node_id, iter)`: `restart_node`
/// and `invalidate_nodes` re-spawn the same iteration, and only the most recent
/// spawn says what the current sub-worktree stands on.
///
/// Careful with the word "cut" here — #489 changed what a re-spawn does. It used
/// to re-cut the sub-worktree "from wherever the branch is then"; since
/// `ensure_sub_worktree`, a re-spawn of a still-present sub-worktree **reuses it in
/// place** and CARRIES THIS VERY VALUE FORWARD onto the new `NodeStarted`. So the
/// last spawn is still authoritative, but on a re-spawn it is authoritative because
/// it copied the original cut, not because it made a new one. Re-deriving the base
/// at reuse time would either kill the adoption rule for every restarted node or arm
/// it falsely — see ADR-0037 §6.
///
/// `None` — a run created by a pre-#503 daemon, or a spawn path that recorded no
/// base — means *no adoption*. An unknown base is not a licence to rewrite a
/// branch.
pub fn spawn_base_sha(events: &[Event], node_id: &str, iter: i64) -> Option<String> {
    node_started_sha(events, node_id, iter, "base_sha")
}

/// The Run worktree's HEAD when a **non-isolated** NodeRun started, recorded on
/// its last `NodeStarted` (`run_head_sha`). It is the `before` of that NodeRun's
/// delivery, so the commits the node made itself stay inside its pair (CORE-231).
/// A restart re-records it: the pair then starts at the restart.
///
/// `None` for an isolated NodeRun, for a Run started before it was recorded, and
/// when **another** delivery moved the Run's branch since: from the start head,
/// the pair would also hold that sibling's work, which is already its own pair.
/// The delivery then falls back to the HEAD it finds, as before.
pub fn start_head_sha(events: &[Event], node_id: &str, iter: i64) -> Option<String> {
    let started = events.iter().rposition(|e| {
        e.kind == EventKind::NodeStarted
            && e.node_id.as_deref() == Some(node_id)
            && e.iter.unwrap_or(1) == iter
    })?;
    let sibling_delivered = events[started + 1..].iter().any(|e| {
        e.kind == EventKind::NodeDelivered
            && (e.node_id.as_deref() != Some(node_id) || e.iter.unwrap_or(1) != iter)
    });
    if sibling_delivered {
        return None;
    }
    node_started_sha(events, node_id, iter, "run_head_sha")
}

fn node_started_sha(events: &[Event], node_id: &str, iter: i64, key: &str) -> Option<String> {
    events
        .iter()
        .rev()
        .find(|e| {
            e.kind == EventKind::NodeStarted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter.unwrap_or(1) == iter
        })?
        .payload
        .as_ref()?
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|sha| !sha.is_empty())
        .map(String::from)
}

/// The isolation FROZEN onto `(node_id, iter)` at spawn (#653, ADR-0060).
///
/// Anchored on the **last** `NodeStarted` for the pair, exactly like
/// [`spawn_base_sha`] above: `restart_node` and `invalidate_nodes` re-spawn the
/// same iteration, and the spawn path carries the frozen value forward onto the
/// new event rather than re-reading the document. That is what makes "an
/// isolation edit cannot move a running iteration" true — the re-spawn lands
/// back in the working directory the interrupted one left.
///
/// `None` — the node never started, or a pre-#653 run whose events say nothing —
/// means the caller falls back to the document's answer.
pub fn frozen_isolation(events: &[Event], node_id: &str, iter: i64) -> Option<bool> {
    events
        .iter()
        .rev()
        .find(|e| {
            e.kind == EventKind::NodeStarted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter.unwrap_or(1) == iter
        })?
        .payload
        .as_ref()?
        .get("isolated_worktree")?
        .as_bool()
}

/// The git identity FROZEN onto `(node_id, iter)` at spawn (CORE-43): the four
/// `GIT_AUTHOR_*` / `GIT_COMMITTER_*` variables the extensions put in the Node's
/// environment, which sign its delivery.
///
/// Anchored on the **last** `NodeStarted` for the pair, like [`spawn_base_sha`]:
/// a re-spawn asks the extensions again and freezes their answer anew. Empty —
/// no extension gave one, a pre-CORE-43 Run, or a payload this build cannot read
/// — means the daemon's own identity.
pub fn frozen_git_identity(events: &[Event], node_id: &str, iter: i64) -> CommitIdentity {
    events
        .iter()
        .rev()
        .find(|e| {
            e.kind == EventKind::NodeStarted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter.unwrap_or(1) == iter
        })
        .and_then(|e| e.payload.as_ref()?.get("git_identity").cloned())
        .and_then(|identity| serde_json::from_value(identity).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::journal::events;

    /// What an older log does not say, or says in a way nobody reads, stays unknown: the plays of
    /// `tests/use_cases/deliveries.rs` have the rest.
    #[test]
    fn what_a_start_does_not_say() {
        for start in [
            "run_started",
            "node_started n#1",
            r#"node_started n#1 {"base_sha": null, "run_head_sha": null, "git_identity": null}"#,
            r#"node_started n#1 {"base_sha": " ", "run_head_sha": " ", "git_identity": "Alice"}"#,
            r#"node_started n#2 {"base_sha": "a", "run_head_sha": "a", "isolated_worktree": true}"#,
        ] {
            let log = events(&format!("> {start}"));
            assert_eq!(spawn_base_sha(&log, "n", 1), None, "{start}");
            assert_eq!(start_head_sha(&log, "n", 1), None, "{start}");
            assert_eq!(frozen_isolation(&log, "n", 1), None, "{start}");
            assert!(frozen_git_identity(&log, "n", 1).is_empty(), "{start}");
        }
    }

    /// Only the last start of this lap of this node says it.
    #[test]
    fn the_start_that_says_it() {
        let says = |event: &str, what: &str| {
            let name = format!(r#"{{"GIT_AUTHOR_NAME": "{what}"}}"#);
            format!(
                r#"> {event} {{"base_sha": "{what}", "run_head_sha": "{what}", "isolated_worktree": {}, "git_identity": {name}}}"#,
                what == "right"
            )
        };
        let log = [
            says("run_started", "a run"),
            says("node_started n#1", "an older start"),
            says("node_started n#1", "right"),
            says("node_started m#1", "another node"),
            says("node_started n#2", "another lap"),
            says("node_awaiting_user n#1", "no start"),
        ];
        let read = |log: &[String]| {
            let log = events(&log.join("\n"));
            let identity = frozen_git_identity(&log, "n", 1);
            let name = serde_json::to_value(identity).unwrap()["GIT_AUTHOR_NAME"].clone();
            (
                spawn_base_sha(&log, "n", 1).unwrap(),
                start_head_sha(&log, "n", 1),
                frozen_isolation(&log, "n", 1).unwrap(),
                name.as_str().unwrap().to_string(),
            )
        };
        let right = || "right".to_string();
        assert_eq!(read(&log), (right(), Some(right()), true, right()));
        // What another node delivered since is in the tree this one started from no more.
        let delivered = "> node_delivered m#1".to_string();
        let waits = log[5].clone();
        let log = [&log[..], &[delivered, waits]].concat();
        assert_eq!(read(&log), (right(), None, true, right()));
    }
}
