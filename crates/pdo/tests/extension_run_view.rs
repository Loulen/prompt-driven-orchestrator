//! API 0.12 against the real daemon, with the test extension: a Run as an
//! extension sees it.
//!
//! - **Presences**: two connections of `/ws` under two Actors show the same
//!   Run (`{"type": "show_run"}`): two Presences, read by the extension's
//!   `Host::presences` and by `GET /runs/presences`; one closes: one remains.
//!   Each arrival and departure reaches the extension's `on_event` and `/ws`.
//!   Two tabs of one Actor are one Presence; a Run the caller may not read,
//!   or that does not exist, is no Presence.
//! - **Life of a connection** (0.23): a tab that reconnects (`/ws?tab=<id>`)
//!   replaces its old connection, whose Presence falls at once; two tabs of
//!   one Actor keep a Presence each; a connection that answers no Ping is
//!   dropped once mute, and its Presence falls (the delay shortened here).
//! - **Cost**: `Host::run_cost` answers the cost `GET /runs/<id>` gives the
//!   Info tab, a lower bound and an unknown amount included.
//! - **Names** (0.37): `Host::run_names` answers the name and the named
//!   `node_defs` of `GET /runs/<id>`, follows a renaming at once, keeps them
//!   across a restart and once the Run is archived (0.48, a restart
//!   included), and answers nothing once it is forgotten or for a Run the
//!   daemon does not know.
//! - **Worktree** (0.38): `Host::run_worktree` answers the worktree of the
//!   Run's primary repository, on disk with the Run's branch checked out,
//!   keeps it across a restart and once the Run finished, answers it absent
//!   once the Run is archived,
//!   and nothing once it is forgotten or for a Run the daemon does not know.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use crate::common::flow::{
    completed_solo_run, git_init, seed_solo, solo_pipeline_yaml, write_pipeline,
};
use crate::common::{ws_text, TestDaemon};
use crate::test_extension::{Refusal, TestExtension};

const RUN: &str = "20261009-100000-presence";

async fn daemon_with_a_run() -> (TestDaemon, crate::test_extension::Control) {
    let (ext, control) = TestExtension::new(Refusal::Nothing);
    let daemon = TestDaemon::spawn_with_extensions(git_init, ext.boxed())
        .await
        .unwrap();
    daemon.seed_run_in(RUN, "solo", &daemon.target_repo()).await;
    (daemon, control)
}

