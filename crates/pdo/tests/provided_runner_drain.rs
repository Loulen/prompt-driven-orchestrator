//! The Drain of a Runner an extension provides (ADR-0133), at the
//! runner-contract seam, the test extension as the provider:
//!
//! - on its stop signal (`SIGTERM`), `pdo runner` announces its Drain: a Run
//!   waiting for a person is set aside at once, a node at work past the
//!   delay is cut, set aside and resumed at once on another Runner, told its
//!   last command may have been cut; the provider hears it drains, then that
//!   it is drained; the Runner stops once drained;
//! - a node that ends its work during the Drain: its Run moves between two
//!   nodes, its next node launches on another Runner from that work;
//! - asked by its provider (`Host::drain_runner`), a node that ends its turn
//!   within the delay is set aside, not cut, and the Runner stays up;
//! - a `pdo runner` that starts stops the sessions a previous process left
//!   on its root, and declares how many at its link's opening;
//! - `Host::relaunch_node` relaunches a node lost with its Runner, its
//!   conversation resumed elsewhere, and refuses a node that is not
//!   interrupted;
//! - a Runner drained on its stop signal that comes back as a new process
//!   (a new Instance), never declared lost, takes Runs again by itself: a
//!   Run set aside resumes there on its answer, a new Run goes there, its
//!   provider told the Drain is lifted;
//! - while a Runner drains, a Run its provider gives it is not asked again
//!   in a tight loop.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use pdo::extension_api::{DrainCause, RelaunchMechanism, RELAUNCH_NOT_INTERRUPTED};

use crate::provided_runner::{
    create_run, fixture_of, run_state, runner_worktree, wait_for, wait_node, worktree, Fixture,
};
use crate::provided_runner_resume_point::{
    asks_with_its_resume_point, completes, holds_a_conversation, lose_the_runner, on_two_runners,
    post, until, RUNNER_B,
};
use crate::test_extension::runners::RUNNER;

/// Two Runners, a Reprise going to [`RUNNER_B`], a Drain giving a node at
/// work `turn_ms` to end its turn on a stop signal.
fn drains_to_b(setup: &mut crate::test_extension::runners::RunnerSetup, turn_ms: u64) {
    on_two_runners(setup);
    setup.resume_to = Some(RUNNER_B.to_string());
    setup.args.extend([
        "--drain-turn-ms".to_string(),
        turn_ms.to_string(),
        "--drain-grace-ms".to_string(),
        "60000".to_string(),
    ]);
}

async fn fixture(turn_ms: u64) -> Fixture {
    crate::provided_runner::agent_fixture_with(|setup| drains_to_b(setup, turn_ms)).await
}

/// `start → w → x → end`, both agents.
const TWO_AGENTS_YAML: &str = r#"name: two-on-runner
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
  - id: x
    name: x
    type: agent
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
    target: { node: x, port: in }
  - source: { node: x, port: out }
    target: { node: end, port: result }
"#;

/// `w` leaves its work untracked and completes once the test says so
/// (`FINISH`); `x` writes what it finds of that work, and completes.
const W_THEN_X: &str = "O=.pdo/artifacts/$PDO_NODE_ID/iter-1/out; mkdir -p $O; \
     case $PDO_NODE_ID in \
     w) echo 'work of w' > w.txt; while [ ! -f FINISH ]; do sleep 0.05; done; \
        echo done > $O/output.md;; \
     x) printf 'x found %s\\n' \"$(cat w.txt)\" > $O/output.md;; \
     esac; pdo complete; sleep 600";

/// `w` at work on [`RUNNER`], its conversation in the daemon's mirror. Its
/// clone there.
async fn at_work(f: &Fixture, run_id: &str) -> PathBuf {
    wait_node(&f.daemon, run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, run_id).await;
    until("w at work", Duration::from_secs(20), || {
        clone.join("untracked.txt").is_file()
    })
    .await;
    holds_a_conversation(f, run_id, &clone).await;
    clone
}

/// What the resumed session of `w` read first, in its clone.
async fn first_message(f: &Fixture, run_id: &str) -> String {
    let clone = runner_worktree(&f.daemon, run_id).await;
    std::fs::read_to_string(clone.join(".pdo/prompts/w-iter-1.resume.md")).unwrap()
}

