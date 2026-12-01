//! The Verdict de passage (MT-19): at the completion of a Node, one
//! `scenario_verdict_recorded` per output port that declares the reserved key
//! `scenario_verdict` and carries `pass` or `fail`, whatever completed it (the
//! agent's `pdo complete`, the Approve of a person). None without a readable
//! value; an invalid value goes through the frontmatter correction loop first.
//! A Passage a Retry invalidates stays in the log.

use pdo_kernel::Actor;
use pdo_run::application::commands::RunCommandRequest;
use pdo_run::application::complete_node::CompleteNode;
use pdo_run::application::retry_node::RetryNode;
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::{Event, EventKind};

use crate::fakes::*;

/// `start → tester → end`: the tester's `report` declares the key, its
/// `notes` does not, its `screens` declares it too.
const TESTER: &str = r#"name: tester
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: tester
    name: Tester
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: report
        frontmatter:
          scenario_verdict: { type: enum, allowed: [pass, fail] }
      - name: notes
      - name: hp
        frontmatter:
          scenario_verdict: { type: enum, allowed: [pass, fail] }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: tester, port: task }
  - source: { node: tester, port: report }
    target: { node: end, port: result }
"#;

/// Write `content` as the output `port` of `tester` at `iter`.
fn write(w: &World, run_id: &str, iter: i64, port: &str, content: &str) {
    let dir = worktree(w, run_id)
        .join(".pdo/artifacts/tester")
        .join(format!("iter-{iter}"))
        .join(port);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), content).unwrap();
}

/// The three outputs of `tester` at `iter`: `report` and `hp` with these
/// frontmatters, `notes` carrying a `scenario_verdict` it does not declare.
fn write_outputs(w: &World, run_id: &str, iter: i64, report: &str, hp: &str) {
    write(
        w,
        run_id,
        iter,
        "report",
        &format!("---\n{report}\n---\nReport\n"),
    );
    write(
        w,
        run_id,
        iter,
        "notes",
        "---\nscenario_verdict: fail\n---\nNotes\n",
    );
    write(w, run_id, iter, "hp", &format!("---\n{hp}\n---\nHP\n"));
}

fn verdicts(w: &World, run_id: &str) -> Vec<Event> {
    w.store
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.run_id == run_id && e.kind == EventKind::ScenarioVerdictRecorded)
        .cloned()
        .collect()
}

/// `(node_id, iter, payload)` of each verdict, the payload without the
/// Actor of the gesture that completed the node (every gesture signs its
/// events).
fn verdict_rows(w: &World, run_id: &str) -> Vec<(String, i64, serde_json::Value)> {
    verdicts(w, run_id)
        .into_iter()
        .map(|e| {
            let mut payload = e.payload.unwrap();
            payload.as_object_mut().unwrap().remove("actor");
            (e.node_id.unwrap(), e.iter.unwrap(), payload)
        })
        .collect()
}

fn row(iter: i64, port: &str, verdict: &str) -> (String, i64, serde_json::Value) {
    (
        "tester".into(),
        iter,
        serde_json::json!({ "node": "tester", "iter": iter, "port": port, "verdict": verdict }),
    )
}

async fn complete(w: &World, run_id: &str, iter: i64) -> u16 {
    w.runs
        .complete_node(
            &Actor::LocalOperator,
            CompleteNode {
                run_id: run_id.into(),
                node_id: "tester".into(),
                iter,
                auto: false,
            },
        )
        .await
        .status()
        .as_u16()
}

async fn started(w: &World, run_id: &str) {
    seed_frozen(w, run_id, TESTER).await;
    advance_run(&w.runs, run_id).await;
}

#[tokio::test]
async fn the_completion_records_one_verdict_per_port_that_declares_the_key() {
    let w = world();
    started(&w, "r1").await;
    write_outputs(
        &w,
        "r1",
        1,
        "scenario_verdict: fail",
        "scenario_verdict: pass",
    );

    assert_eq!(complete(&w, "r1", 1).await, 200);
    settle().await;

    assert_eq!(
        verdict_rows(&w, "r1"),
        [row(1, "report", "fail"), row(1, "hp", "pass")],
        "the undeclared `notes` records nothing"
    );
    let log = kinds(&w, "r1");
    let completed = log
        .iter()
        .position(|k| *k == EventKind::NodeCompleted)
        .unwrap();
    let recorded = log
        .iter()
        .position(|k| *k == EventKind::ScenarioVerdictRecorded)
        .unwrap();
    assert!(completed < recorded, "recorded at the completion: {log:?}");
}

