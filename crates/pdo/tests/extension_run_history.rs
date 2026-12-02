//! Against the real daemon, with the test extension: the history of the
//! Runs as an extension reads it through its `Host`, one read per test.
//!
//! - **Runs of a period** (`Host::runs`): the Runs started in it, each under
//!   its Pipeline **absorbed** (a renamed Pipeline counts under its new key),
//!   with its version, its state (an archived Run keeps the one it ended in)
//!   and its parent; a Run its caller may not read is absent.
//! - **Events** (`Host::run_events`): a Run's events in the frozen shape of
//!   `/ws`, the Actor of a gesture in its `payload`; `404` for a Run unknown
//!   or unreadable by the caller.
//! - **Steering** (`Host::run_steering`): the Messages de pilotage of each
//!   agent attempt, read from its transcript; « unreadable » with its reason
//!   for a harness without a steering source, never `0`. The same reads on
//!   the extension's command line.

use pdo_harness::claude_transcript::cc_project_dirname;
use pdo_run::domain::event::{Event, EventKind};
use pdo_workspace::domain::worktree_layout::worktree_dir_for_run;
use serde_json::{json, Value};

use crate::common::flow::git_init;
use crate::common::TestDaemon;
use crate::test_extension::{Refusal, TestExtension, ACTOR_HEADER};

const STEERED: &str = "20261130-100000-steered";
const QUIET: &str = "20261130-110000-quiet";
const CHILD: &str = "20261130-120000-child";
const PERIOD: &str = "from=2026-11-30T00:00:00Z&to=2026-12-01T00:00:00Z";

fn event(run: &str, ts: &str, kind: EventKind, node: Option<&str>, payload: Value) -> Event {
    Event {
        id: None,
        run_id: run.into(),
        ts: ts.into(),
        kind,
        node_id: node.map(str::to_string),
        iter: node.map(|_| 1),
        payload: Some(payload),
    }
}

