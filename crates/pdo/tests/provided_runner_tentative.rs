//! A Tentative never adopts the session of another (CORE-493, ADR-0050 §2),
//! on a Runner an extension provides: a Runner presumed lost (declared lost
//! while its process, its sessions and its clones live on) interrupts its
//! node, whose session keeps running there. The node relaunched on that same
//! Runner — Retry in a bounded loop (the same iteration), Relaunch without a
//! conversation (the same iteration, restarted, CORE-528), Restart — stops the earlier session before starting
//! its own, and its `pdo complete` is accepted. So does a node whose
//! conversation resumes after the loss of its Runner (« Relaunch node »,
//! ADR-0133): the resume is a new Tentative, and adopts no session.
//!
//! Each session writes, under the Runner's `$HOME`, the pid of its shell
//! (`<iter>.<attempt>.pid`), waits for its go (`go-<iter>.<attempt>`), then
//! writes its output and completes, saying how (`<iter>.<attempt>.complete`).

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::provided_runner::{
    create_run, events, fixture_of, run_state, runner_worktree, wait_for, wait_node, Fixture,
    AGENT_YAML,
};
use crate::provided_runner_resume_point::{holds_a_conversation, RUNNER_B};
use crate::test_extension::runners::RUNNER;

/// The session of each Tentative. Its `pdo complete` runs out of the session
/// (`setsid`): the daemon stops the session of a completed node as soon as it
/// applies the completion, before a shell of the session could say how
/// `pdo complete` ended; its words go to a file, its terminal closing with
/// the session. It ignores `SIGTERM` (and so does `pdo complete`, which
/// inherits it): a Run that ends with this completion has its Runner stop
/// what runs in its workspace (ADR-0136), and under load `pdo complete` may
/// not have returned yet; the `SIGKILL` ten seconds later still applies.
pub(crate) const TAIL: &str =
    "H=\"$HOME/tentatives\"; T=\"$PDO_NODE_ITER.$PDO_ATTEMPT\"; mkdir -p \"$H\"; \
     echo $$ > \"$H/$T.pid\"; \
     while [ ! -f \"$H/go-$T\" ]; do sleep 0.05; done; \
     mkdir -p .pdo/artifacts/w/iter-$PDO_NODE_ITER/out; \
     echo \"done by $T\" > .pdo/artifacts/w/iter-$PDO_NODE_ITER/out/output.md; \
     setsid sh -c 'trap \"\" TERM; pdo complete > \"$0.log\" 2>&1; echo \"complete=$?\" > \"$0\"' \"$H/$T.complete\"; \
     sleep 600";

/// `start → w → c`, `c → w` until the third lap: `w` and `c` a bounded loop.
const LOOP_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: w
    name: w
    type: agent
    outputs:
      - name: out
  - id: c
    name: c
    type: script
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: w, port: in }
  - source: { node: w, port: out }
    target: { node: c, port: in }
  - source: { node: c, port: out }
    target: { node: end, port: result }
    when: { iter: { gte: 3 } }
  - source: { node: c, port: out }
    target: { node: w, port: in }
    else: true
loops:
  - id: lap
    kind: bounded
    members: [c, w]
    max_iter: 3
"#;

/// `c` waits for ever: the loop never laps again during the test.
const STUCK_SCRIPT: &str = "#!/usr/bin/env bash\nsleep 600\n";

async fn fixture(yaml: &'static str) -> Fixture {
    let mut prompts = vec![("w", "do it".to_string())];
    if yaml == LOOP_YAML {
        prompts.push(("c", STUCK_SCRIPT.to_string()));
    }
    fixture_of(yaml, prompts, |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.completion_wait_ms = 1_500;
        // A relaunch after the loss goes back to the same Runner.
        setup.relaunch_to = Some(RUNNER.to_string());
    })
    .await
}

pub(crate) fn tentatives(f: &Fixture) -> PathBuf {
    f.daemon.repo_root().join("runner-home/tentatives")
}