#[tokio::test]
async fn the_approve_of_a_person_records_the_verdict_too() {
    let w = world();
    started(&w, "r1").await;
    write_outputs(
        &w,
        "r1",
        1,
        "scenario_verdict: pass",
        "scenario_verdict: pass",
    );
    let request: RunCommandRequest = serde_json::from_value(
        serde_json::json!({ "kind": "mark_node_done", "node_id": "tester", "iter": 1 }),
    )
    .unwrap();
    let answer = w
        .runs
        .run_command(&Actor::LocalOperator, "r1".into(), request)
        .await;
    assert_eq!(answer.status(), 200);
    settle().await;

    assert_eq!(
        verdict_rows(&w, "r1"),
        [row(1, "report", "pass"), row(1, "hp", "pass")]
    );
}

#[tokio::test]
async fn an_invalid_verdict_goes_through_the_correction_loop_and_records_nothing() {
    let w = world();
    started(&w, "r1").await;
    write_outputs(
        &w,
        "r1",
        1,
        "scenario_verdict: maybe",
        "scenario_verdict: pass",
    );

    assert_eq!(complete(&w, "r1", 1).await, 409);
    settle().await;
    assert!(kinds(&w, "r1").contains(&EventKind::FrontmatterRetryPending));
    assert!(verdicts(&w, "r1").is_empty(), "{:?}", kinds(&w, "r1"));

    write_outputs(
        &w,
        "r1",
        1,
        "scenario_verdict: fail",
        "scenario_verdict: pass",
    );
    assert_eq!(complete(&w, "r1", 1).await, 200);
    settle().await;
    assert_eq!(
        verdict_rows(&w, "r1"),
        [row(1, "report", "fail"), row(1, "hp", "pass")]
    );
}

#[tokio::test]
async fn a_node_whose_pipeline_does_not_declare_the_key_records_nothing() {
    let w = world();
    seed_relay(&w, "r1").await;
    advance_run(&w.runs, "r1").await;
    let dir = worktree(&w, "r1").join(".pdo/artifacts/worker/iter-1/out");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("output.md"), "---\nscenario_verdict: fail\n---\n").unwrap();
    let answer = w
        .runs
        .complete_node(
            &Actor::LocalOperator,
            CompleteNode {
                run_id: "r1".into(),
                node_id: "worker".into(),
                iter: 1,
                auto: false,
            },
        )
        .await;
    assert_eq!(answer.status(), 200);
    settle().await;
    assert!(verdicts(&w, "r1").is_empty());
}

#[tokio::test]
async fn a_passage_a_retry_invalidates_stays_in_the_log() {
    let w = world();
    started(&w, "r1").await;
    write_outputs(
        &w,
        "r1",
        1,
        "scenario_verdict: fail",
        "scenario_verdict: fail",
    );
    assert_eq!(complete(&w, "r1", 1).await, 200);
    settle().await;

    let answer = w
        .runs
        .retry_node(
            &Actor::LocalOperator,
            RetryNode {
                run_id: "r1".into(),
                node_id: "tester".into(),
            },
        )
        .await;
    assert!(answer.status().is_success(), "{}", answer.status());
    settle().await;
    write_outputs(
        &w,
        "r1",
        2,
        "scenario_verdict: pass",
        "scenario_verdict: pass",
    );
    assert_eq!(complete(&w, "r1", 2).await, 200);
    settle().await;

    assert!(kinds(&w, "r1").contains(&EventKind::NodeInvalidated));
    assert_eq!(
        verdict_rows(&w, "r1"),
        [
            row(1, "report", "fail"),
            row(1, "hp", "fail"),
            row(2, "report", "pass"),
            row(2, "hp", "pass"),
        ]
    );
}

/// [`TESTER`], its `report` routed to a `fixer` on `scenario_verdict eq fail`
/// and to `End` otherwise.
fn routed() -> String {
    TESTER
        .replace(
            "  - id: end\n",
            "  - id: fixer\n    name: Fixer\n    type: agent\n    isolated_worktree: false\n    inputs:\n      - name: task\n    outputs:\n      - name: out\n  - id: end\n",
        )
        .replace(
            "  - source: { node: tester, port: report }\n    target: { node: end, port: result }\n",
            "  - source: { node: tester, port: report }\n    target: { node: fixer, port: task }\n    when:\n      scenario_verdict: { eq: fail }\n  - source: { node: tester, port: report }\n    target: { node: end, port: result }\n    else: true\n",
        )
}

#[tokio::test]
async fn the_verdict_routes_like_any_frontmatter_field() {
    let w = world();
    seed_frozen(&w, "r1", &routed()).await;
    advance_run(&w.runs, "r1").await;
    write_outputs(
        &w,
        "r1",
        1,
        "scenario_verdict: fail",
        "scenario_verdict: pass",
    );
    assert_eq!(complete(&w, "r1", 1).await, 200);
    eventually(&w, "r1", "the fixer starts", |_| {
        state(&w, "r1").nodes.contains_key("fixer")
    })
    .await;
    assert_eq!(verdicts(&w, "r1").len(), 2);
}