/// The extension's view of `run_id`: `{presences, cost}`.
async fn view(daemon: &TestDaemon, run_id: &str) -> Value {
    let resp = reqwest::Client::new()
        .get(format!("{}/ext/test/runs/{run_id}/view", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    resp.json().await.unwrap()
}

/// The ids of the Actors present on `run_id`, as the extension reads them.
async fn present(daemon: &TestDaemon, run_id: &str) -> Vec<String> {
    view(daemon, run_id).await["presences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|presence| presence["actor"]["id"].as_str().unwrap_or("?").to_string())
        .collect()
}

/// Poll until the Actors present on `run_id` are `expected`.
async fn wait_present(daemon: &TestDaemon, run_id: &str, expected: &[&str]) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let now = present(daemon, run_id).await;
        if now == expected {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "present on {run_id}: {now:?}, expected {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// `GET /runs/presences` as `actor`.
async fn open_runs(daemon: &TestDaemon, actor: &str) -> Value {
    let resp = reqwest::Client::new()
        .get(format!("{}/runs/presences", daemon.url()))
        .header("x-pdo-test-actor", actor)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    resp.json().await.unwrap()
}

fn show(run_id: Option<&str>) -> Message {
    Message::Text(
        json!({ "type": "show_run", "run_id": run_id })
            .to_string()
            .into(),
    )
}

/// The `(type, actor id)` of each Presence message on [`RUN`] `/ws` carried
/// within `window`.
async fn presence_messages<S>(ws: &mut S, window: Duration) -> Vec<(String, String)>
where
    S: StreamExt<
            Item = Result<
                tokio_tungstenite::tungstenite::Message,
                tokio_tungstenite::tungstenite::Error,
            >,
        > + Unpin,
{
    let mut seen = Vec::new();
    let deadline = tokio::time::Instant::now() + window;
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, ws.next()).await {
        let Some(text) = ws_text(&message) else {
            continue;
        };
        let message: Value = serde_json::from_str(text).unwrap();
        let kind = message["type"].as_str().unwrap_or_default();
        if kind.starts_with("presence_") && message["run_id"] == RUN {
            seen.push((
                kind.to_string(),
                message["actor"]["id"].as_str().unwrap().to_string(),
            ));
        }
    }
    seen
}

#[tokio::test]
async fn two_actors_showing_a_run_are_two_presences_until_one_leaves() {
    let (daemon, control) = daemon_with_a_run().await;
    let mut watcher = daemon.connect_ws_as("carol").await.unwrap();
    let mut alice = daemon.connect_ws_as("alice").await.unwrap();
    let mut bob = daemon.connect_ws_as("bob").await.unwrap();
    assert!(present(&daemon, RUN).await.is_empty(), "nobody yet");

    alice.send(show(Some(RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["alice"]).await;
    bob.send(show(Some(RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["alice", "bob"]).await;

    let open = open_runs(&daemon, "carol").await;
    assert_eq!(open["runs"].as_array().unwrap().len(), 1, "{open}");
    assert_eq!(open["runs"][0]["run_id"], RUN);
    assert_eq!(open["runs"][0]["presences"][1]["actor"]["id"], "bob");
    assert!(open["runs"][0]["presences"][0]["since"].is_string());

    bob.close(None).await.unwrap();
    wait_present(&daemon, RUN, &["alice"]).await;
    alice.send(show(None)).await.unwrap();
    wait_present(&daemon, RUN, &[]).await;

    let expected = vec![
        ("presence_arrived".to_string(), "alice".to_string()),
        ("presence_arrived".to_string(), "bob".to_string()),
        ("presence_left".to_string(), "bob".to_string()),
        ("presence_left".to_string(), "alice".to_string()),
    ];
    assert_eq!(
        presence_messages(&mut watcher, Duration::from_millis(500)).await,
        expected,
        "/ws announces each arrival and each departure"
    );
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let seen: Vec<(String, String)> = control
            .events()
            .iter()
            .filter(|event| {
                event["type"]
                    .as_str()
                    .is_some_and(|t| t.starts_with("presence_"))
            })
            .map(|event| {
                (
                    event["type"].as_str().unwrap().to_string(),
                    event["actor"]["id"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        if seen == expected {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the extension's on_event saw {seen:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn two_tabs_of_one_actor_are_one_presence_until_both_closed() {
    let (daemon, _control) = daemon_with_a_run().await;
    let mut first = daemon.connect_ws_as("alice").await.unwrap();
    let mut second = daemon.connect_ws_as("alice").await.unwrap();
    first.send(show(Some(RUN))).await.unwrap();
    second.send(show(Some(RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["alice"]).await;
    first.close(None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        present(&daemon, RUN).await,
        ["alice"],
        "her other tab still shows it"
    );
    drop(second);
    wait_present(&daemon, RUN, &[]).await;
}

#[tokio::test]
async fn a_run_the_caller_may_not_read_or_that_does_not_exist_is_no_presence() {
    let (daemon, control) = daemon_with_a_run().await;
    control.set(Refusal::parse("run:read~bob").unwrap());
    let mut bob = daemon.connect_ws_as("bob").await.unwrap();
    let mut alice = daemon.connect_ws_as("alice").await.unwrap();
    bob.send(show(Some(RUN))).await.unwrap();
    alice.send(show(Some("no-such-run"))).await.unwrap();
    alice.send(show(Some(RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["alice"]).await;
    assert!(present(&daemon, "no-such-run").await.is_empty());
    assert_eq!(
        open_runs(&daemon, "bob").await,
        json!({ "runs": [] }),
        "Bob may not read the Run: he sees nobody on it"
    );
    assert!(
        presence_messages(&mut bob, Duration::from_millis(300))
            .await
            .is_empty(),
        "nor its Presences on /ws"
    );
}

const OTHER_RUN: &str = "20261009-100500-presence";

/// Read `ws` until its Close frame; its code.
async fn close_code<S>(ws: &mut S) -> Option<u16>
where
    S: StreamExt<
            Item = Result<
                tokio_tungstenite::tungstenite::Message,
                tokio_tungstenite::tungstenite::Error,
            >,
        > + Unpin,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while let Ok(Some(Ok(message))) = tokio::time::timeout_at(deadline, ws.next()).await {
        if let Message::Close(frame) = message {
            return frame.map(|frame| u16::from(frame.code));
        }
    }
    None
}

#[tokio::test]
async fn a_tab_that_reconnects_replaces_its_old_connection_whose_presence_falls_at_once() {
    let (daemon, _control) = daemon_with_a_run().await;
    daemon
        .seed_run_in(OTHER_RUN, "solo", &daemon.target_repo())
        .await;
    let mut watcher = daemon.connect_ws_as("carol").await.unwrap();
    let mut old = daemon.connect_ws_from_tab("alice", "tab-1").await.unwrap();
    old.send(show(Some(RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["alice"]).await;

    // The old connection is still open on the daemon's side, as behind a
    // proxy that kept it half-open.
    let mut new = daemon.connect_ws_from_tab("alice", "tab-1").await.unwrap();
    let started = tokio::time::Instant::now();
    wait_present(&daemon, RUN, &[]).await;
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "the old Presence falls at once, not after {:?}",
        started.elapsed()
    );
    new.send(show(Some(OTHER_RUN))).await.unwrap();
    wait_present(&daemon, OTHER_RUN, &["alice"]).await;
    assert!(present(&daemon, RUN).await.is_empty(), "never on both Runs");
    assert_eq!(
        close_code(&mut old).await,
        Some(4000),
        "the replaced connection is closed with 4000"
    );

    let messages = presence_messages(&mut watcher, Duration::from_millis(300)).await;
    assert_eq!(
        messages,
        [
            ("presence_arrived".to_string(), "alice".to_string()),
            ("presence_left".to_string(), "alice".to_string()),
        ],
        "/ws announces the departure from the first Run"
    );
    let open = open_runs(&daemon, "carol").await;
    assert_eq!(open["runs"].as_array().unwrap().len(), 1, "{open}");
    assert_eq!(open["runs"][0]["run_id"], OTHER_RUN);
}

#[tokio::test]
async fn two_tabs_of_one_actor_on_two_runs_keep_their_presence_each() {
    let (daemon, _control) = daemon_with_a_run().await;
    daemon
        .seed_run_in(OTHER_RUN, "solo", &daemon.target_repo())
        .await;
    let mut first = daemon.connect_ws_from_tab("alice", "tab-1").await.unwrap();
    let mut second = daemon.connect_ws_from_tab("alice", "tab-2").await.unwrap();
    first.send(show(Some(RUN))).await.unwrap();
    second.send(show(Some(OTHER_RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["alice"]).await;
    wait_present(&daemon, OTHER_RUN, &["alice"]).await;
    // Bob reusing Alice's tab identity replaces none of her connections.
    let mut bob = daemon.connect_ws_from_tab("bob", "tab-1").await.unwrap();
    bob.send(show(Some(RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["alice", "bob"]).await;
    assert_eq!(present(&daemon, OTHER_RUN).await, ["alice"]);
}

#[tokio::test]
async fn a_connection_that_answers_no_ping_is_dropped_and_its_presence_falls() {
    let (daemon, _control) = daemon_with_a_run().await;
    let mute_after = Duration::from_millis(1500);
    daemon.set_stream_liveness(Duration::from_millis(200), mute_after);
    // Bob's client reads its stream, so it answers each Ping with a Pong.
    let mut bob = daemon.connect_ws_as("bob").await.unwrap();
    bob.send(show(Some(RUN))).await.unwrap();
    let reader = tokio::spawn(async move { while let Some(Ok(_)) = bob.next().await {} });
    wait_present(&daemon, RUN, &["bob"]).await;
    // Alice's never reads again after saying which Run it shows: no Pong.
    let mut alice = daemon.connect_ws_from_tab("alice", "tab-1").await.unwrap();
    let started = tokio::time::Instant::now();
    alice.send(show(Some(RUN))).await.unwrap();
    wait_present(&daemon, RUN, &["bob", "alice"]).await;

    wait_present(&daemon, RUN, &["bob"]).await;
    let fell = started.elapsed();
    assert!(fell >= mute_after, "not before the delay: {fell:?}");
    tokio::time::sleep(mute_after).await;
    assert_eq!(
        present(&daemon, RUN).await,
        ["bob"],
        "a connection that answers stays, well past the delay"
    );
    reader.abort();
    drop(alice);
}

/// Plant a Claude Code transcript of `model` for the Run's worktree, under
/// the daemon's home.
fn plant_transcript(daemon: &TestDaemon, model: &str, input: u64) {
    let worktree = std::path::Path::new(&daemon.target_repo())
        .join(".pdo/runs")
        .join(RUN)
        .join("worktree");
    let encoded = pdo_harness::claude_transcript::encode_working_dir(&worktree);
    let home = daemon.repo_root().join("home");
    let project = home.join(".claude/projects").join(encoded);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("s.jsonl"),
        format!(
            "{{\"type\":\"assistant\",\"requestId\":\"r1\",\"message\":{{\"id\":\"m1\",\
             \"model\":\"{model}\",\"usage\":{{\"input_tokens\":{input},\"output_tokens\":0}}}}}}\n"
        ),
    )
    .unwrap();
}

/// The cost `GET /runs/<id>` gives the Info tab.
async fn info_cost(daemon: &TestDaemon) -> Value {
    let resp = reqwest::Client::new()
        .get(format!("{}/runs/{RUN}", daemon.url()))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    resp.json::<Value>().await.unwrap()["cost"].clone()
}

#[tokio::test]
async fn the_host_reads_the_cost_the_info_tab_shows() {
    let (daemon, _control) = daemon_with_a_run().await;

    // No session left a cost: unknown on both sides, never $0.
    assert_eq!(info_cost(&daemon).await, Value::Null);
    let unknown = view(&daemon, RUN).await["cost"].clone();
    assert_eq!(unknown["usd"], Value::Null, "{unknown}");
    assert_eq!(unknown["partial"], false);

    // A model no tier prices: a lower bound naming it.
    plant_transcript(&daemon, "claude-mystery-9", 1_000_000);
    let info = info_cost(&daemon).await;
    let read = view(&daemon, RUN).await["cost"].clone();
    assert!(info.is_object(), "the Info tab has a cost now: {info}");
    assert_eq!(read["usd"], info["usd"], "{read} vs {info}");
    assert_eq!(read["partial"], info["partial"]);
    assert_eq!(read["partial"], true);
    assert_eq!(read["unpriced_models"], info["unpriced_models"]);
    assert_eq!(read["uncosted_harnesses"], json!([]));

    // A Run the daemon does not know has no cost at all.
    assert_eq!(view(&daemon, "no-such-run").await["cost"], Value::Null);
}

/// A daemon over `root` (a git repository holding the `solo` pipeline) with
/// the test extension.
async fn daemon_over(root: &std::path::Path) -> TestDaemon {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    TestDaemon::spawn_at_with_extensions(root, ext.boxed())
        .await
        .unwrap()
}

/// `POST /runs/<id>/commands` with `command`, which must succeed.
async fn command(daemon: &TestDaemon, run_id: &str, command: Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/commands", daemon.url()))
        .json(&command)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    assert!(
        status.is_success(),
        "{command}: {status} {}",
        resp.text().await.unwrap_or_default()
    );
}

/// The names `GET /runs/<id>` shows: `{name, nodes}` as `Host::run_names`
/// carries them, its name or else its Pipeline's.
async fn shown_names(daemon: &TestDaemon, run_id: &str) -> Value {
    let run = daemon.get_json(&format!("/runs/{run_id}")).await;
    let name = run["name"]
        .as_str()
        .filter(|name| !name.is_empty())
        .or(run["pipeline_name"].as_str())
        .unwrap()
        .to_string();
    let nodes: serde_json::Map<String, Value> = run["node_defs"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|def| Some((def["id"].as_str()?.to_string(), def.get("name")?.clone())))
        .filter(|(_, name)| name.is_string())
        .collect();
    json!({ "name": name, "nodes": nodes })
}

#[tokio::test]
async fn the_host_names_a_run_and_its_nodes_as_its_detail_does() {
    let root = tempfile::tempdir().unwrap();
    write_pipeline(root.path(), "solo", &solo_pipeline_yaml("solo", false)).unwrap();
    git_init(root.path()).unwrap();
    let daemon = daemon_over(root.path()).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": "solo",
            "input": "go",
            "name": "Démo vendredi",
            "target_repo": root.path().to_string_lossy(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let run_id = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();

    let names = view(&daemon, &run_id).await["names"].clone();
    assert_eq!(
        names,
        json!({
            "name": "Démo vendredi",
            "nodes": { "start": "Start", "worker": "Worker", "end": "End" },
        })
    );
    assert_eq!(names, shown_names(&daemon, &run_id).await);
    assert_eq!(view(&daemon, "no-such-run").await["names"], Value::Null);

    // A renaming is read at once; an empty name falls back to the Pipeline's.
    command(
        &daemon,
        &run_id,
        json!({ "kind": "rename_run", "name": "Démo lundi" }),
    )
    .await;
    assert_eq!(view(&daemon, &run_id).await["names"]["name"], "Démo lundi");
    command(
        &daemon,
        &run_id,
        json!({ "kind": "rename_run", "name": "" }),
    )
    .await;
    let names = view(&daemon, &run_id).await["names"].clone();
    assert_eq!(names["name"], "solo");
    assert_eq!(names, shown_names(&daemon, &run_id).await);
    command(
        &daemon,
        &run_id,
        json!({ "kind": "rename_run", "name": "Démo lundi" }),
    )
    .await;

    // A restart reads them again from the Résumés.
    drop(daemon);
    let daemon = daemon_over(root.path()).await;
    assert_eq!(
        view(&daemon, &run_id).await["names"],
        json!({
            "name": "Démo lundi",
            "nodes": { "start": "Start", "worker": "Worker", "end": "End" },
        })
    );

    // Archived (0.48): still named, though `GET /runs` no longer lists it,
    // and across a restart too.
    let named = json!({
        "name": "Démo lundi",
        "nodes": { "start": "Start", "worker": "Worker", "end": "End" },
    });
    command(&daemon, &run_id, json!({ "kind": "cleanup_run" })).await;
    crate::common::flow::wait_run(&daemon, &run_id, "archived", |run| {
        run["status"] == "archived"
    })
    .await;
    daemon.teardowns_settled().await;
    assert_eq!(view(&daemon, &run_id).await["names"], named);
    drop(daemon);
    let daemon = daemon_over(root.path()).await;
    assert_eq!(view(&daemon, &run_id).await["names"], named);
    assert_eq!(view(&daemon, "no-such-run").await["names"], Value::Null);
    // The command line of the test extension reads the same, without HTTP.
    assert_eq!(cli_names(&daemon, &run_id).await, named);
    assert_eq!(cli_names(&daemon, "no-such-run").await, Value::Null);

    // Forgotten: none either.
    let resp = reqwest::Client::new()
        .delete(format!("{}/runs/{run_id}", daemon.url()))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    assert_eq!(view(&daemon, &run_id).await["names"], Value::Null);
}

/// `pdo ext test names <run_id>`: the names `Host::run_names` answers.
async fn cli_names(daemon: &TestDaemon, run_id: &str) -> Value {
    use base64::Engine;
    let (status, out) = crate::common::flow::post_json(
        daemon,
        "/ext-cli/test",
        json!({ "args": ["names", run_id], "stdin": "" }),
    )
    .await;
    assert_eq!(status, 200, "{out}");
    let stdout = base64::engine::general_purpose::STANDARD
        .decode(out["stdout"].as_str().unwrap())
        .unwrap();
    serde_json::from_slice(&stdout).unwrap()
}

/// The branch checked out in `dir`.
fn checked_out(dir: &std::path::Path) -> String {
    let out = std::process::Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git rev-parse in {}", dir.display());
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[tokio::test]
async fn the_host_shows_a_run_its_worktree_until_it_is_archived() {
    let root = tempfile::tempdir().unwrap();
    write_pipeline(root.path(), "solo", &solo_pipeline_yaml("solo", false)).unwrap();
    git_init(root.path()).unwrap();
    let daemon = daemon_over(root.path()).await;
    let resp = reqwest::Client::new()
        .post(format!("{}/runs", daemon.url()))
        .json(&json!({
            "pipeline": "solo",
            "input": "go",
            "target_repo": root.path().to_string_lossy(),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 201);
    let run_id = resp.json::<Value>().await.unwrap()["run_id"]
        .as_str()
        .unwrap()
        .to_string();
    let path = root
        .path()
        .join(".pdo")
        .join("runs")
        .join(&run_id)
        .join("worktree");
    let branch = format!("pdo/run-{run_id}");
    let live = json!({
        "path": path.to_string_lossy(),
        "branch": branch,
        "present": true,
    });

    // A live Run: its worktree, on disk, its branch checked out.
    assert_eq!(view(&daemon, &run_id).await["worktree"], live);
    assert!(path.is_dir());
    assert_eq!(checked_out(&path), branch);
    assert_eq!(view(&daemon, "no-such-run").await["worktree"], Value::Null);

    // A restart reads it again from the Résumés.
    drop(daemon);
    let daemon = daemon_over(root.path()).await;
    assert_eq!(view(&daemon, &run_id).await["worktree"], live);

    // Archived: the worktree is deleted, the Run answers it absent.
    command(&daemon, &run_id, json!({ "kind": "cleanup_run" })).await;
    crate::common::flow::wait_run(&daemon, &run_id, "archived", |run| {
        run["status"] == "archived"
    })
    .await;
    daemon.teardowns_settled().await;
    assert_eq!(
        view(&daemon, &run_id).await["worktree"],
        json!({ "path": path.to_string_lossy(), "branch": branch, "present": false })
    );

    // Forgotten: nothing.
    let resp = reqwest::Client::new()
        .delete(format!("{}/runs/{run_id}", daemon.url()))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "{}", resp.status());
    assert_eq!(view(&daemon, &run_id).await["worktree"], Value::Null);
}

#[tokio::test]
async fn a_finished_run_not_archived_keeps_its_worktree_present() {
    let (ext, _control) = TestExtension::new(Refusal::Nothing);
    let daemon =
        TestDaemon::spawn_with_extensions(|repo| seed_solo(repo, &[("solo", false)]), ext.boxed())
            .await
            .unwrap();
    let run_id = completed_solo_run(&daemon, "solo").await;
    let worktree = view(&daemon, &run_id).await["worktree"].clone();
    assert_eq!(worktree["branch"], format!("pdo/run-{run_id}"));
    assert_eq!(worktree["present"], true, "{worktree}");
    let path = std::path::PathBuf::from(worktree["path"].as_str().unwrap());
    assert_eq!(path, crate::common::flow::worktree(&daemon, &run_id));
    assert_eq!(checked_out(&path), format!("pdo/run-{run_id}"));
}
