//! Why PDO refused the work of a node its agent completed (CORE-763): outputs
//! that do not validate, a merge-back that conflicts, a delivery that fails.
//! The node is `Interrupted` (ADR-0049), its agent holds the conversation that
//! made the work: `recover_node` tells it the reason, so that it fixes it.

use serde_json::Value;

use crate::domain::event::{Event, EventKind};
use crate::domain::last_session::last_session;

/// The work of an iteration PDO refused, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusedWork {
    /// The frontmatter of its outputs is still invalid after its retry: each
    /// violation, as its agent reads it.
    Outputs(Vec<String>),
    /// Its work conflicts with the Run's branch, in these files.
    MergeConflict {
        run_branch: String,
        files: Vec<String>,
    },
    /// Its work could not be delivered onto the Run's branch.
    Delivery(String),
}

impl RefusedWork {
    /// What interrupted `(node_id, iter)`, when it is a refusal of its work
    /// and no session ran it since: a launch given up leaves it refused. To ask
    /// of the log before a re-open is written in it.
    pub fn of(events: &[Event], node_id: &str, iter: i64) -> Option<Self> {
        let of_lap = |kind: EventKind| {
            move |e: &Event| {
                e.kind == kind
                    && e.node_id.as_deref() == Some(node_id)
                    && e.iter.unwrap_or(1) == iter
            }
        };
        let at = last_session(events, node_id, iter)?.interrupted?;
        let payload = events[at].payload.as_ref()?;
        match payload["reason_code"].as_str()? {
            "frontmatter_retry_exhausted" => {
                let violations = payload["violations"].as_array();
                let violations = violations.into_iter().flatten().map(violation);
                Some(Self::Outputs(violations.collect()))
            }
            "merge_conflict" => {
                let conflict = events[..at]
                    .iter()
                    .rfind(|e| of_lap(EventKind::MergeConflictDetected)(e))
                    .and_then(|e| e.payload.as_ref()?["conflicting_files"].as_array());
                let files = conflict.into_iter().flatten().filter_map(Value::as_str);
                Some(Self::MergeConflict {
                    run_branch: format!("pdo/run-{}", events[at].run_id),
                    files: files.map(String::from).collect(),
                })
            }
            "delivery_failed" => {
                let reason = payload["reason"].as_str().unwrap_or("unknown error");
                let error = reason.strip_prefix("delivery_failed: ").unwrap_or(reason);
                Some(Self::Delivery(error.to_string()))
            }
            _ => None,
        }
    }

    /// What its agent is told: the reason, then to fix it and complete again.
    pub fn told(&self) -> String {
        match self {
            Self::Outputs(violations) => format!(
                "PDO refused your completion: the frontmatter of your outputs is invalid{}. Fix \
                 it, then run `pdo complete` again.",
                listed(" (", violations, "; ", ")")
            ),
            Self::MergeConflict { run_branch, files } => {
                let files: Vec<String> = files.iter().map(|file| format!("`{file}`")).collect();
                format!(
                    "PDO refused your completion: your work conflicts with the Run's branch \
                     `{run_branch}`{}. Merge that branch into yours in your working directory, \
                     resolve the conflicts, commit, then run `pdo complete` again.",
                    listed(" in ", &files, ", ", "")
                )
            }
            Self::Delivery(error) => format!(
                "PDO could not deliver your work: {}. If the cause does not depend on you, say so \
                 to the person with `pdo wait-user`. Otherwise fix it, then run `pdo complete` \
                 again.",
                error.trim_end().trim_end_matches('.')
            ),
        }
    }
}

/// One violation of the refusal's payload (`{ port, field, reason }`).
fn violation(violation: &Value) -> String {
    let text = |key: &str| violation[key].as_str().unwrap_or("?");
    format!("`{}.{}`: {}", text("port"), text("field"), text("reason"))
}

