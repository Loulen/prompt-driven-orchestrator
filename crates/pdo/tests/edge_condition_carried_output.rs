//! A `when:` with a bare field name is judged on the output(s) its edge
//! carries (ADR-0073 §3, CONTEXT.md › Champs référençables), on a real daemon
//! running real `script` nodes. Before the fix, every edge of a node read the
//! merged frontmatter of all its outputs, where the last declared output won:
//! `a.review -> b when verdict eq PASS` followed `notes`' FAIL. A bare field that
//! no carried output holds still falls back to the node's other outputs.

use crate::common::flow::{git_init, post_json, wait_run};
use crate::common::{ensure_pdo_on_path, TestDaemon};

const PIPELINE: &str = "carried";

/// `a`'s script: writes `fm` (YAML frontmatter lines) to each `(port, fm)`.
fn producer(outputs: &[(&str, &str)]) -> String {
    let mut body = String::from("#!/usr/bin/env bash\nset -euo pipefail\n");
    for (port, fm) in outputs {
        body.push_str(&format!(
            "printf -- '---\\n{fm}\\n---\\n{port}\\n' > \"$PDO_OUTPUT_{}\"\n",
            port.to_uppercase()
        ));
    }
    body
}

const LEAF: &str =
    "#!/usr/bin/env bash\nset -euo pipefail\nprintf 'done\\n' > \"$PDO_OUTPUT_OUT\"\n";

/// The pipeline: `start -> a`, `a` declares `outputs` in that order, then
/// `edges` (YAML, already indented) leave `a`; `b` and `c` both feed `end`. `c`
/// is there only when an edge leads to it: without one it would start with the
/// Run and race with `a`.
fn pipeline_yaml(outputs: &[&str], edges: &str, loops: &str) -> String {
    let outs = outputs
        .iter()
        .map(|o| format!("{{ name: {o} }}"))
        .collect::<Vec<_>>()
        .join(", ");
    let (c_node, c_edge) = if edges.contains("node: c,") {
        (
            "  - { id: c, name: c, type: script, outputs: [{ name: out }] }\n",
            "  - source: { node: c, port: out }\n    target: { node: end, port: result }\n",
        )
    } else {
        ("", "")
    };
    format!(
        r#"name: {PIPELINE}
version: "1.0"
nodes:
  - {{ id: start, name: Start, type: start, outputs: [{{ name: user_prompt }}] }}
  - {{ id: a, name: a, type: script, outputs: [{outs}] }}
  - {{ id: b, name: b, type: script, outputs: [{{ name: out }}] }}
{c_node}  - {{ id: end, name: End, type: end, inputs: [{{ name: result }}] }}
edges:
  - source: {{ node: start, port: user_prompt }}
    target: {{ node: a, port: task }}
{edges}  - source: {{ node: b, port: out }}
    target: {{ node: end, port: result }}
{c_edge}{loops}"#
    )
}

/// `a.review -> b` when `verdict eq PASS`, `a.review -> c` else.
const REVIEW_EDGES: &str = "  - source: { node: a, port: review }
    target: { node: b, port: review }
    when: { verdict: { eq: PASS } }
  - source: { node: a, port: review }
    target: { node: c, port: review }
    else: true
";

/// Both edges carry `review` and `notes`; `when` is the guard of the edge to `b`.
fn two_port_edges(when: &str) -> String {
    format!(
        "  - source: {{ node: a, ports: [review, notes] }}
    target: {{ node: b, port: review }}
    when: {when}
  - source: {{ node: a, ports: [review, notes] }}
    target: {{ node: c, port: review }}
    else: true
"
    )
}

