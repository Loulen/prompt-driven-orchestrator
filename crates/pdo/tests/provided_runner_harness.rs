//! The Affectation is asked with the harness the Run runs on (CORE-432), the
//! test extension as the provider, its Runners full (nothing starts: no
//! harness needs to be installed):
//!
//! - a Run that names none: the instance's default (`claude` out of the box,
//!   the instance's default harness once one is set);
//! - a Run that names one, over HTTP (`harness`, `agent_choice`) and the CLI
//!   (`--harness`);
//! - a fired Trigger: the harness it stores;
//! - a waiting Run asked again: the same harness;
//! - every harness the Run can launch (CORE-444): its own, then those its
//!   agent nodes pin or name, once each;
//! - the nodes that run on each harness but the Run's (API 0.51);
//! - the same harnesses and nodes, previewed by an extension before the Run
//!   exists (`Host::pipeline_harnesses`, API 0.51): resolved for its caller,
//!   the Projet, the Défaut of that caller and the agentic profiles
//!   included, refused where the caller may not read.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{script, seed, Fixture, PIPELINE, YAML};
use crate::test_extension::runners::Answer;
use crate::test_extension::{Refusal, TestExtension, ACTOR_HEADER};

/// `start → free → pinned → custom → end`: three agents, the second pinned
/// to `opencode`, the third naming `pi` as its own Agent.
const PINNED_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: free
    name: free
    type: agent
    outputs:
      - name: out
  - id: pinned
    name: pinned
    type: agent
    pin_harness: opencode
    outputs:
      - name: out
  - id: custom
    name: custom
    type: agent
    agent_choice: { mode: custom, harness: pi }
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: free, port: in }
  - source: { node: free, port: out }
    target: { node: pinned, port: in }
  - source: { node: pinned, port: out }
    target: { node: custom, port: in }
  - source: { node: custom, port: out }
    target: { node: end, port: result }
"#;

async fn full_runners(root: &Path) -> Fixture {
    full_runners_refusing(root, Refusal::Nothing).await
}

async fn full_runners_refusing(root: &Path, refusal: Refusal) -> Fixture {
    ensure_pdo_on_path();
    let (extension, control) = TestExtension::new(refusal);
    control.runners.answer(Answer::Wait);
    let daemon = TestDaemon::spawn_at_with_extensions(root, extension.boxed())
        .await
        .unwrap();
    Fixture { daemon, control }
}

fn seeded() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    seed(YAML, vec![("a", script("a")), ("b", script("b"))])(root.path()).unwrap();
    root
}

/// `POST /runs` with `extra` over the minimal body: the id of the Run.
async fn post_run(f: &Fixture, root: &Path, extra: Value) -> String {
    let mut body = json!({ "pipeline": PIPELINE, "input": "hello", "target_repo": root });
    body.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", f.daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let created: Value = resp.json().await.unwrap();
    assert_eq!(status, 201, "{created}");
    created["run_id"].as_str().unwrap().to_string()
}

/// Every harness of the last Affectation asked for `run_id`.
fn asked_harnesses(f: &Fixture, run_id: &str) -> Vec<String> {
    f.control
        .runners
        .requests()
        .into_iter()
        .rev()
        .find(|r| r.run_id == run_id)
        .map(|r| r.harnesses)
        .unwrap_or_default()
}

/// The harness of the last Affectation asked for `run_id`.
fn asked_harness(f: &Fixture, run_id: &str) -> Option<String> {
    f.control
        .runners
        .requests()
        .into_iter()
        .rev()
        .find(|r| r.run_id == run_id)
        .and_then(|r| r.harness)
}

