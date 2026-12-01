//! MT-19 against the real daemon, with the test extension: the Verdict de
//! passage a tester node's completion records (`scenario_verdict_recorded`)
//! reads the same through the core's own event stream and through an
//! extension's `Host::run_events`, in the frozen shape of `/ws`.

use serde_json::{json, Value};

use crate::common::flow::{git_init, write_pipeline};
use crate::common::TestDaemon;
use crate::test_extension::{Refusal, TestExtension};

const TESTER: &str = r#"name: tester
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: worker
    name: Tester
    type: agent
    isolated_worktree: false
    inputs:
      - name: task
    outputs:
      - name: report
        frontmatter:
          scenario_verdict: { type: enum, allowed: [pass, fail] }
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: worker, port: task }
  - source: { node: worker, port: report }
    target: { node: end, port: result }
"#;

fn seed(repo: &std::path::Path) -> anyhow::Result<()> {
    git_init(repo)?;
    write_pipeline(repo, "tester", TESTER)
}

/// The `scenario_verdict_recorded` events of `events`, as
/// `(node_id, iter, port, verdict)`.
fn verdicts(events: &Value) -> Vec<Value> {
    events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "scenario_verdict_recorded")
        .map(|e| {
            assert_eq!(e["payload"]["node"], e["node_id"], "{e}");
            assert_eq!(e["payload"]["iter"], e["iter"], "{e}");
            json!([
                e["node_id"],
                e["iter"],
                e["payload"]["port"],
                e["payload"]["verdict"]
            ])
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_verdict_de_passage_reads_the_same_in_the_run_events_and_through_the_host() {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let client = reqwest::Client::new();
    let created: Value = client
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({ "pipeline": "tester", "input": "go",
                       "target_repo": daemon.target_repo() }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = created["run_id"].as_str().unwrap().to_string();
    // The tester is launched by the Run's advance, detached from the create.
    let mut status = Value::Null;
    for _ in 0..100 {
        let run: Value = client
            .get(format!("{}/runs/{run_id}", daemon.url()))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        status = run["nodes"]["worker"]["status"].clone();
        if status == "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(status, "running", "the tester never started");

    let dir = daemon
        .repo_root()
        .join(".pdo/runs")
        .join(&run_id)
        .join("worktree/.pdo/artifacts/worker/iter-1/report");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("output.md"),
        "---\nscenario_verdict: fail\n---\nStep 2 failed.\n",
    )
    .unwrap();
    let resp = client
        .post(format!("{}/runs/{run_id}/commands", daemon.url()))
        .json(&json!({ "kind": "mark_node_done", "node_id": "worker", "iter": 1 }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.text().await.unwrap());

    // Appended before the answer of the Approve: no wait needed.
    let expected = [json!(["worker", 1, "report", "fail"])];
    let core: Value = client
        .get(format!("{}/runs/{run_id}/events", daemon.url()))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(verdicts(&core), expected, "{core}");

    let resp = client
        .get(format!(
            "{}/ext/test/history/runs/{run_id}/events",
            daemon.url()
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let through_host: Value = resp.json().await.unwrap();
    assert_eq!(verdicts(&through_host), expected, "{through_host}");
}

#[tokio::test(flavor = "multi_thread")]
async fn saving_a_scenario_verdict_declared_otherwise_is_refused_naming_the_key() {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(seed, ext.boxed())
        .await
        .unwrap();
    let maybe = TESTER.replace("allowed: [pass, fail]", "allowed: [pass, fail, maybe]");
    let resp = reqwest::Client::new()
        .put(format!("{}/pipelines/tester", daemon.url()))
        .json(&json!({ "yaml": maybe, "prompts": {} }))
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body = resp.text().await.unwrap();
    assert!(status.is_client_error(), "{status}: {body}");
    assert!(body.contains("scenario_verdict"), "{body}");
}