async fn run_to_end(yaml: String, a_script: String) -> (TestDaemon, String, serde_json::Value) {
    ensure_pdo_on_path();
    let daemon = TestDaemon::spawn(move |repo: &std::path::Path| {
        let pipelines = repo.join(".pdo").join("pipelines");
        let prompts = pipelines.join(format!("{PIPELINE}.prompts"));
        std::fs::create_dir_all(&prompts)?;
        std::fs::write(pipelines.join(format!("{PIPELINE}.yaml")), &yaml)?;
        std::fs::write(prompts.join("a.md"), &a_script)?;
        std::fs::write(prompts.join("b.md"), LEAF)?;
        std::fs::write(prompts.join("c.md"), LEAF)?;
        git_init(repo)
    })
    .await
    .unwrap();
    let (status, body) = post_json(
        &daemon,
        "/runs",
        serde_json::json!({
            "pipeline": PIPELINE,
            "input": "go",
            "target_repo": daemon.target_repo(),
        }),
    )
    .await;
    assert_eq!(status, 201, "POST /runs: {body}");
    let run_id = body["run_id"].as_str().unwrap().to_string();
    let run = wait_run(&daemon, &run_id, "the Run ends or parks", |run| {
        ["completed", "failed", "awaiting_user", "halted"]
            .contains(&run["status"].as_str().unwrap_or(""))
    })
    .await;
    (daemon, run_id, run)
}

/// The Run completed through `b`, `c` pruned, `end` reached once.
async fn assert_took_b(daemon: &TestDaemon, run_id: &str, run: &serde_json::Value) {
    assert_eq!(run["status"], "completed", "{run}");
    assert_eq!(run["nodes"]["b"]["status"], "completed", "{run}");
    assert_eq!(run["nodes"]["c"]["status"], "skipped", "{run}");
    assert_eq!(run["nodes"]["c"]["pruned"], true, "{run}");
    let events = daemon.get_json(&format!("/runs/{run_id}/events")).await;
    let ends = events
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["kind"] == "node_started" && e["node_id"] == "end")
        .count();
    assert!(ends <= 1, "end started {ends} times: {events:#}");
}

#[tokio::test]
async fn a_bare_field_reads_the_carried_output_not_the_last_declared_one() {
    let (daemon, run_id, run) = run_to_end(
        pipeline_yaml(&["review", "notes"], REVIEW_EDGES, ""),
        producer(&[("review", "verdict: PASS"), ("notes", "verdict: FAIL")]),
    )
    .await;
    assert_took_b(&daemon, &run_id, &run).await;
}

#[tokio::test]
async fn the_branch_does_not_depend_on_the_output_declaration_order() {
    let (daemon, run_id, run) = run_to_end(
        pipeline_yaml(&["notes", "review"], REVIEW_EDGES, ""),
        producer(&[("review", "verdict: PASS"), ("notes", "verdict: FAIL")]),
    )
    .await;
    assert_took_b(&daemon, &run_id, &run).await;
}

