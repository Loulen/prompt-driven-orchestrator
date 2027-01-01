//! What a command on the routing answers (ADR-0025): the state of the Run after
//! it, the nodes it started, and `noop` when it changed nothing.

use super::*;

/// What a command compares of a Run, before and after it, to say `noop`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Standing {
    status: state::RunStatus,
    /// What a parked Run waits for, and the loop it is about: parked again for
    /// another reason, the Run asks its user something else.
    parked_on: (Option<String>, Option<String>),
    /// The nodes that wait for a session slot, each at its lap.
    waiting: std::collections::BTreeSet<(String, i64)>,
}

impl Standing {
    pub(super) fn of(run: &state::RunState) -> Self {
        let waiting = run.nodes.values();
        Self {
            status: run.status.clone(),
            parked_on: (
                run.awaiting_reason_code.clone(),
                run.awaiting_region_id.clone(),
            ),
            waiting: waiting
                .filter(|n| n.status == state::NodeStatus::Waiting)
                .map(|n| (n.node_id.clone(), n.iter))
                .collect(),
        }
    }
}

impl ReEvalSummary {
    /// The `200` of a command that found the Run at `before`.
    pub(super) async fn answer(self, state: &Runs, run_id: &str, before: &Standing) -> Response {
        match load_projected(state, run_id).await {
            Ok((_, after)) => {
                (StatusCode::OK, Json(self.into_body(before, &after))).into_response()
            }
            Err(refusal) => *refusal,
        }
    }

    /// `run_status` always; then `spawned`, or the `reason` nothing started, with
    /// `noop` when the Run stands as it did.
    pub(super) fn into_body(self, before: &Standing, after: &state::RunState) -> serde_json::Value {
        let mut body = serde_json::json!({ "ok": true, "run_status": after.status });
        if !self.spawned.is_empty() {
            let spawned = self.spawned.into_iter();
            body["spawned"] = spawned
                .map(|(node_id, iter)| serde_json::json!({ "node_id": node_id, "iter": iter }))
                .collect();
            return body;
        }
        let changed = Standing::of(after) != *before;
        if !changed {
            body["noop"] = true.into();
        }
        body["reason"] = self.reason(changed, after).into();
        body
    }

    /// Why no node started.
    fn reason(self, changed: bool, after: &state::RunState) -> String {
        use state::RunStatus::{Archived, AwaitingUser, Completed, Skipped};
        if !changed && matches!(after.status, Completed | Skipped | Archived) {
            return format!("the run is already {}", status_word(&after.status));
        }
        match self.terminal {
            Some(ReEvalTerminal::Completed) => "run completed".to_string(),
            Some(ReEvalTerminal::Halted(msg)) => format!("run halted: {msg}"),
            Some(ReEvalTerminal::Interrupted(msg)) => parked(&msg),
            Some(ReEvalTerminal::Asked(end)) => end.to_string(),
            None if !self.skipped.is_empty() => self.skipped.join("; "),
            None => match after.awaiting_reason.as_deref() {
                // A question is no incident: the Run may even be at work.
                Some(asked) if after.is_declared_wait() => {
                    format!("a node waits for its user: {asked}")
                }
                Some(why) if after.status == AwaitingUser => parked(why),
                _ => "no eligible spawn".to_string(),
            },
        }
    }
}

fn parked(why: &str) -> String {
    format!("run interrupted (awaiting user): {why}")
}