#[tokio::test]
async fn on_its_stop_signal_a_runner_is_drained_its_node_at_work_resumed_elsewhere_then_it_stops() {
    let f = fixture(3_000).await;
    let waiting = create_run(&f.daemon).await;
    let clone = at_work(&f, &waiting).await;
    asks_with_its_resume_point(&f, &waiting, &clone).await;
    let working = create_run(&f.daemon).await;
    at_work(&f, &working).await;

    f.control.runners.terminate(RUNNER);

    // The Run that waits for a person is set aside, its node still waiting.
    let run = wait_for(
        &f.daemon,
        &waiting,
        "the waiting Run set aside",
        Duration::from_secs(30),
        |r| r["set_aside"]["phase"] == "set_aside",
    )
    .await;
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["nodes"]["w"]["set_aside"], true, "{run:#}");
    // The node at work, cut at the deadline, resumes at once on B.
    let run = wait_for(
        &f.daemon,
        &working,
        "the Run at work resumed on B",
        Duration::from_secs(60),
        |r| r["last_resume"].is_object() && r["set_aside"].is_null(),
    )
    .await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let first = first_message(&f, &working).await;
    assert!(first.contains("last command may have been cut"), "{first}");
    assert!(first.contains(&format!("Runner `{RUNNER_B}`")), "{first}");
    assert_eq!(
        completes(&f, &working).await,
        "resumed with work in progress\n"
    );

    // The provider heard it drain, then drained; the Runner stopped.
    let drains = f.control.runners.drains();
    assert_eq!(drains.len(), 1, "{drains:?}");
    assert_eq!(drains[0].0.as_str(), RUNNER);
    assert_eq!(drains[0].1.cause, DrainCause::Signal);
    until(
        "the provider told it is drained",
        Duration::from_secs(30),
        || !f.control.runners.drained().is_empty(),
    )
    .await;
    let (_, report) = f.control.runners.drained().remove(0);
    assert_eq!(report.set_aside, vec![waiting.clone()], "{report:?}");
    assert_eq!(report.cut, vec![working.clone()], "{report:?}");
    assert!(report.drained(), "{report:?}");
    until("the Runner stopped", Duration::from_secs(30), || {
        !f.control.runners.running(RUNNER)
    })
    .await;
    // The Run set aside still resumes on an answer, elsewhere.
    let run = run_state(&f.daemon, &waiting).await;
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
}