#[tokio::test]
async fn the_affectation_carries_the_harness_the_run_runs_on() {
    let root = seeded();
    let f = full_runners(root.path()).await;

    let inherited = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_harness(&f, &inherited).as_deref(), Some("claude"));

    let named = post_run(&f, root.path(), json!({ "harness": "opencode" })).await;
    assert_eq!(asked_harness(&f, &named).as_deref(), Some("opencode"));

    let custom = post_run(
        &f,
        root.path(),
        json!({ "agent_choice": { "mode": "custom", "harness": "pi" } }),
    )
    .await;
    assert_eq!(asked_harness(&f, &custom).as_deref(), Some("pi"));

    // Asked again once a place may have freed (the oldest first, up to the
    // first that still waits): the same harness.
    f.control.runners.place_freed();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !f
        .control
        .runners
        .requests()
        .iter()
        .any(|r| r.waiting && r.run_id == inherited)
    {
        assert!(std::time::Instant::now() < deadline, "never asked again");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    for request in f.control.runners.requests() {
        let first = f
            .control
            .runners
            .requests()
            .into_iter()
            .find(|r| r.run_id == request.run_id)
            .unwrap();
        assert_eq!(request.harness, first.harness, "{request:?}");
    }

    // The instance's default harness, for a Run that inherits.
    let resp = reqwest::Client::new()
        .put(format!("{}/settings", f.daemon.url()))
        .json(&json!({ "default_harness": "copilot" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let defaulted = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_harness(&f, &defaulted).as_deref(), Some("copilot"));

    // The journal a person reads while the daemon runs.
    let journal = f.daemon.get_json("/ext/test/runners/requests").await;
    // Its two script nodes launch no harness: the Run's own alone.
    assert_eq!(asked_harnesses(&f, &custom), ["pi"]);
    let of = |run: &str| {
        journal
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["run_id"] == run)
            .map(|r| r["harness"].clone())
    };
    assert_eq!(of(&custom), Some(json!("pi")), "{journal:#}");
}

#[tokio::test]
async fn the_cli_and_a_trigger_hand_their_harness_to_the_affectation() {
    let root = seeded();
    let f = full_runners(root.path()).await;

    let url = f.daemon.url();
    let target = root.path().to_path_buf();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_pdo"))
            .args([
                "run",
                "create",
                PIPELINE,
                "--input",
                "hello",
                "--harness",
                "opencode",
            ])
            .arg("--target-repo")
            .arg(target)
            .env("PDO_DAEMON_URL", url)
            .env_remove("PDO_RUN_ID")
            .env_remove("PDO_NODE_ID")
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let asked = f.control.runners.requests();
    assert!(!asked.is_empty(), "{asked:?}");
    assert!(
        asked
            .iter()
            .all(|r| r.harness.as_deref() == Some("opencode")),
        "{asked:?}"
    );

    let client = reqwest::Client::new();
    let trigger: Value = client
        .post(format!("{}/triggers", f.daemon.url()))
        .json(&json!({
            "name": "nightly",
            "pipeline_id": PIPELINE,
            "cron": "0 3 * * *",
            "input_template": "go",
            "target_repo": root.path(),
            "harness": "pi",
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = trigger["id"].as_str().expect("a Trigger").to_string();
    let fired: Value = client
        .post(format!("{}/triggers/{id}/fire", f.daemon.url()))
        .json(&json!({}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(fired["fired"], true, "{fired}");
    let run_id = fired["run_id"].as_str().expect("the fired Run").to_string();
    let first = f
        .control
        .runners
        .requests()
        .into_iter()
        .find(|r| r.run_id == run_id)
        .unwrap();
    assert_eq!(first.harness.as_deref(), Some("pi"));
}

#[tokio::test]
async fn the_affectation_carries_every_harness_the_pipeline_can_launch() {
    let root = tempfile::tempdir().unwrap();
    seed(
        PINNED_YAML,
        vec![
            ("free", "do it".to_string()),
            ("pinned", "do it".to_string()),
            ("custom", "do it".to_string()),
        ],
    )(root.path())
    .unwrap();
    let f = full_runners(root.path()).await;

    let inherited = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_harness(&f, &inherited).as_deref(), Some("claude"));
    assert_eq!(
        asked_harnesses(&f, &inherited),
        ["claude", "opencode", "pi"],
        "the Run's harness first, then the pinned ones in name order"
    );

    // A harness the Run names and a node pins is named once.
    let named = post_run(&f, root.path(), json!({ "harness": "opencode" })).await;
    assert_eq!(asked_harnesses(&f, &named), ["opencode", "pi"]);

    // Asked again once a place may have freed: the same harnesses.
    f.control.runners.place_freed();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !f
        .control
        .runners
        .requests()
        .iter()
        .any(|r| r.waiting && r.run_id == inherited)
    {
        assert!(std::time::Instant::now() < deadline, "never asked again");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let again = f
        .control
        .runners
        .requests()
        .into_iter()
        .find(|r| r.waiting && r.run_id == inherited)
        .unwrap();
    assert_eq!(again.harnesses, ["claude", "opencode", "pi"]);
    assert_eq!(
        serde_json::to_value(again.harness_nodes).unwrap(),
        pinned_nodes(),
        "asked again with the same nodes"
    );

    // The journal a person reads while the daemon runs.
    let journal = f.daemon.get_json("/ext/test/runners/requests").await;
    let first = journal
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["run_id"] == inherited)
        .unwrap();
    assert_eq!(first["harnesses"], json!(["claude", "opencode", "pi"]));
    assert_eq!(first["harness_nodes"], pinned_nodes(), "{first:#}");
}

/// The nodes of [`PINNED_YAML`] off a Run on `claude`, as the wire names
/// them.
fn pinned_nodes() -> Value {
    json!({
        "opencode": [{ "id": "pinned", "name": "pinned" }],
        "pi": [{ "id": "custom", "name": "custom" }],
    })
}

/// The nodes that run on each harness but the Run's, in the last
/// Affectation asked for `run_id`, as the wire names them.
fn asked_nodes(f: &Fixture, run_id: &str) -> Value {
    f.control
        .runners
        .requests()
        .into_iter()
        .rev()
        .find(|r| r.run_id == run_id)
        .map(|r| serde_json::to_value(r.harness_nodes).unwrap())
        .unwrap_or(Value::Null)
}

/// `start → one → two → plain → other → end`: agents on `pi` with two
/// different models, one with no explicit model, one on `opencode`.
const MODELS_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: one
    name: One
    type: agent
    agent_choice: { mode: custom, harness: pi, model: litellm/one }
    outputs:
      - name: out
  - id: two
    name: two
    type: agent
    agent_choice: { mode: custom, harness: pi, model: litellm/two }
    outputs:
      - name: out
  - id: plain
    name: plain
    type: agent
    agent_choice: { mode: custom, harness: pi }
    outputs:
      - name: out
  - id: other
    name: other
    type: agent
    agent_choice: { mode: custom, harness: opencode, model: vendor/three }
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: one, port: in }
  - source: { node: one, port: out }
    target: { node: two, port: in }
  - source: { node: two, port: out }
    target: { node: plain, port: in }
  - source: { node: plain, port: out }
    target: { node: other, port: in }
  - source: { node: other, port: out }
    target: { node: end, port: result }
"#;

/// The harness, model and node of each agent node, as the wire carries them.
fn expected_node_models() -> Value {
    json!([
        { "node": { "id": "one", "name": "One" }, "harness": "pi", "model": "litellm/one" },
        { "node": { "id": "two", "name": "two" }, "harness": "pi", "model": "litellm/two" },
        { "node": { "id": "plain", "name": "plain" }, "harness": "pi", "model": null },
        { "node": { "id": "other", "name": "other" }, "harness": "opencode", "model": "vendor/three" },
    ])
}

fn models_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    seed(
        MODELS_YAML,
        ["one", "two", "plain", "other"]
            .map(|id| (id, "do it".to_string()))
            .to_vec(),
    )(root.path())
    .unwrap();
    root
}

#[tokio::test]
async fn the_models_of_the_nodes_come_with_the_harnesses_of_a_pipeline() {
    let root = models_root();
    let f = full_runners(root.path()).await;

    // Each node keeps its own model, whichever harness the Run runs on, and
    // a node with no explicit model says so.
    let (status, read) = preview(
        &f,
        None,
        json!({ "pipeline_id": PIPELINE, "harness": "pi" }),
    )
    .await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["node_models"], expected_node_models(), "{read:#}");

    // The Affectation of the Run asks with the same models.
    let created = post_run(&f, root.path(), json!({ "harness": "pi" })).await;
    let asked = f
        .control
        .runners
        .requests()
        .into_iter()
        .rev()
        .find(|r| r.run_id == created)
        .map(|r| serde_json::to_value(r.node_models).unwrap());
    assert_eq!(asked, Some(expected_node_models()));
}

/// A seeded root with [`PINNED_YAML`].
fn pinned_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    seed(
        PINNED_YAML,
        vec![
            ("free", "do it".to_string()),
            ("pinned", "do it".to_string()),
            ("custom", "do it".to_string()),
        ],
    )(root.path())
    .unwrap();
    root
}

/// `method path` as the caller `actor` (`None`: the local operator): its
/// status and JSON body.
async fn call(
    f: &Fixture,
    method: reqwest::Method,
    path: &str,
    actor: Option<&str>,
    body: Value,
) -> (u16, Value) {
    let mut request = reqwest::Client::new()
        .request(method, format!("{}{path}", f.daemon.url()))
        .json(&body);
    if let Some(actor) = actor {
        request = request.header(ACTOR_HEADER, actor);
    }
    let resp = request.send().await.unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

/// The preview `body` asks for, as `actor`, through the test extension's
/// `Host::pipeline_harnesses`.
async fn preview(f: &Fixture, actor: Option<&str>, body: Value) -> (u16, Value) {
    call(
        f,
        reqwest::Method::POST,
        "/ext/test/pipeline-harnesses",
        actor,
        body,
    )
    .await
}

#[tokio::test]
async fn the_affectation_names_the_nodes_of_each_other_harness() {
    let root = pinned_root();
    let f = full_runners(root.path()).await;

    let inherited = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_nodes(&f, &inherited), pinned_nodes());

    // The node pinned to the Run's own harness is not named.
    let named = post_run(&f, root.path(), json!({ "harness": "opencode" })).await;
    assert_eq!(
        asked_nodes(&f, &named),
        json!({ "pi": [{ "id": "custom", "name": "custom" }] })
    );
}

#[tokio::test]
async fn an_extension_previews_the_harnesses_a_pipeline_would_launch() {
    let root = pinned_root();
    let f = full_runners(root.path()).await;

    // What the Affectation of the Run would carry, nothing created.
    let (status, read) = preview(&f, None, json!({ "pipeline_id": PIPELINE })).await;
    assert_eq!(status, 200, "{read}");
    assert_eq!(read["harness"], "claude");
    assert_eq!(read["harnesses"], json!(["claude", "opencode", "pi"]));
    assert_eq!(read["harness_nodes"], pinned_nodes());
    assert!(f.control.runners.requests().is_empty(), "nothing asked");
    let created = post_run(&f, root.path(), json!({})).await;
    assert_eq!(asked_nodes(&f, &created), read["harness_nodes"]);
    assert_eq!(asked_harnesses(&f, &created), ["claude", "opencode", "pi"]);

    // The harness a creation names.
    let (_, read) = preview(
        &f,
        None,
        json!({ "pipeline_id": PIPELINE, "harness": "opencode" }),
    )
    .await;
    assert_eq!(read["harnesses"], json!(["opencode", "pi"]));
    assert_eq!(
        read["harness_nodes"],
        json!({ "pi": [{ "id": "custom", "name": "custom" }] })
    );

    // A profile the creation names, read from the profiles.
    let (status, profile) = call(
        &f,
        reqwest::Method::POST,
        "/settings/agent-profiles",
        None,
        json!({ "name": "Copilot", "harness": "copilot" }),
    )
    .await;
    assert_eq!(status, 201, "{profile}");
    let profile = profile["id"].as_str().unwrap().to_string();
    let choice = json!({ "mode": "profile", "profile_id": profile });
    let (_, read) = preview(
        &f,
        None,
        json!({ "pipeline_id": PIPELINE, "agent_choice": choice }),
    )
    .await;
    assert_eq!(read["harness"], "copilot", "{read}");
    assert_eq!(read["harnesses"], json!(["copilot", "opencode", "pi"]));

    // The Défaut of the caller, and of nobody else.
    let (status, body) = call(
        &f,
        reqwest::Method::PUT,
        "/actors/me/agent-default",
        Some("bob"),
        json!({ "profile_id": profile }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (_, read) = preview(&f, Some("bob"), json!({ "pipeline_id": PIPELINE })).await;
    assert_eq!(read["harness"], "copilot", "{read}");
    let (_, read) = preview(&f, Some("alice"), json!({ "pipeline_id": PIPELINE })).await;
    assert_eq!(read["harness"], "claude", "{read}");

    // The Projet's Agent, over the Défaut of the caller.
    let (status, project) = call(
        &f,
        reqwest::Method::POST,
        "/projects",
        None,
        json!({ "name": "Product" }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    let project = project["id"].as_str().unwrap().to_string();
    let (status, body) = call(
        &f,
        reqwest::Method::PATCH,
        &format!("/projects/{project}"),
        None,
        json!({ "agent_choice": { "mode": "custom", "harness": "pi" } }),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let (_, read) = preview(
        &f,
        Some("bob"),
        json!({ "pipeline_id": PIPELINE, "project_id": project }),
    )
    .await;
    assert_eq!(read["harness"], "pi", "{read}");
    assert_eq!(read["harnesses"], json!(["pi", "opencode"]));
    assert_eq!(
        read["harness_nodes"],
        json!({ "opencode": [{ "id": "pinned", "name": "pinned" }] })
    );

    // What does not exist, and what leaves the library.
    for (body, error) in [
        (json!({ "pipeline_id": "nope" }), "pipeline not found: nope"),
        (
            json!({ "pipeline_id": "../two-on-runner" }),
            "pipeline not found: ../two-on-runner",
        ),
        (
            json!({ "pipeline_id": PIPELINE, "project_id": "prj-nope" }),
            "project not found: prj-nope",
        ),
    ] {
        let (status, read) = preview(&f, None, body).await;
        assert_eq!((status, read["error"].as_str()), (404, Some(error)));
    }
    let (status, _) = preview(&f, None, json!({ "pipeline_id": " " })).await;
    assert_eq!(status, 400);
}

#[tokio::test]
async fn a_preview_refuses_what_its_caller_may_not_read() {
    let root = pinned_root();
    let refusal =
        Refusal::parse("pipeline:read~bob,pipeline:read~carol?,project:read~dave?").unwrap();
    let f = full_runners_refusing(root.path(), refusal).await;

    let (status, read) = preview(&f, Some("bob"), json!({ "pipeline_id": PIPELINE })).await;
    assert_eq!(status, 403, "{read}");
    // A concealed refusal reads as a pipeline that does not exist.
    let (status, read) = preview(&f, Some("carol"), json!({ "pipeline_id": PIPELINE })).await;
    assert_eq!(
        (status, read["error"].as_str()),
        (404, Some("pipeline not found: two-on-runner"))
    );

    let (status, project) = call(
        &f,
        reqwest::Method::POST,
        "/projects",
        None,
        json!({ "name": "Product" }),
    )
    .await;
    assert_eq!(status, 201, "{project}");
    let project = project["id"].as_str().unwrap().to_string();
    let body = json!({ "pipeline_id": PIPELINE, "project_id": project });
    let (status, read) = preview(&f, Some("dave"), body.clone()).await;
    assert_eq!(
        (status, read["error"].as_str()),
        (404, Some(format!("project not found: {project}").as_str()))
    );
    let (status, read) = preview(&f, Some("alice"), body).await;
    assert_eq!(status, 200, "{read}");
}
