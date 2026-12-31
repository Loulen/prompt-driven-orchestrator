//! The end a node asks for its Run, `pdo fail` under `auto_fail` or `pdo skip`,
//! against what comes at the same moment: a cancel, a pause, another pass that
//! reaches `End`. Same rule as for a normal end (`end_race`): the first written
//! wins, and a paused Run ends on its resume (CORE-678).

use axum::response::Response;
use pdo_kernel::Actor;
use pdo_run::application::events::append_event;
use pdo_run::application::fail_node::FailNode;
use pdo_run::application::scheduler::node_completion::reevaluate_end;
use pdo_run::application::skip_node::SkipNode;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};

use crate::end_race::*;
use crate::fakes::*;
use crate::halt_at_end::{ends, hold};

/// What `b` says of its Run, the end it leads to, and the status.
#[derive(Clone, Copy, Debug)]
pub enum Verdict {
    Fail,
    Skip,
}

pub const VERDICTS: [Verdict; 2] = [Verdict::Fail, Verdict::Skip];

impl Verdict {
    pub fn end(self) -> EventKind {
        match self {
            Verdict::Fail => EventKind::RunFailed,
            Verdict::Skip => EventKind::RunSkipped,
        }
    }

    pub fn status(self) -> RunStatus {
        match self {
            Verdict::Fail => RunStatus::Failed,
            Verdict::Skip => RunStatus::Skipped,
        }
    }
}

/// `b` at work, its `pdo fail` ending the Run (`auto_fail`).
async fn b_may_end_the_run() -> World {
    b_at_work(&A_THEN_B.replace("id: b, name: B,", "id: b, name: B, auto_fail: true,")).await
}

/// `b` gives its verdict, and what follows goes as far as it can.
async fn says(w: &World, verdict: Verdict) {
    node_says(w, "b", verdict).await;
}

/// `node_id` gives its verdict, and what follows goes as far as it can.
pub async fn node_says(w: &World, node_id: &str, verdict: Verdict) {
    let (run_id, node_id) = ("r1".to_string(), node_id.to_string());
    let (iter, reason) = (Some(1), format!("{node_id} says so"));
    let actor = &Actor::LocalOperator;
    let answer: Response = match verdict {
        Verdict::Fail => {
            let command = FailNode {
                run_id,
                node_id,
                iter,
                reason,
            };
            w.runs.fail_node(actor, command).await
        }
        Verdict::Skip => {
            let command = SkipNode {
                run_id,
                node_id,
                iter,
                reason,
            };
            w.runs.skip_node(actor, command).await
        }
    };
    assert_eq!(answer.status(), 200, "{verdict:?}");
    settle().await;
}

fn assert_ended_as_asked(w: &World, verdict: Verdict) {
    let (run, log) = (state(w, "r1"), kinds(w, "r1"));
    assert_eq!(run.status, verdict.status(), "{log:?}");
    assert_eq!(run.failure_reason.as_deref(), Some("b says so"));
    assert_eq!(ends(w), vec![verdict.end()], "{log:?}");
}

fn assert_paused_with_no_end(w: &World) {
    let log = kinds(w, "r1");
    assert_eq!(state(w, "r1").status, RunStatus::Paused, "{log:?}");
    assert_eq!(ends(w), vec![], "{log:?}");
}

pub fn resume_run() -> serde_json::Value {
    serde_json::json!({ "kind": "resume_run" })
}

#[tokio::test]
async fn the_verdict_of_a_node_ends_its_run() {
    for verdict in VERDICTS {
        let w = b_may_end_the_run().await;
        says(&w, verdict).await;
        assert_ended_as_asked(&w, verdict);
    }
}

#[tokio::test]
async fn a_cancel_before_the_end_a_node_asked_halts_the_run_for_good() {
    for verdict in VERDICTS {
        let w = b_may_end_the_run().await;
        let lock = w.runs.admission_lock().lock().await;
        says(&w, verdict).await;
        let cancel = send(&w, cancel_run()).await;
        drop(lock);

        let (status, body) = cancel.await.unwrap();
        settle().await;
        assert_eq!((status, &body["status"]), (200, &"halted".into()), "{body}");
        assert_cancelled(&w);
    }
}