#[tokio::test]
async fn a_node_that_ends_its_work_during_a_drain_has_its_next_node_launched_elsewhere() {
    let prompts = vec![("w", "do it".to_string()), ("x", "then this".to_string())];
    let f = fixture_of(TWO_AGENTS_YAML, prompts, |setup| {
        drains_to_b(setup, 30_000);
        setup.tmux_cmd = Some(W_THEN_X.to_string());
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    until("w at work", Duration::from_secs(20), || {
        clone.join("w.txt").is_file()
    })
    .await;

    f.control.runners.terminate(RUNNER);
    tokio::time::sleep(Duration::from_secs(1)).await;
    // `w` ends its work within the delay: `x` does not launch on the Runner
    // that drains, but on B, from `w`'s work.
    std::fs::write(clone.join("FINISH"), "").unwrap();
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(90),
        |r| r["status"] == "completed" || r["status"] == "failed",
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let x = std::fs::read_to_string(
        worktree(&f.daemon, &run_id).join(".pdo/artifacts/x/iter-1/out/output.md"),
    )
    .unwrap();
    assert_eq!(x, "x found work of w\n");

    until(
        "the provider told it is drained",
        Duration::from_secs(30),
        || !f.control.runners.drained().is_empty(),
    )
    .await;
    let (_, report) = f.control.runners.drained().remove(0);
    assert_eq!(report.moved, vec![run_id.clone()], "{report:?}");
    assert!(report.drained(), "{report:?}");
}

#[tokio::test]
async fn asked_by_its_provider_a_node_that_ends_its_turn_in_time_is_set_aside_not_cut() {
    let f = fixture(60_000).await;
    let run_id = create_run(&f.daemon).await;
    let clone = at_work(&f, &run_id).await;

    let runners = f.control.runners.clone();
    let drain = tokio::spawn(async move { runners.drain(RUNNER, Duration::from_secs(30)).await });
    tokio::time::sleep(Duration::from_secs(1)).await;
    // It ends its turn within the delay: it waits for a person.
    std::fs::write(clone.join("ASK"), "").unwrap();
    let report = tokio::time::timeout(Duration::from_secs(60), drain)
        .await
        .expect("drained in time")
        .unwrap()
        .unwrap();
    assert_eq!(report.set_aside, vec![run_id.clone()], "{report:?}");
    assert!(report.cut.is_empty(), "{report:?}");
    let run = run_state(&f.daemon, &run_id).await;
    assert_eq!(run["nodes"]["w"]["status"], "awaiting_user", "{run:#}");
    assert_eq!(run["nodes"]["w"]["set_aside"], true, "{run:#}");
    assert!(run["set_aside"]["cut"].is_null(), "{run:#}");
    assert_eq!(f.control.runners.drains()[0].1.cause, DrainCause::Asked);
    // Asked, the Runner stays up.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(f.control.runners.running(RUNNER));
}

/// A tmux on `socket`, under `tmux_tmpdir` (the Runners' `$TMUX_TMPDIR`),
/// or the user's own with `None`.
fn tmux(tmux_tmpdir: Option<&Path>, socket: &str) -> Command {
    let mut tmux = Command::new("tmux");
    if let Some(dir) = tmux_tmpdir {
        std::fs::create_dir_all(dir).unwrap();
        tmux.env("TMUX_TMPDIR", dir);
    }
    tmux.env_remove("TMUX").args(["-L", socket]);
    tmux
}

/// The tmux servers a test started, stopped when it ends, failed or not.
struct KillServers(Vec<(Option<PathBuf>, String)>);

impl Drop for KillServers {
    fn drop(&mut self) {
        for (tmux_tmpdir, socket) in &self.0 {
            let _ = tmux(tmux_tmpdir.as_deref(), socket)
                .arg("kill-server")
                .status();
        }
    }
}

/// The tmux sessions of `socket`.
fn sessions_of(tmux_tmpdir: Option<&Path>, socket: &str) -> String {
    let out = tmux(tmux_tmpdir, socket)
        .args(["list-sessions", "-F", "#{session_name}"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// A session a previous `pdo runner` left on `root`, on its own socket.
fn orphan_on(root: &Path, tmux_tmpdir: Option<&Path>, socket: &str) {
    std::fs::create_dir_all(root.join("run-old")).unwrap();
    let started = tmux(tmux_tmpdir, socket)
        .args(["new-session", "-d", "-s", "orphan", "-c"])
        .arg(root.join("run-old"))
        .arg("sleep 600")
        .status()
        .unwrap();
    assert!(started.success());
}

#[tokio::test]
async fn a_runner_that_starts_stops_the_sessions_a_previous_process_left_and_declares_them() {
    let f = fixture(3_000).await;
    let root = f.daemon.repo_root().join("runner-root").join(RUNNER);
    let tmux_tmpdir = f.control.runners.tmux_tmpdir().unwrap();
    let runners = Some(tmux_tmpdir.as_path());
    let socket = format!("pdo-orphan-{}", std::process::id());
    orphan_on(&root, runners, &socket);
    assert!(sessions_of(runners, &socket).contains("orphan"));
    // The user's own tmux servers (a live Runner's, a daemon's) are not the
    // test Runners': a session there, even under the root, is left alone.
    let users = format!("pdo-users-{}", std::process::id());
    orphan_on(&root, None, &users);
    // Stopped even when an assertion fails first.
    let _servers = KillServers(vec![
        (Some(tmux_tmpdir.clone()), socket.clone()),
        (None, users.clone()),
    ]);

    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(f.control.runners.declared_inherited(RUNNER), Some(1));
    assert!(!sessions_of(runners, &socket).contains("orphan"), "stopped");
    assert!(sessions_of(None, &users).contains("orphan"), "left alone");

    // B, on a fresh root, declares it found none.
    f.control.runners.kill(RUNNER);
    wait_for(
        &f.daemon,
        &run_id,
        "w interrupted",
        Duration::from_secs(30),
        |r| r["nodes"]["w"]["status"] == "interrupted",
    )
    .await;
    f.control.runners.relaunch(&run_id, "w").await.unwrap();
    wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(f.control.runners.declared_inherited(RUNNER_B), Some(0));
}

#[tokio::test]
async fn a_provider_relaunches_a_node_lost_with_its_runner_its_conversation_resumed_elsewhere() {
    let f = fixture(3_000).await;
    let run_id = create_run(&f.daemon).await;
    let clone = at_work(&f, &run_id).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;

    // Not interrupted: nothing to relaunch.
    let refusal = f.control.runners.relaunch(&run_id, "w").await.unwrap_err();
    assert_eq!(refusal.code, RELAUNCH_NOT_INTERRUPTED, "{refusal}");

    lose_the_runner(&f, &run_id, &clone).await;
    let mechanism = f.control.runners.relaunch(&run_id, "w").await.unwrap();
    assert_eq!(mechanism, RelaunchMechanism::Resumed);
    let run = wait_node(&f.daemon, &run_id, "w", "running").await;
    assert_eq!(run["runner"], RUNNER_B, "{run:#}");
    let reasons: Vec<String> = crate::provided_runner::events(&f.daemon, &run_id)
        .await
        .into_iter()
        .filter(|e| e["kind"] == "node_relaunch_asked")
        .filter_map(|e| e["payload"]["reason"].as_str().map(String::from))
        .collect();
    assert_eq!(
        reasons,
        vec!["its Runner restarted and stopped the previous sessions"]
    );
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
}

#[tokio::test]
async fn a_runner_back_as_a_new_process_after_its_stop_signal_takes_runs_again() {
    // The Reprise goes to the Runner the Run left; its provider never
    // declares a drained Runner lost.
    let f = crate::provided_runner::agent_fixture_with(|setup| {
        on_two_runners(setup);
        setup.drained_exit_is_no_loss = true;
    })
    .await;
    let run_id = create_run(&f.daemon).await;
    let clone = at_work(&f, &run_id).await;
    asks_with_its_resume_point(&f, &run_id, &clone).await;

    f.control.runners.terminate(RUNNER);
    wait_for(
        &f.daemon,
        &run_id,
        "the Run set aside",
        Duration::from_secs(30),
        |r| r["set_aside"]["phase"] == "set_aside",
    )
    .await;
    until("the Runner stopped", Duration::from_secs(30), || {
        !f.control.runners.running(RUNNER)
    })
    .await;
    // Its machine is down: nothing links.
    f.control.runners.hold(RUNNER, true);

    // The answer asks for the Runner the Run left: it waits for it.
    post(
        &f.daemon,
        &format!("/runs/{run_id}/nodes/w/reply"),
        serde_json::json!({ "text": "blue" }),
    )
    .await;
    wait_for(
        &f.daemon,
        &run_id,
        "the Reprise waiting",
        Duration::from_secs(30),
        |r| r["set_aside"]["phase"] == "waiting",
    )
    .await;
    // So does a new Run, behind it.
    let next = create_run(&f.daemon).await;
    wait_for(
        &f.daemon,
        &next,
        "the new Run waiting",
        Duration::from_secs(30),
        |r| r["status"] == "waiting_for_runner",
    )
    .await;
    // Asked to link only when its provider names it (once per walk, for the
    // Reprise first in line), never on its own.
    let asked = settled_links(&f, RUNNER).await;
    for _ in 0..5 {
        f.control.runners.place_freed();
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    // A walk runs after its signal, queued behind the others and put off by
    // the Drain's pause: count once the last one has asked.
    let walked = settled_links(&f, RUNNER).await - asked;
    assert!(walked <= 5, "{walked} links asked over 5 walks");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        f.control.runners.links_asked(RUNNER),
        asked + walked,
        "no link asked without a walk"
    );
    assert!(!f.control.runners.running(RUNNER));
    assert!(f.control.runners.lifted().is_empty());

    // The Runner comes back as a new process, its provider signals it.
    f.control.runners.hold(RUNNER, false);
    f.control.runners.place_freed();
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Reprise done",
        Duration::from_secs(60),
        |r| r["last_resume"].is_object() && r["set_aside"].is_null(),
    )
    .await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
    let lifted: Vec<String> = f
        .control
        .runners
        .lifted()
        .iter()
        .map(|r| r.to_string())
        .collect();
    assert_eq!(lifted, vec![RUNNER.to_string()]);
    assert_eq!(
        completes(&f, &run_id).await,
        "resumed with work in progress\n"
    );
    // The new Run left the queue for it too.
    let run = wait_node(&f.daemon, &next, "w", "running").await;
    assert_eq!(run["runner"], RUNNER, "{run:#}");
}

/// The links asked of `runner`, once none has been asked for 2.5 s: longer
/// than the Drain's 1 s pause a walk waits out, even put off once more. A
/// daemon that keeps asking never settles: it fails here after 15 s.
async fn settled_links(f: &Fixture, runner: &str) -> usize {
    let quiet = Duration::from_millis(2_500);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    let mut count = f.control.runners.links_asked(runner);
    let mut since = tokio::time::Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let now = f.control.runners.links_asked(runner);
        if now != count {
            (count, since) = (now, tokio::time::Instant::now());
        } else if since.elapsed() >= quiet {
            return count;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "links to `{runner}` still asked after 15 s: {count}"
        );
    }
}

#[tokio::test]
async fn a_run_given_to_a_runner_that_drains_is_not_asked_again_in_a_tight_loop() {
    // A node at work keeps the Runner draining for 8 s; each `forget`
    // signals a place freed, as a provider does.
    let f = crate::provided_runner::agent_fixture_with(|setup| {
        drains_to_b(setup, 8_000);
        setup.forget_frees_a_place = true;
    })
    .await;
    let working = create_run(&f.daemon).await;
    at_work(&f, &working).await;

    f.control.runners.terminate(RUNNER);
    until("the Drain told", Duration::from_secs(20), || {
        !f.control.runners.drains().is_empty()
    })
    .await;
    // Its provider gives the new Run to the Runner that drains.
    let next = create_run(&f.daemon).await;
    tokio::time::sleep(Duration::from_secs(3)).await;
    let asked = f
        .control
        .runners
        .requests()
        .iter()
        .filter(|r| r.run_id == next)
        .count();
    assert!(
        (1..=6).contains(&asked),
        "asked {asked} times in 3 s while its Runner drains"
    );
    let run = run_state(&f.daemon, &next).await;
    assert_eq!(run["status"], "waiting_for_runner", "{run:#}");
}