/// `items` between `open` and `close`, nothing without any.
fn listed(open: &str, items: &[String], separator: &str, close: &str) -> String {
    if items.is_empty() {
        return String::new();
    }
    format!("{open}{}{close}", items.join(separator))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    fn on(node: &str, iter: i64, kind: EventKind, payload: Value) -> Event {
        Event {
            id: None,
            run_id: "r".into(),
            ts: "2026-12-31T10:00:00Z".into(),
            kind,
            node_id: Some(node.into()),
            iter: Some(iter),
            payload: Some(payload),
        }
    }

    fn started() -> Event {
        on("w", 1, EventKind::NodeStarted, json!({}))
    }

    pub(crate) fn outputs_refused() -> Value {
        json!({
            "reason": "frontmatter_retry_exhausted: node w failed output validation after retry at iter 1",
            "reason_code": "frontmatter_retry_exhausted",
            "violations": [
                { "port": "out", "field": "verdict", "reason": "value 'maybe' not in allowed values" },
                { "port": "out", "field": "score", "reason": "expected int" },
            ],
        })
    }

    /// The work of `w` refused by `interruption`, after `before`.
    fn refused(before: Vec<Event>, interruption: Value) -> Option<RefusedWork> {
        let mut events = vec![started()];
        events.extend(before);
        events.push(on("w", 1, EventKind::NodeInterrupted, interruption));
        RefusedWork::of(&events, "w", 1)
    }

    #[test]
    fn refused_outputs_carry_their_violations() {
        let work = refused(vec![], outputs_refused()).unwrap();
        assert_eq!(
            work,
            RefusedWork::Outputs(vec![
                "`out.verdict`: value 'maybe' not in allowed values".into(),
                "`out.score`: expected int".into(),
            ])
        );
        let told = work.told();
        assert!(told.contains("`out.verdict`: value 'maybe'"), "{told}");
        assert!(told.contains("`out.score`: expected int"), "{told}");
    }

    #[test]
    fn a_merge_conflict_carries_the_files_and_the_branch_of_the_run() {
        let conflict = |node: &str, files: Value| {
            let payload = json!({ "conflicting_files": files });
            on(node, 1, EventKind::MergeConflictDetected, payload)
        };
        let before = vec![
            conflict("w", json!(["old.rs"])),
            conflict("w", json!(["a.rs", "b.rs"])),
            conflict("other", json!(["c.rs"])),
        ];
        let reason = json!({ "reason": "merge_conflict: x", "reason_code": "merge_conflict" });
        let work = refused(before, reason.clone()).unwrap();
        assert_eq!(
            work,
            RefusedWork::MergeConflict {
                run_branch: "pdo/run-r".into(),
                files: vec!["a.rs".into(), "b.rs".into()],
            }
        );
        let told = work.told();
        assert!(told.contains("`pdo/run-r` in `a.rs`, `b.rs`."), "{told}");

        let without_files = refused(vec![], reason).unwrap().told();
        assert!(
            without_files.contains("`pdo/run-r`. Merge"),
            "{without_files}"
        );
    }

    #[test]
    fn a_failed_delivery_carries_its_error() {
        let reason = "delivery_failed: could not deliver w iter-1: push refused";
        let interruption = json!({ "reason": reason, "reason_code": "delivery_failed" });
        let work = refused(vec![], interruption).unwrap();
        let error = "could not deliver w iter-1: push refused";
        assert_eq!(work, RefusedWork::Delivery(error.into()));
        assert!(work.told().contains(error), "{}", work.told());
    }

    #[test]
    fn every_refusal_ends_on_completing_again() {
        for work in [
            RefusedWork::Outputs(vec![]),
            RefusedWork::MergeConflict {
                run_branch: "b".into(),
                files: vec![],
            },
            RefusedWork::Delivery("e".into()),
        ] {
            let told = work.told();
            assert!(told.ends_with("then run `pdo complete` again."), "{told}");
        }
    }

    #[test]
    fn only_the_last_interruption_of_the_iteration_itself_is_a_refusal() {
        let died = json!({ "reason": "session_died: gone", "reason_code": "session_died" });
        assert_eq!(refused(vec![], died.clone()), None);
        assert_eq!(refused(vec![], json!({ "reason": "old event" })), None);

        let refusal = || on("w", 1, EventKind::NodeInterrupted, outputs_refused());
        assert_eq!(refused(vec![refusal(), started()], died), None);

        let started_since = [started(), refusal(), started()];
        assert_eq!(RefusedWork::of(&started_since, "w", 1), None);

        // A « Reopen » whose harness is missing does not lift it.
        let missing = json!({ "reason_code": "harness_binary_missing" });
        let given_up = on("w", 1, EventKind::NodeInterrupted, missing);
        let reopened = [started(), refusal(), started(), given_up.clone(), given_up];
        assert!(RefusedWork::of(&reopened, "w", 1).is_some());

        let another_lap = on("w", 2, EventKind::NodeStarted, json!({}));
        let events = [started(), refusal(), another_lap];
        assert!(RefusedWork::of(&events, "w", 1).is_some());
        assert_eq!(RefusedWork::of(&events, "w", 2), None);
        assert_eq!(RefusedWork::of(&events, "other", 1), None);
    }
}
