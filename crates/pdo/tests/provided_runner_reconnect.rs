//! A Runner presumed lost that comes back (CORE-502, ADR-0050 §2): its
//! provider declared it lost while its process, its sessions and its clones
//! lived on. When the core reaches it again (a place freed: a Runner that
//! links again brings its places), it declares the sessions still alive
//! there. The node its loss interrupted runs on, on the same Tentative,
//! without a gesture and without a relaunch; the session of a Tentative
//! relaunched elsewhere meanwhile is stopped; a Runner that declares nothing
//! changes nothing. The background work of a session that lived on did too:
//! its return is no resume (CORE-740).

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::provided_runner::{
    create_run, events, fixture_of, run_state, runner_worktree, wait_node, Fixture, AGENT_YAML,
};
use crate::provided_runner_background_work::{append, mirrored, open_in, runner_transcript};
use crate::provided_runner_resume_point::until;
use crate::provided_runner_tentative::{
    completes, pid_of, post, presume_lost, runs, until_stopped, TAIL,
};
use crate::test_extension::runners::{RunnerSetup, RUNNER};

/// A second Runner of the test extension, where a relaunch may go.
const RUNNER_B: &str = "test-runner-b";

async fn fixture(tweak: impl FnOnce(&mut RunnerSetup)) -> Fixture {
    fixture_of(AGENT_YAML, vec![("w", "do it".to_string())], |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.completion_wait_ms = 1_500;
        tweak(setup);
    })
    .await
}

/// Stats › Performance over every Run, computed afresh.
const PERFORMANCE: &str =
    "/stats/performance?from=1970-01-01T00:00:00Z&to=2100-01-01T00:00:00Z&refresh=true";

/// The attempts `w`'s `NodeStarted` recorded, in order.
async fn attempts_of_w(f: &Fixture, run_id: &str) -> Vec<Value> {
    events(&f.daemon, run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "node_started" && e["node_id"] == "w")
        .map(|e| e["payload"]["attempt"].clone())
        .collect()
}