/// `status` as the API writes it.
fn status_word(status: &state::RunStatus) -> String {
    let word = serde_json::json!(status);
    word.as_str().unwrap_or_default().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use state::{RunState, RunStatus};

    fn run(status: RunStatus) -> RunState {
        let mut run = RunState::new("r1".into(), "p".into());
        run.status = status;
        run
    }

    fn parked_on(code: &str) -> RunState {
        let mut run = run(RunStatus::AwaitingUser);
        run.awaiting_reason_code = Some(code.into());
        run.awaiting_reason = Some(format!("{code}: why"));
        run
    }

    /// A node asks its user `question`: no incident, so no code.
    fn asking(question: &str) -> RunState {
        let log = [
            (event::EventKind::RunStarted, None),
            (event::EventKind::NodeStarted, None),
            (event::EventKind::NodeAwaitingUser, Some(question)),
        ];
        let log = log.map(|(kind, message)| event::Event {
            id: None,
            run_id: "r1".into(),
            ts: "2026-12-31T00:00:00Z".into(),
            node_id: (kind != event::EventKind::RunStarted).then(|| "docs".into()),
            iter: Some(1),
            kind,
            payload: Some(serde_json::json!({ "pipeline_name": "p", "message": message })),
        });
        projection::project(&log).unwrap()
    }

    fn with(spawned: &[(&str, i64)], skipped: &[&str]) -> ReEvalSummary {
        ReEvalSummary {
            spawned: spawned.iter().map(|(id, n)| (id.to_string(), *n)).collect(),
            skipped: skipped.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn ended(terminal: ReEvalTerminal) -> ReEvalSummary {
        ReEvalSummary {
            terminal: Some(terminal),
            ..Default::default()
        }
    }

    /// The nodes started, even in a Run that then ended: `run_status` says the rest.
    #[test]
    fn an_answer_names_the_nodes_it_started() {
        let mut summary = with(&[("worker", 2), ("scribe", 1)], &["something was skipped"]);
        summary.terminal = Some(ReEvalTerminal::Completed);
        let before = Standing::of(&run(RunStatus::Completed));
        assert_eq!(
            summary.into_body(&before, &run(RunStatus::Completed)),
            serde_json::json!({
                "ok": true,
                "run_status": "completed",
                "spawned": [
                    { "node_id": "worker", "iter": 2 },
                    { "node_id": "scribe", "iter": 1 },
                ]
            })
        );
    }

    #[test]
    fn a_command_that_changed_the_run_is_no_noop() {
        let halted = ReEvalTerminal::Halted("gave up".into());
        let interrupted = ReEvalTerminal::Interrupted("no exit".into());
        for (before, after, summary, reason) in [
            (
                parked_on("region_exhausted"),
                run(RunStatus::Completed),
                ended(ReEvalTerminal::Completed),
                "run completed",
            ),
            (
                run(RunStatus::Running),
                run(RunStatus::Halted),
                ended(halted),
                "run halted: gave up",
            ),
            (
                run(RunStatus::Running),
                parked_on("region_exhausted"),
                ended(interrupted),
                "run interrupted (awaiting user): no exit",
            ),
            (
                run(RunStatus::Running),
                parked_on("run_stalled"),
                with(&[], &[]),
                "run interrupted (awaiting user): run_stalled: why",
            ),
            (
                parked_on("region_exhausted"),
                parked_on("region_ended_unrouted"),
                with(&[], &["still parked"]),
                "still parked",
            ),
            (
                run(RunStatus::Paused),
                run(RunStatus::Running),
                with(&[], &[]),
                "no eligible spawn",
            ),
        ] {
            let status = serde_json::json!(after.status);
            assert_eq!(
                summary.into_body(&Standing::of(&before), &after),
                serde_json::json!({ "ok": true, "run_status": status, "reason": reason })
            );
        }
    }

    #[test]
    fn a_command_without_effect_is_a_noop_that_says_why() {
        for (stands, summary, reason) in [
            (run(RunStatus::Running), with(&[], &[]), "no eligible spawn"),
            (
                run(RunStatus::Running),
                with(&[], &["a is live", "b refused"]),
                "a is live; b refused",
            ),
            (
                parked_on("region_exhausted"),
                ended(ReEvalTerminal::Interrupted("no exit".into())),
                "run interrupted (awaiting user): no exit",
            ),
            (
                parked_on("run_stalled"),
                with(&[], &[]),
                "run interrupted (awaiting user): run_stalled: why",
            ),
            (
                asking("Which docs?"),
                with(&[], &[]),
                "a node waits for its user: Which docs?",
            ),
            (
                run(RunStatus::Completed),
                ended(ReEvalTerminal::Completed),
                "the run is already completed",
            ),
        ] {
            let status = serde_json::json!(stands.status);
            assert_eq!(
                summary.into_body(&Standing::of(&stands), &stands),
                serde_json::json!({
                    "ok": true, "run_status": status, "noop": true, "reason": reason
                })
            );
        }
    }
}