/// The end is on its way into the log: the cancel or the pause comes second,
/// and says so.
#[tokio::test]
async fn a_cancel_or_a_pause_during_the_write_of_the_end_a_node_asked_is_refused() {
    for verdict in VERDICTS {
        for (gesture, name) in [(cancel_run(), "cancel"), (pause_run(), "pause")] {
            let w = b_may_end_the_run().await;
            let written = hold(&w, verdict.end(), None);
            says(&w, verdict).await;
            let sent = send(&w, gesture).await;
            written.notify_one();

            let (code, body) = sent.await.unwrap();
            settle().await;
            assert_eq!(code, 409, "{body}");
            let refusal = format!("cannot {name} run in {:?} state", verdict.status());
            assert_eq!(body["error"], refusal);
            assert_ended_as_asked(&w, verdict);
            assert!(!kinds(&w, "r1").contains(&EventKind::RunPaused));
        }
    }
}

/// The pause comes between the verdict and the end it asks for.
#[tokio::test]
async fn a_run_paused_as_its_node_ends_it_ends_on_resume() {
    for verdict in VERDICTS {
        let w = b_may_end_the_run().await;
        let lock = w.runs.admission_lock().lock().await;
        says(&w, verdict).await;
        command(&w, pause_run()).await;
        drop(lock);
        settle().await;
        assert_paused_with_no_end(&w);

        let answer = command(&w, resume_run()).await;
        assert_ended_as_asked(&w, verdict);
        let status = format!("{:?}", verdict.status()).to_lowercase();
        assert_eq!(answer["reason"], format!("run {status}: b says so"));
    }
}

/// The Run was paused before the verdict: the resume gives it effect, once,
/// and launches nothing after it.
#[tokio::test]
async fn the_verdict_of_a_node_on_a_paused_run_waits_for_the_resume() {
    for verdict in VERDICTS {
        let w = b_may_end_the_run().await;
        command(&w, pause_run()).await;
        says(&w, verdict).await;
        assert_paused_with_no_end(&w);

        command(&w, resume_run()).await;
        assert_ended_as_asked(&w, verdict);
        assert_eq!(kinds(&w, "r1").last(), Some(&verdict.end()));
    }
}

/// The paused Run was set aside too (ADR-0133): it ends, and asks for no Runner.
#[tokio::test]
async fn the_resume_of_a_run_set_aside_ends_it_as_its_node_asked() {
    for verdict in VERDICTS {
        let w = b_may_end_the_run().await;
        command(&w, pause_run()).await;
        says(&w, verdict).await;
        let mut aside = event("r1", EventKind::RunSetAside, None);
        aside.payload = Some(serde_json::json!({ "runner": "r", "runner_name": "R" }));
        append_event(&w.runs, &aside).await.unwrap();
        assert!(state(&w, "r1").affectation.set_aside.is_some());

        command(&w, resume_run()).await;
        assert_ended_as_asked(&w, verdict);
        assert!(!kinds(&w, "r1").contains(&EventKind::RunResumeAsked));
    }
}

#[tokio::test]
async fn a_cancel_drops_the_end_a_node_asked_during_the_pause() {
    for verdict in VERDICTS {
        let w = b_may_end_the_run().await;
        command(&w, pause_run()).await;
        says(&w, verdict).await;

        command(&w, cancel_run()).await;
        assert_cancelled(&w);
    }
}

/// The user settles the failed node before they resume: nothing is left to fail.
#[tokio::test]
async fn a_failed_node_skipped_during_the_pause_no_longer_fails_the_run() {
    let w = b_may_end_the_run().await;
    command(&w, pause_run()).await;
    says(&w, Verdict::Fail).await;
    let skip = serde_json::json!({ "kind": "skip_node", "node_id": "b", "iter": 1 });
    command(&w, skip).await;

    command(&w, resume_run()).await;
    let run = state(&w, "r1");
    assert_eq!(run.nodes["b"].status, NodeStatus::Completed);
    assert_eq!(run.status, RunStatus::Completed, "{:?}", kinds(&w, "r1"));
    assert_eq!(ends(&w), vec![EventKind::RunCompleted]);
}

/// `pdo skip` records `b` completed, and another pass reaches `End` before the
/// Run is recorded skipped: it ends skipped, not completed nor halted.
#[tokio::test]
async fn a_run_its_node_skips_is_not_ended_otherwise_by_another_pass() {
    for yaml in [A_THEN_B.to_string(), a_then_b_with_a_reason()] {
        let w = b_at_work(&yaml).await;
        w.runs.arm_node_done_gate();
        says(&w, Verdict::Skip).await;
        reevaluate_end(&w.runs, "r1").await;
        w.runs.release_node_done_gate();
        settle().await;

        assert_ended_as_asked(&w, Verdict::Skip);
    }
}