/// The text `path` holds once written, polled without blocking: the daemon
/// under test runs on this test's runtime, and a blocking wait would freeze it.
pub(crate) async fn wait_file(path: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            if !text.trim().is_empty() {
                return text.trim().to_string();
            }
        }
        assert!(
            Instant::now() < deadline,
            "{} never written",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The pid Tentative `tentative` (`<iter>.<attempt>`) wrote.
pub(crate) async fn pid_of(f: &Fixture, tentative: &str) -> u32 {
    wait_file(&tentatives(f).join(format!("{tentative}.pid")))
        .await
        .parse()
        .unwrap()
}

/// Whether process `pid` runs (a zombie does not).
pub(crate) fn runs(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .ok()
        .and_then(|stat| {
            stat.rsplit_once(')')
                .map(|(_, rest)| !rest.trim_start().starts_with('Z'))
        })
        .unwrap_or(false)
}

pub(crate) async fn until_stopped(pid: u32, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while runs(pid) {
        assert!(Instant::now() < deadline, "{what} still runs (pid {pid})");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Declare the Runner lost while everything of it runs, until `w` is
/// interrupted for it.
pub(crate) async fn presume_lost(f: &Fixture, run_id: &str) {
    f.control.runners.presume_lost(RUNNER);
    let run = wait_for(
        &f.daemon,
        run_id,
        "w interrupted",
        Duration::from_secs(30),
        |r| r["nodes"]["w"]["status"] == "interrupted",
    )
    .await;
    assert!(
        run["nodes"]["w"]["failure_reason"]
            .as_str()
            .is_some_and(|r| r.starts_with("runner_lost: ")),
        "{run:#}"
    );
}

pub(crate) async fn post(f: &Fixture, path: &str, body: Value) -> Value {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", f.daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    assert!(status.is_success(), "{path}: {status}: {body}");
    body
}

/// Tentative `tentative` completes once let go: accepted (`pdo complete`
/// exits 0), and `w`'s iteration `iter` completes.
pub(crate) async fn completes(f: &Fixture, run_id: &str, tentative: &str, iter: i64) {
    std::fs::write(tentatives(f).join(format!("go-{tentative}")), "").unwrap();
    assert_eq!(
        wait_file(&tentatives(f).join(format!("{tentative}.complete"))).await,
        "complete=0"
    );
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let all = events(&f.daemon, run_id).await;
        let done = all.iter().any(|e| {
            e["kind"] == "node_completed" && e["node_id"] == "w" && e["iter"] == json!(iter)
        });
        if done {
            break;
        }
        let of_w: Vec<_> = all.iter().filter(|e| e["node_id"] == "w").collect();
        assert!(
            Instant::now() < deadline,
            "w iter {iter} never completed: {of_w:#?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The relaunch went back to the same Runner, the same process.
async fn on_the_same_runner(f: &Fixture, run_id: &str) {
    let run = run_state(&f.daemon, run_id).await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let requests = f.control.runners.requests();
    assert_eq!(
        requests
            .last()
            .and_then(|r| r.relaunch_of.clone())
            .map(|id| id.0),
        Some(RUNNER.to_string())
    );
}

#[tokio::test]
async fn a_retry_in_a_bounded_loop_after_a_presumed_loss_stops_the_earlier_session() {
    let f = fixture(LOOP_YAML).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    presume_lost(&f, &run_id).await;
    assert!(runs(first), "a presumed loss kills nothing");

    let body = post(&f, &format!("/runs/{run_id}/nodes/w/retry"), json!({})).await;
    assert_eq!(body["iter"], 1, "the same lap: {body}");

    let second = pid_of(&f, "1.2").await;
    until_stopped(first, "the session of Tentative 1").await;
    assert!(runs(second));
    on_the_same_runner(&f, &run_id).await;
    completes(&f, &run_id, "1.2", 1).await;
}

#[tokio::test]
async fn a_relaunch_without_a_conversation_after_a_presumed_loss_stops_the_orphan() {
    let f = fixture(AGENT_YAML).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    presume_lost(&f, &run_id).await;

    // CORE-528: the daemon holds none of its conversation, so the Relaunch
    // restarts the same iteration from its Point de reprise, and says why.
    let body = post(&f, &format!("/runs/{run_id}/nodes/w/retry"), json!({})).await;
    assert_eq!(body["iter"], 1, "{body}");
    assert_eq!(body["mechanism"], "restart_with_artifacts", "{body}");
    assert_eq!(
        body["reason"],
        pdo_run::domain::recovery::CONVERSATION_ABSENT_FROM_DAEMON,
        "{body}"
    );
    // The restart it falls back to is still the gesture's own: its events
    // name who relaunched.
    let restart = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .rfind(|e| e["kind"] == "command_issued" && e["payload"]["command"] == "restart_node")
        .expect("the fallback's restart_node");
    assert!(restart["payload"]["actor"].is_object(), "{restart:#}");

    let second = pid_of(&f, "1.2").await;
    until_stopped(first, "the session of Tentative 1").await;
    assert!(runs(second));
    on_the_same_runner(&f, &run_id).await;
    completes(&f, &run_id, "1.2", 1).await;
}

/// The attempt the last `NodeStarted` of `w` recorded.
async fn recorded_attempt(f: &Fixture, run_id: &str) -> Value {
    events(&f.daemon, run_id)
        .await
        .into_iter()
        .rfind(|e| e["kind"] == "node_started" && e["node_id"] == "w")
        .map(|e| e["payload"]["attempt"].clone())
        .unwrap_or(Value::Null)
}

/// « Relaunch node » of a node whose conversation the daemon holds resumes
/// it (ADR-0133): on the same Runner, presumed lost, as attempt 2 — the
/// session of attempt 1, still alive there, is stopped, never adopted.
#[tokio::test]
async fn a_retry_resuming_the_conversation_after_a_presumed_loss_is_a_new_tentative() {
    let f = fixture(AGENT_YAML).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    holds_a_conversation(&f, &run_id, &clone).await;
    presume_lost(&f, &run_id).await;

    let body = post(&f, &format!("/runs/{run_id}/nodes/w/retry"), json!({})).await;
    assert_eq!(body["mechanism"], "reattach", "{body}");
    assert_eq!(body["iter"], 1, "{body}");

    let second = pid_of(&f, "1.2").await;
    until_stopped(first, "the session of Tentative 1").await;
    assert!(runs(second));
    assert_eq!(recorded_attempt(&f, &run_id).await, json!(2));
    on_the_same_runner(&f, &run_id).await;
    completes(&f, &run_id, "1.2", 1).await;
}

/// The Relaunch a provider asks after proving the loss of its Runner (its
/// process gone, ADR-0133) resumes the node as a new Tentative on the
/// Runner started again, which adopts nothing of the earlier one.
#[tokio::test]
async fn a_relaunch_after_a_proven_loss_resumes_the_node_as_a_new_tentative() {
    let f = fixture(AGENT_YAML).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    holds_a_conversation(&f, &run_id, &clone).await;
    f.control.runners.kill(RUNNER);
    wait_node(&f.daemon, &run_id, "w", "interrupted").await;

    let mechanism = f.control.runners.relaunch(&run_id, "w").await.unwrap();
    assert_eq!(mechanism, pdo_extension_api::RelaunchMechanism::Resumed);

    let second = pid_of(&f, "1.2").await;
    until_stopped(first, "the session of Tentative 1").await;
    assert!(runs(second));
    assert_eq!(recorded_attempt(&f, &run_id).await, json!(2));
    on_the_same_runner(&f, &run_id).await;
    completes(&f, &run_id, "1.2", 1).await;
}

/// A Runner killed with its machine, the Relaunch going to another Runner:
/// nobody starts the lost one again, and its machine takes the session of
/// the lost Tentative with it; the next one runs on the other Runner.
#[tokio::test]
async fn a_relaunch_elsewhere_after_a_proven_loss_leaves_no_session_on_the_lost_runner() {
    let f = fixture_of(AGENT_YAML, vec![("w", "do it".to_string())], |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
        setup.completion_wait_ms = 1_500;
        setup.relaunch_to = Some(RUNNER_B.to_string());
        setup.exit_stops_its_sessions = true;
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    f.control.runners.kill(RUNNER);
    wait_node(&f.daemon, &run_id, "w", "interrupted").await;
    until_stopped(first, "the session of Tentative 1 on the lost Runner").await;

    // Its conversation gone with the machine: the same iteration starts
    // again from its Point de reprise (CORE-528).
    let mechanism = f.control.runners.relaunch(&run_id, "w").await.unwrap();
    assert_eq!(mechanism, pdo_extension_api::RelaunchMechanism::Restarted);
    // Asked by the provider, not by a person: the new Affectation is still
    // asked as the Run's creator (CORE-528).
    let asked = f.control.runners.requests();
    let relaunch = asked
        .iter()
        .rfind(|r| r.relaunch_of.is_some())
        .expect("the relaunch's Affectation");
    assert!(relaunch.actor.is_some(), "{relaunch:?}");
    assert_eq!(relaunch.actor, asked[0].actor);
    let second = pid_of(&f, "1.2").await;
    assert!(runs(second));
    assert_eq!(run_state(&f.daemon, &run_id).await["runner"], RUNNER_B);
    completes(&f, &run_id, "1.2", 1).await;
}

/// Restart replaces the live iteration and stops its session itself once the
/// Runner is linked again; the launch's guard is its backstop.
#[tokio::test]
async fn a_restart_during_a_presumed_loss_stops_the_earlier_session_on_the_same_runner() {
    let f = fixture(AGENT_YAML).await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let first = pid_of(&f, "1.1").await;
    presume_lost(&f, &run_id).await;

    post(
        &f,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "restart_node", "node_id": "w", "iter": 1 }),
    )
    .await;

    let second = pid_of(&f, "1.2").await;
    until_stopped(first, "the session of Tentative 1").await;
    assert!(runs(second));
    on_the_same_runner(&f, &run_id).await;
    completes(&f, &run_id, "1.2", 1).await;
}

/// `start → planner → item → end`, `item` a collection over two topics.
const COLLECTION_YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - { id: start, name: Start, type: start, outputs: [{ name: user_prompt }] }
  - { id: planner, name: planner, type: script, outputs: [{ name: plan }] }
  - { id: item, name: item, type: script, outputs: [{ name: note }] }
  - { id: end, name: End, type: end, inputs: [{ name: result }] }
edges:
  - source: { node: start, port: user_prompt }
    target: { node: planner, port: task }
  - source: { node: planner, port: plan }
    target: { node: item, port: plan }
  - source: { node: item, port: note }
    target: { node: end, port: result }
loops:
  - { id: topics_fanout, kind: collection, over: topics, members: [item] }
"#;

const PLANNER: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    printf -- '---\\ntopics: [alpha, beta]\\n---\\nplan\\n' > \"$PDO_OUTPUT_PLAN\"\n";
/// Slow enough that the two laps run side by side, each completing while the
/// other was launched after it or still runs.
const ITEM: &str = "#!/usr/bin/env bash\nset -euo pipefail\nsleep 2\n\
    printf 'note %s\\n' \"$PDO_ITEM\" > \"$PDO_OUTPUT_NOTE\"\n";

/// The laps of a collection on a provided Runner each complete their own
/// iteration, never the lap launched last (CORE-501), and the Run ends.
#[tokio::test]
async fn each_lap_of_a_collection_on_a_provided_runner_completes_its_own_iteration() {
    let f = fixture_of(
        COLLECTION_YAML,
        vec![("planner", PLANNER.to_string()), ("item", ITEM.to_string())],
        |_| {},
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    let completed: Vec<Value> = events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "node_completed" && e["node_id"] == "item")
        .map(|e| e["iter"].clone())
        .collect();
    assert!(
        completed.contains(&json!(1)) && completed.contains(&json!(2)),
        "both laps completed: {completed:?}"
    );
}

/// Each lap says its pid, then works for ever.
const ENDLESS_ITEM: &str = "#!/usr/bin/env bash\nset -euo pipefail\n\
    H=\"$HOME/tentatives\"; mkdir -p \"$H\"\n\
    echo $$ > \"$H/$PDO_NODE_ITER.$PDO_ATTEMPT.pid\"\nsleep 600\n";

/// The status of each lap of `item`, in order.
fn laps(run: &Value) -> Vec<&str> {
    let laps = run["nodes"]["item"]["iterations"].as_array();
    laps.into_iter()
        .flatten()
        .filter_map(|lap| lap["status"].as_str())
        .collect()
}

/// [`COLLECTION_YAML`], each item an agent: a script killed fails its node
/// itself, an agent's death is told by its Runner.
fn agents_yaml() -> &'static str {
    let item = "id: item, name: item, type: ";
    let yaml = COLLECTION_YAML.replace(&format!("{item}script"), &format!("{item}agent"));
    assert_ne!(yaml, COLLECTION_YAML);
    yaml.leak()
}

/// A collection of two agents at work on the Runner, and the pid of each.
async fn two_items_at_work() -> (Fixture, String, [u32; 2]) {
    let prompts = vec![
        ("planner", PLANNER.to_string()),
        ("item", "do it".to_string()),
    ];
    let f = fixture_of(agents_yaml(), prompts, |setup| {
        setup.tmux_cmd = Some(TAIL.to_string());
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    let pids = [pid_of(&f, "1.1").await, pid_of(&f, "2.1").await];
    (f, run_id, pids)
}

/// The Runner tells the death of any item, not of the last one alone: its
/// lap is interrupted before the liveness sweep would see it.
#[tokio::test]
async fn the_death_of_an_item_told_by_the_runner_interrupts_its_own_lap() {
    let (f, run_id, [first, second]) = two_items_at_work().await;
    let killed = std::process::Command::new("kill")
        .args(["-9", &first.to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let run = wait_for(
        &f.daemon,
        &run_id,
        "item 1 interrupted",
        Duration::from_secs(25),
        |r| laps(r) == ["interrupted", "running"],
    )
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["awaiting_reason_code"], "session_died", "{run:#}");
    let told = events(&f.daemon, &run_id).await;
    let death = told.iter().find(|e| e["kind"] == "node_interrupted");
    let death = death.expect("item 1's death");
    assert_eq!(death["payload"]["source"], "runner", "{death:#}");
    assert!(runs(second), "item 2 works on");
}

/// The loss of the Runner takes every item with it.
#[tokio::test]
async fn a_lost_runner_interrupts_every_item_at_work() {
    let (f, run_id, _) = two_items_at_work().await;
    f.control.runners.presume_lost(RUNNER);
    let run = wait_for(
        &f.daemon,
        &run_id,
        "both items interrupted",
        Duration::from_secs(25),
        |r| laps(r) == ["interrupted", "interrupted"],
    )
    .await;
    assert_eq!(run["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["awaiting_reason_code"], "runner_lost", "{run:#}");
}

/// The Retry of a node stops what works after it: no session it resets is
/// left on the Runner, in the tree the node starts again in. `planner` never
/// ends its second run: no new lap of `item` replaces the earlier ones.
#[tokio::test]
async fn a_retry_stops_the_sessions_of_the_nodes_after_it_on_the_runner() {
    let planner = PLANNER.replace(
        "pipefail\n",
        "pipefail\nif [ \"$PDO_NODE_ITER\" -ge 2 ]; then sleep 600; fi\n",
    );
    let f = fixture_of(
        COLLECTION_YAML,
        vec![("planner", planner), ("item", ENDLESS_ITEM.to_string())],
        |_| {},
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    let laps = [pid_of(&f, "1.1").await, pid_of(&f, "2.1").await];
    assert!(laps.iter().all(|pid| runs(*pid)), "both laps at work");

    post(
        &f,
        &format!("/runs/{run_id}/nodes/planner/retry"),
        json!({}),
    )
    .await;

    for (lap, pid) in laps.into_iter().enumerate() {
        until_stopped(pid, &format!("lap {} of item", lap + 1)).await;
    }
}