#[tokio::test]
async fn a_bare_field_no_carried_output_holds_falls_back_to_the_other_outputs() {
    let (daemon, run_id, run) = run_to_end(
        pipeline_yaml(
            &["review", "notes", "extra"],
            &two_port_edges("{ flag: { eq: \"yes\" } }"),
            "",
        ),
        producer(&[
            ("review", "verdict: PASS"),
            ("notes", "verdict: PASS"),
            ("extra", "flag: \"yes\""),
        ]),
    )
    .await;
    assert_took_b(&daemon, &run_id, &run).await;
    let io = daemon
        .get_json(&format!("/runs/{run_id}/nodes/b/io?iter=1"))
        .await;
    let ports: Vec<&str> = io["inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["port"].as_str().unwrap())
        .collect();
    assert_eq!(
        ports,
        vec!["review", "notes"],
        "b gets both carried outputs: {io}"
    );
}

#[tokio::test]
async fn a_carried_output_beats_a_non_carried_one_declared_later() {
    let (daemon, run_id, run) = run_to_end(
        pipeline_yaml(
            &["review", "notes", "extra"],
            &two_port_edges("{ verdict: { eq: PASS } }"),
            "",
        ),
        producer(&[
            ("review", "verdict: PASS"),
            ("notes", "note: n"),
            ("extra", "verdict: FAIL"),
        ]),
    )
    .await;
    assert_took_b(&daemon, &run_id, &run).await;
}

/// Whatever the order in which the node declares them.
#[tokio::test]
async fn between_two_carried_outputs_the_first_port_of_the_edge_wins() {
    for outputs in [["review", "notes"], ["notes", "review"]] {
        let (daemon, run_id, run) = run_to_end(
            pipeline_yaml(&outputs, &two_port_edges("{ verdict: { eq: PASS } }"), ""),
            producer(&[("review", "verdict: PASS"), ("notes", "verdict: FAIL")]),
        )
        .await;
        assert_took_b(&daemon, &run_id, &run).await;
    }
}

#[tokio::test]
async fn the_second_carried_output_beats_a_non_carried_one_declared_later() {
    let (daemon, run_id, run) = run_to_end(
        pipeline_yaml(
            &["review", "notes", "extra"],
            &two_port_edges("{ verdict: { eq: PASS } }"),
            "",
        ),
        producer(&[
            ("review", "note: n"),
            ("notes", "verdict: PASS"),
            ("extra", "verdict: FAIL"),
        ]),
    )
    .await;
    assert_took_b(&daemon, &run_id, &run).await;
}

#[tokio::test]
async fn a_qualified_field_keeps_reading_its_own_output() {
    let (daemon, run_id, run) = run_to_end(
        pipeline_yaml(
            &["review", "notes", "extra"],
            &two_port_edges("{ review.verdict: { eq: PASS } }"),
            "",
        ),
        producer(&[
            ("review", "verdict: PASS"),
            ("notes", "verdict: FAIL"),
            ("extra", "verdict: FAIL"),
        ]),
    )
    .await;
    assert_took_b(&daemon, &run_id, &run).await;
}

#[tokio::test]
async fn a_loop_exit_reads_the_carried_output_and_the_park_message_names_it() {
    let edges = "  - source: { node: a, port: review }
    target: { node: a, port: review }
    when: { verdict: { eq: FAIL } }
  - source: { node: a, port: review }
    target: { node: b, port: review }
    when: { verdict: { eq: PASS } }
";
    let loops = "loops:\n  - { id: review_loop, kind: bounded, members: [a], max_iter: 1 }\n";
    let (_daemon, _run_id, run) = run_to_end(
        pipeline_yaml(&["review", "notes"], edges, loops),
        producer(&[("review", "verdict: FAIL"), ("notes", "verdict: PASS")]),
    )
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run}");
    assert_eq!(run["awaiting_reason_code"], "region_exhausted", "{run}");
    assert!(
        run["nodes"]["b"]["status"] != "completed" && run["nodes"]["b"]["status"] != "running",
        "b never starts: {run}"
    );
    let reason = run["awaiting_reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("verdict=FAIL") && !reason.contains("verdict=PASS"),
        "the park message names the value the routing read: {reason}"
    );
    assert_eq!(
        run["awaiting_verdict"],
        serde_json::json!({ "verdict": "FAIL" }),
        "the Run view says the same value: {run}"
    );
}

#[tokio::test]
async fn a_run_no_edge_matches_names_the_value_the_routing_read() {
    let edges = "  - source: { node: a, port: review }
    target: { node: b, port: review }
    when: { verdict: { eq: PASS } }
";
    let (_daemon, _run_id, run) = run_to_end(
        pipeline_yaml(&["review", "notes"], edges, ""),
        producer(&[("review", "verdict: FAIL"), ("notes", "verdict: PASS")]),
    )
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run}");
    assert_eq!(run["awaiting_reason_code"], "unrouted", "{run}");
    let reason = run["awaiting_reason"].as_str().unwrap_or_default();
    assert!(
        reason.contains("verdict=FAIL") && !reason.contains("verdict=PASS"),
        "the park message names the value the routing read: {reason}"
    );
}