/// Until the provider linked the Runner presumed lost again: the core
/// reached it.
async fn reached_again(f: &Fixture) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while f.control.runners.is_presumed_lost(RUNNER) {
        assert!(Instant::now() < deadline, "the core never reached it again");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Until `w`, interrupted by the loss of its Runner, runs again.
async fn until_back(f: &Fixture, run_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let log = events(&f.daemon, run_id).await;
        let interrupted = log.iter().position(|e| {
            e["kind"] == "node_interrupted"
                && e["node_id"] == "w"
                && e["payload"]["reason_code"] == "runner_lost"
        });
        let back = interrupted.is_some_and(|at| {
            log[at..]
                .iter()
                .any(|e| e["kind"] == "node_started" && e["node_id"] == "w")
        });
        if back && run_state(&f.daemon, run_id).await["nodes"]["w"]["status"] == "running" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "w never ran again: {:#}",
            run_state(&f.daemon, run_id).await
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test]
async fn a_runner_presumed_lost_that_links_again_gets_its_node_back_on_the_same_tentative() {
    let f = fixture(|setup| setup.relink_signals = true).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    // A wait declared, then lifted, before the loss.
    let wait_user = format!("/runs/{run_id}/nodes/w/wait-user");
    post(&f, &wait_user, json!({ "message": "which one?" })).await;
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    post(&f, &format!("{wait_user}/lift"), json!({})).await;
    let before = run_state(&f.daemon, &run_id).await["nodes"]["w"].clone();
    let started_at = before["started_at"].clone();
    let waited_ms = before["iterations"][0]["waited_ms"].as_i64().unwrap();
    assert!(waited_ms >= 1_000, "{before:#}");

    // Lost, then linked again at once: the provider signals it.
    assert!(f.control.runners.presume_lost(RUNNER));
    until_back(&f, &run_id).await;

    // The same Tentative, its session never stopped, nothing relaunched.
    assert!(runs(first), "the session of Tentative 1 lives on");
    assert_eq!(attempts_of_w(&f, &run_id).await, vec![json!(1), json!(1)]);
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    // Its clock runs on from its first start.
    assert_eq!(run["nodes"]["w"]["started_at"], started_at, "{run:#}");
    assert_eq!(
        run["nodes"]["w"]["iterations"][0]["started_at"], started_at,
        "{run:#}"
    );
    assert_eq!(
        run["nodes"]["w"]["iterations"][0]["waited_ms"], waited_ms,
        "{run:#}"
    );
    // It completes as if nothing happened.
    completes(&f, &run_id, "1.1", 1).await;

    // Performance measures it as the state of the Run does.
    let run = run_state(&f.daemon, &run_id).await;
    let iteration = &run["nodes"]["w"]["iterations"][0];
    assert_eq!(iteration["waited_ms"], waited_ms, "{run:#}");
    let at = |key: &str| {
        chrono::DateTime::parse_from_rfc3339(iteration[key].as_str().unwrap())
            .unwrap()
            .timestamp_millis()
    };
    let performance = f.daemon.get_json(PERFORMANCE).await;
    let row = &performance["by_pipeline"][0]["nodes"][0];
    assert_eq!(row["id"], "w", "{performance:#}");
    let median = |metric: &str| row["harnesses"][0][metric]["stats"]["median"].as_f64();
    let total = at("completed_at") - at("started_at");
    assert_eq!(median("duration"), Some(total as f64), "{row:#}");
    assert_eq!(median("wait_duration"), Some(waited_ms as f64), "{row:#}");
}

#[tokio::test]
async fn a_runner_back_after_its_node_was_relaunched_on_another_has_its_session_stopped() {
    let f = fixture(|setup| setup.relaunch_to = Some(RUNNER_B.to_string())).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    presume_lost(&f, &run_id).await;

    // During the loss, Relaunch restarts the node on B: no conversation in
    // the daemon's mirror, the same iteration as a new Tentative (CORE-528).
    let body = post(&f, &format!("/runs/{run_id}/nodes/w/retry"), json!({})).await;
    assert_eq!(body["iter"], 1, "{body}");
    let second = pid_of(&f, "1.2").await;
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    assert!(runs(first), "A lives on, its session with it");

    // A comes back: its session of the earlier Tentative is stopped there.
    f.control.runners.place_freed();
    reached_again(&f).await;
    until_stopped(first, "the session of Tentative 1 on A").await;
    assert!(runs(second), "the node runs on, on B");
    assert_eq!(
        run_state(&f.daemon, &run_id).await["nodes"]["w"]["status"],
        "running"
    );
    completes(&f, &run_id, "1.2", 1).await;
}

#[tokio::test]
async fn a_runner_that_declares_nothing_when_it_comes_back_changes_nothing() {
    let f = fixture(|setup| setup.declares_nothing = true).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    presume_lost(&f, &run_id).await;

    f.control.runners.place_freed();
    reached_again(&f).await;
    tokio::time::sleep(Duration::from_secs(2)).await;

    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "interrupted", "{run:#}");
    assert!(runs(first), "nothing stopped");
    assert_eq!(attempts_of_w(&f, &run_id).await, vec![json!(1)]);
}

/// A background command launched, then a turn that ended on a text.
const LAUNCHED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/bash_launched.jsonl");
const TURN_ENDED: &str =
    include_str!("../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");

#[tokio::test]
async fn the_background_work_of_a_session_that_lived_on_is_still_open() {
    let f = fixture(|setup| setup.relink_signals = true).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let transcript = runner_transcript(&f, &run_id, &clone).await;
    append(&transcript, &format!("{LAUNCHED}{TURN_ENDED}"));
    let mirror = mirrored(&f, &run_id).await;
    until(
        "the open work in the mirror",
        Duration::from_secs(20),
        || open_in(&mirror),
    )
    .await;

    assert!(f.control.runners.presume_lost(RUNNER));
    until_back(&f, &run_id).await;
    assert!(runs(first), "the session lives on, its work with it");

    // Its turn end completes nothing: the work would die with the session.
    let resp = reqwest::Client::new()
        .post(format!("{}/runs/{run_id}/nodes/w/done", f.daemon.url()))
        .json(&json!({ "iter": 1, "auto": true }))
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "background_work_open", "{body}");
}
