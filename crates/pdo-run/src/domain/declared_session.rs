//! What becomes of a session a provided Runner declares alive when its link
//! opens (CORE-502, ADR-0050 §2): a Tentative never adopts the session of
//! another, and a Runner presumed lost that comes back gets its node back.
//!
//! - The session of the **current** Tentative of an iteration that the loss
//!   of this very Runner interrupted is **reattached**: the node runs again,
//!   same Tentative, nothing relaunched (ADR-0049).
//! - The session of an **earlier** Tentative (the node was relaunched since,
//!   here or elsewhere), one that carries no Tentative while its node holds no
//!   session, one of a node or a Run that ended, of a Run now on another
//!   Runner, is **stopped**.
//! - Anything else is **kept** as it is: a node already running there, one
//!   interrupted for another cause (a person recovers it), a session of a Run
//!   this daemon does not know (another daemon's, perhaps).
//!
//! A relaunch of the Run never races the verdict: both take the Run's turn.

use pdo_runner::domain::contract::DeclaredSession;

use crate::domain::attempt::current_attempt;
use crate::domain::event::Event;
use crate::domain::runner_loss::{iteration_lost_its_runner, runner_lost_since_assignment};
use crate::domain::state::{NodeStatus, RunState};

/// What to do with one declared session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeclaredVerdict {
    /// Its node runs again on it, same Tentative.
    Reattach,
    /// Stop it, for this reason.
    Stop(&'static str),
    /// Leave it, for this reason.
    Keep(&'static str),
}

/// The verdict on `session`, declared by `runner`, for the Run whose journal
/// is `events` and projection `run` (`None`: a Run this daemon does not
/// know).
pub fn declared_verdict(
    session: &DeclaredSession,
    runner: &str,
    run: Option<&RunState>,
    events: &[Event],
) -> DeclaredVerdict {
    let Some(run) = run else {
        return DeclaredVerdict::Keep("the Run is unknown to this daemon");
    };
    if !run.status.is_live() {
        return DeclaredVerdict::Stop("the Run ended");
    }
    if run.affectation.runner.as_deref() != Some(runner) {
        return DeclaredVerdict::Stop("the Run runs on another Runner");
    }
    let Some(status) = iteration_status(run, &session.node_id, session.iter) else {
        return DeclaredVerdict::Stop("the Run has no such iteration of the node");
    };
    let current = current_attempt(events, &session.node_id, session.iter);
    match session.attempt {
        // Launched before sessions carried their Tentative: earlier, unless
        // its node still runs on it.
        None if status.holds_session() => {
            DeclaredVerdict::Keep("it carries no Tentative and its node runs")
        }
        None => DeclaredVerdict::Stop("it carries no Tentative: an earlier one"),
        Some(attempt) if attempt < current => {
            DeclaredVerdict::Stop("it runs an earlier Tentative of the node")
        }
        Some(attempt) if attempt > current => {
            DeclaredVerdict::Keep("it runs a Tentative the journal does not know yet")
        }
        Some(_) => match status {
            NodeStatus::Running | NodeStatus::AwaitingUser => {
                DeclaredVerdict::Keep("its node already runs on it")
            }
            NodeStatus::Interrupted => {
                let lost_here = runner_lost_since_assignment(events).as_deref() == Some(runner)
                    && iteration_lost_its_runner(events, &session.node_id, session.iter);
                if lost_here {
                    DeclaredVerdict::Reattach
                } else {
                    DeclaredVerdict::Keep("its node was interrupted for another cause")
                }
            }
            NodeStatus::Pending | NodeStatus::Waiting => {
                DeclaredVerdict::Keep("its node is about to start again")
            }
            NodeStatus::Completed
            | NodeStatus::Skipped
            | NodeStatus::Failed
            | NodeStatus::Stopped
            | NodeStatus::Stale => DeclaredVerdict::Stop("its node ended"),
        },
    }
}

/// The status of iteration `iter` of `node_id`: its own when the Run keeps
/// one per iteration, else the node's when it is at that iteration.
fn iteration_status(run: &RunState, node_id: &str, iter: i64) -> Option<NodeStatus> {
    let node = run.nodes.get(node_id)?;
    node.iterations
        .iter()
        .rev()
        .find(|i| i.iter == iter)
        .map(|i| i.status.clone())
        .or_else(|| (node.iter == iter).then(|| node.status.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::event::EventKind;
    use crate::domain::projection::{interrupt_payload, project};
    use crate::domain::runner_loss::RUNNER_LOST;
    use serde_json::json;

    const RUN: &str = "20261209-000001-abc0001";

    fn ev(
        kind: EventKind,
        node: Option<&str>,
        iter: Option<i64>,
        payload: serde_json::Value,
    ) -> Event {
        Event {
            id: None,
            run_id: RUN.into(),
            ts: "2026-12-09T00:00:00Z".into(),
            kind,
            node_id: node.map(String::from),
            iter,
            payload: Some(payload),
        }
    }

    fn started(node: &str, iter: i64, attempt: u32) -> Event {
        ev(
            EventKind::NodeStarted,
            Some(node),
            Some(iter),
            json!({ "attempt": attempt }),
        )
    }

    fn interrupted(node: &str, iter: i64, code: &str) -> Event {
        ev(
            EventKind::NodeInterrupted,
            Some(node),
            Some(iter),
            interrupt_payload(code, format!("{code}: gone")),
        )
    }

    fn assigned(runner: &str, lost: bool) -> Event {
        let mut payload = json!({ "runner": runner, "workspace_root": "/runner/r" });
        if lost {
            payload["lost"] = json!("presumed lost");
        }
        ev(EventKind::RunAssigned, None, None, payload)
    }

    /// A Run on Runner `a` whose node `w` started iteration 1, then `more`.
    fn log(more: Vec<Event>) -> Vec<Event> {
        let mut events = vec![
            ev(
                EventKind::RunStarted,
                None,
                None,
                json!({ "pipeline": "p", "input": "hi" }),
            ),
            assigned("a", false),
            started("w", 1, 1),
        ];
        events.extend(more);
        events
    }

    fn session(iter: i64, attempt: Option<u32>) -> DeclaredSession {
        DeclaredSession {
            session: format!("pdo-{RUN}-w-iter-{iter}"),
            run_id: RUN.into(),
            node_id: "w".into(),
            iter,
            attempt,
        }
    }

    fn verdict_on(runner: &str, events: &[Event], declared: &DeclaredSession) -> DeclaredVerdict {
        let state = project(events);
        assert!(state.is_some(), "the log projects");
        declared_verdict(declared, runner, state.as_ref(), events)
    }

    fn lost_on_a() -> Vec<Event> {
        log(vec![interrupted("w", 1, RUNNER_LOST), assigned("a", true)])
    }

    #[test]
    fn the_current_tentative_interrupted_by_the_loss_of_this_runner_is_reattached() {
        assert_eq!(
            verdict_on("a", &lost_on_a(), &session(1, Some(1))),
            DeclaredVerdict::Reattach
        );
    }

    #[test]
    fn a_node_interrupted_for_another_cause_is_left_to_a_person() {
        let events = log(vec![interrupted("w", 1, "session_died")]);
        assert!(matches!(
            verdict_on("a", &events, &session(1, Some(1))),
            DeclaredVerdict::Keep(_)
        ));
    }

    #[test]
    fn the_loss_of_another_runner_reattaches_nothing_here() {
        // Interrupted by the loss of `a`, declared by `b`: the Run is not on `b`.
        assert!(matches!(
            verdict_on("b", &lost_on_a(), &session(1, Some(1))),
            DeclaredVerdict::Stop(_)
        ));
    }

    #[test]
    fn an_earlier_tentative_relaunched_here_or_elsewhere_is_stopped() {
        // Retry in a loop on `a` again: attempt 2 of the same iteration.
        let mut events = lost_on_a();
        events.push(assigned("a", false));
        events.push(started("w", 1, 2));
        assert!(matches!(
            verdict_on("a", &events, &session(1, Some(1))),
            DeclaredVerdict::Stop(_)
        ));
        assert!(matches!(
            verdict_on("a", &events, &session(1, Some(2))),
            DeclaredVerdict::Keep(_)
        ));
        // Relaunched on `b` at the next iteration: the Run is no longer on `a`.
        let mut events = lost_on_a();
        events.push(assigned("b", false));
        events.push(started("w", 2, 1));
        assert!(matches!(
            verdict_on("a", &events, &session(1, Some(1))),
            DeclaredVerdict::Stop(_)
        ));
    }

    #[test]
    fn a_session_without_tentative_is_stopped_unless_its_node_runs_on_it() {
        assert!(matches!(
            verdict_on("a", &lost_on_a(), &session(1, None)),
            DeclaredVerdict::Stop(_)
        ));
        // A session of before the upgrade, its node running: left alone.
        assert!(matches!(
            verdict_on("a", &log(vec![]), &session(1, None)),
            DeclaredVerdict::Keep(_)
        ));
    }

    #[test]
    fn a_node_running_on_its_session_is_left_as_it_is() {
        assert!(matches!(
            verdict_on("a", &log(vec![]), &session(1, Some(1))),
            DeclaredVerdict::Keep(_)
        ));
    }

    #[test]
    fn a_session_of_an_ended_node_or_run_is_stopped_one_of_an_unknown_run_left() {
        let completed = log(vec![ev(
            EventKind::NodeCompleted,
            Some("w"),
            Some(1),
            json!({}),
        )]);
        assert_eq!(
            verdict_on("a", &completed, &session(1, Some(1))),
            DeclaredVerdict::Stop("its node ended")
        );
        let ended = log(vec![ev(EventKind::RunFailed, None, None, json!({}))]);
        assert_eq!(
            verdict_on("a", &ended, &session(1, Some(1))),
            DeclaredVerdict::Stop("the Run ended")
        );
        assert_eq!(
            declared_verdict(&session(1, Some(1)), "a", None, &[]),
            DeclaredVerdict::Keep("the Run is unknown to this daemon")
        );
        // An iteration the Run never had.
        assert!(matches!(
            verdict_on("a", &log(vec![]), &session(7, Some(1))),
            DeclaredVerdict::Stop(_)
        ));
    }
}