/// A daemon with three Runs of the 30th of November: `STEERED` (Pipeline
/// `deploy-old`, version 3, Projet `p1`, completed, a Node a person typed into
/// once and that was completed by hand), `QUIET` (same Pipeline, version 4,
/// Projet `p2`, a Node nobody typed into, failed then archived) and `CHILD`,
/// a child Run of `STEERED` on an `opencode` Node, still running. Then
/// `deploy-old` is renamed `deploy` (its absorption).
async fn daemon_with_history() -> (TestDaemon, crate::test_extension::Control) {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(git_init, ext.boxed())
        .await
        .unwrap();
    let repo = daemon.target_repo();
    let started = |run: &str, ts: &str, version: u32, project: &str, more: Value| {
        let mut payload = json!({
            "pipeline_id": "deploy-old", "pipeline_name": "Deploy",
            "pipeline_version": { "number": version, "title": format!("v{version}") },
            "project_id": project, "target_repo": repo, "input": "go",
            "node_defs": [{ "id": "write", "name": "Write", "node_type": "agent",
                            "isolated_worktree": false }],
        });
        payload
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        event(run, ts, EventKind::RunStarted, None, payload)
    };
    let node = |run: &str, ts: &str, session: &str, harness: &str| {
        event(
            run,
            ts,
            EventKind::NodeStarted,
            Some("write"),
            json!({ "node_type": "agent", "harness": harness, "session_id": session,
                    "isolated_worktree": false, "interactive": false }),
        )
    };
    for seeded in [
        started(STEERED, "2026-11-30T10:00:00Z", 3, "p1", json!({})),
        node(STEERED, "2026-11-30T10:00:01Z", "s-steered", "claude"),
        event(
            STEERED,
            "2026-11-30T10:05:00Z",
            EventKind::NodeCompleted,
            Some("write"),
            json!({ "source": "mark_node_done",
                    "actor": { "kind": "identified", "namespace": "test", "id": "alice" } }),
        ),
        event(
            STEERED,
            "2026-11-30T10:05:01Z",
            EventKind::RunCompleted,
            None,
            json!({}),
        ),
        started(QUIET, "2026-11-30T11:00:00Z", 4, "p2", json!({})),
        node(QUIET, "2026-11-30T11:00:01Z", "s-quiet", "claude"),
        event(
            QUIET,
            "2026-11-30T11:02:00Z",
            EventKind::NodeFailed,
            Some("write"),
            json!({ "reason": "tests red" }),
        ),
        event(
            QUIET,
            "2026-11-30T11:02:01Z",
            EventKind::RunFailed,
            None,
            json!({}),
        ),
        started(
            CHILD,
            "2026-11-30T12:00:00Z",
            4,
            "p1",
            json!({ "pipeline_id": "review", "pipeline_name": "Review",
                    "parent_run_id": STEERED, "parent_node_id": "write" }),
        ),
        node(CHILD, "2026-11-30T12:00:01Z", "s-child", "opencode"),
    ] {
        daemon.seed_event(seeded).await;
    }
    daemon.seed_run_archived(QUIET).await;

    // The transcripts: the launch prompt, then (on STEERED) one typed message.
    let home = daemon.repo_root().join("home");
    let launch = json!({ "type": "user", "message": { "role": "user", "content": "go" } });
    let typed = json!({ "type": "user", "message": { "role": "user", "content": "use v2" } });
    for (run, session, lines) in [
        (STEERED, "s-steered", format!("{launch}\n{typed}\n")),
        (QUIET, "s-quiet", format!("{launch}\n")),
    ] {
        let dir = home
            .join(".claude/projects")
            .join(cc_project_dirname(&worktree_dir_for_run(
                std::path::Path::new(&repo),
                run,
            )));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{session}.jsonl")), lines).unwrap();
    }

    // Rename `deploy-old` to `deploy`: the absorption Stats applies too.
    let resp = reqwest::Client::new()
        .post(format!("{}/stats/absorptions", daemon.url()))
        .json(&json!({
            "dimension": "pipeline",
            "absorbent": { "key": "deploy", "name": "Deploy" },
            "members": [{ "key": "deploy-old", "name": "Deploy" }],
        }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.text().await.unwrap());
    (daemon, control)
}

/// `GET /ext/test/history/<path>` as `actor` (the local operator when
/// `None`): its status and its body.
async fn history(daemon: &TestDaemon, path: &str, actor: Option<&str>) -> (u16, Value) {
    let mut request =
        reqwest::Client::new().get(format!("{}/ext/test/history/{path}", daemon.url()));
    if let Some(actor) = actor {
        request = request.header(ACTOR_HEADER, actor);
    }
    let resp = request.send().await.unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_runs_of_a_period_carry_their_absorbed_pipeline_version_state_and_parent() {
    let (daemon, control) = daemon_with_history().await;
    let (status, runs) = history(&daemon, &format!("runs?{PERIOD}"), None).await;
    assert_eq!(status, 200, "{runs}");
    let rows: Vec<Value> = runs
        .as_array()
        .unwrap()
        .iter()
        .map(|run| {
            json!([
                run["run_id"],
                run["pipeline_id"],
                run["launched_pipeline_id"],
                run["pipeline_version"],
                run["status"],
                run["archived"],
                run["parent_run_id"]
            ])
        })
        .collect();
    assert_eq!(
        rows,
        [
            json!([STEERED, "deploy", "deploy-old", 3, "completed", false, null]),
            json!([QUIET, "deploy", "deploy-old", 4, "failed", true, null]),
            json!([CHILD, "review", "review", 4, "running", false, STEERED]),
        ]
    );
    assert_eq!(runs[0]["project_id"], "p1");

    let (_, before) = history(
        &daemon,
        "runs?from=2026-11-29T00:00:00Z&to=2026-11-30T00:00:00Z",
        None,
    )
    .await;
    assert_eq!(before, json!([]), "the period is on the start");

    // A malformed or inverted period is refused, never read as an empty one.
    for period in [
        "from=garbage&to=x",
        "from=2026-12-01T00:00:00Z&to=2026-11-01T00:00:00Z",
    ] {
        let (status, refusal) = history(&daemon, &format!("runs?{period}"), None).await;
        assert_eq!(status, 400, "{period}: {refusal}");
        assert!(refusal["error"].as_str().unwrap().contains("period"));
    }

    // Bob may not read the Runs of p2: QUIET is no longer his.
    control.set(Refusal::parse("run:read@p2~bob").unwrap());
    let (_, bobs) = history(&daemon, &format!("runs?{PERIOD}"), Some("bob")).await;
    let ids: Vec<&str> = bobs
        .as_array()
        .unwrap()
        .iter()
        .map(|run| run["run_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [STEERED, CHILD]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_reads_its_events_in_the_shape_of_ws_with_the_actor_of_its_gestures() {
    let (daemon, control) = daemon_with_history().await;
    let (status, events) = history(&daemon, &format!("runs/{STEERED}/events"), None).await;
    assert_eq!(status, 200, "{events}");
    let kinds: Vec<&str> = events
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "run_started",
            "node_started",
            "node_completed",
            "run_completed"
        ]
    );
    let forced = &events[2];
    assert_eq!(forced["run_id"], STEERED);
    assert_eq!(forced["node_id"], "write");
    assert_eq!(forced["iter"], 1);
    assert_eq!(forced["payload"]["source"], "mark_node_done");
    assert_eq!(forced["payload"]["actor"]["id"], "alice");
    assert!(forced["id"].is_i64(), "the id of the log: {forced}");

    let (status, unknown) = history(&daemon, "runs/nowhere/events", None).await;
    assert_eq!(status, 404, "{unknown}");
    control.set(Refusal::parse("run:read@p2~bob").unwrap());
    let (status, _) = history(&daemon, &format!("runs/{QUIET}/events"), Some("bob")).await;
    assert_eq!(status, 404, "an unreadable Run is an unknown one");
    let (status, _) = history(&daemon, &format!("runs/{QUIET}/events"), Some("carol")).await;
    assert_eq!(status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_steering_of_each_attempt_is_read_from_its_transcript_and_never_a_false_zero() {
    let (daemon, _control) = daemon_with_history().await;
    let steering = |run: &'static str| {
        let daemon = &daemon;
        async move {
            let (status, body) = history(daemon, &format!("runs/{run}/steering"), None).await;
            assert_eq!(status, 200, "{body}");
            body
        }
    };
    assert_eq!(
        steering(STEERED).await,
        json!([{ "node_id": "write", "iter": 1, "harness": "claude", "interactive": false,
                 "messages": 1, "unreadable": null }])
    );
    assert_eq!(
        steering(QUIET).await[0]["messages"],
        0,
        "readable, nobody typed"
    );
    let child = steering(CHILD).await;
    assert_eq!(child[0]["messages"], Value::Null);
    assert_eq!(child[0]["unreadable"], "session not resolvable on opencode");
}

/// `pdo ext test <args…>` as the local operator: its code, stdout and stderr.
async fn cli(daemon: &TestDaemon, args: &[&str]) -> (i64, String, String) {
    use base64::Engine;
    let resp = reqwest::Client::new()
        .post(format!("{}/ext-cli/test", daemon.url()))
        .json(&json!({ "args": args, "stdin": "" }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    let body: Value = resp.json().await.unwrap();
    let decode = |key: &str| {
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(body[key].as_str().unwrap())
            .unwrap();
        String::from_utf8(bytes).unwrap()
    };
    (
        body["code"].as_i64().unwrap(),
        decode("stdout"),
        decode("stderr"),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn the_command_line_of_the_extension_reads_the_same_history() {
    let (daemon, _control) = daemon_with_history().await;
    let (code, out, _) = cli(
        &daemon,
        &[
            "history",
            "runs",
            "2026-11-30T00:00:00Z",
            "2026-12-01T00:00:00Z",
        ],
    )
    .await;
    assert_eq!(code, 0);
    let runs: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(runs.as_array().unwrap().len(), 3);
    let (code, out, _) = cli(&daemon, &["history", "steering", STEERED]).await;
    assert_eq!(code, 0);
    let steering: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(steering[0]["messages"], 1);
    let (code, out, _) = cli(&daemon, &["history", "events", STEERED]).await;
    assert_eq!(code, 0);
    assert_eq!(
        serde_json::from_str::<Value>(&out).unwrap()[2]["payload"]["actor"]["id"],
        "alice"
    );
    let (code, _, err) = cli(&daemon, &["history", "events", "nowhere"]).await;
    assert_eq!(code, 1);
    assert!(err.contains("(404)"), "{err}");
}
