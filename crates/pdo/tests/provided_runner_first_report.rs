//! A daemon restarted while agents work on a Runner an extension provides
//! (CORE-737): the Runner, its process and its sessions live on, and the
//! daemon links it again some time after its start. Until the first report of
//! the sessions on that link (`SessionsProbe`), a sweep of the liveness finds
//! none dead; after it, it finds the ones that died meanwhile.
//!
//! The first daemon runs on a runtime of its own, shut down whole; the Runner
//! is out of reach when the second one starts (`Runners::hold`), as on 30
//! December 2026, then linked again (`Runners::daemon_ended`). The reports
//! are held back at the daemon's end of the link (`Runners::hold_reports`).

use std::path::Path;
use std::time::{Duration, Instant};

use pdo_harness::claude_transcript::encode_working_dir;
use pdo_workspace::domain::worktree_layout::worktree_dir_for_run;
use serde_json::{json, Value};

use crate::common::{ensure_pdo_on_path, TestDaemon};
use crate::provided_runner::{
    events, fixture_of, run_state, runner_worktree, seed, wait_node, AGENT_YAML, PIPELINE,
};
use crate::provided_runner_background_work::{append, open_in};
use crate::provided_runner_tentative::{runs, wait_file};
use crate::test_extension::runners::{RunnerSetup, RUNNER};
use crate::test_extension::{Control, Refusal, TestExtension};

/// The agent: its pid in its working directory, then at work for long.
const AT_WORK: &str = "echo $$ > agent.pid; while :; do sleep 1; done";

/// The daemon's log and its Runners', in the test's output.
pub(crate) fn logged() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("pdo_run=info,pdo_runner=info,pdo_session=info")
        .with_ansi(false)
        .with_writer(std::io::stderr)
        .try_init();
}

pub(crate) async fn daemon_at(root: &Path, control: &Control) -> TestDaemon {
    TestDaemon::spawn_at_with_extensions(root, TestExtension::driven_by(control).boxed())
        .await
        .unwrap()
}

/// An agent at work: its Run and its process on the Runner.
struct Agent {
    run_id: String,
    pid: u32,
}

/// `agents` Runs at work on [`RUNNER`] under a first daemon, which then stops;
/// `away` runs before a second one starts over the same `root`, the Runner
/// linked again or out of reach (`reachable`).
async fn restarted(
    root: &Path,
    control: &Control,
    agents: usize,
    reachable: bool,
    away: impl FnOnce(&[Agent]),
) -> (TestDaemon, Vec<Agent>) {
    let (at, driven) = (root.to_path_buf(), control.clone());
    let (runtime, first) = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        let daemon = runtime.block_on(daemon_at(&at, &driven));
        (runtime, daemon)
    })
    .join()
    .unwrap();
    let mut at_work = Vec::new();
    for _ in 0..agents {
        let resp = reqwest::Client::new()
            .post(format!("{}/runs", first.url()))
            .json(&json!({ "pipeline": PIPELINE, "input": "hello", "target_repo": root }))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 201);
        let body: Value = resp.json().await.unwrap();
        let run_id = body["run_id"].as_str().unwrap().to_string();
        wait_node(&first, &run_id, "w", "running").await;
        let clone = runner_worktree(&first, &run_id).await;
        let pid = wait_file(&clone.join("agent.pid")).await.parse().unwrap();
        launch_answered(control).await;
        at_work.push(Agent { run_id, pid });
    }
    control.runners.hold(RUNNER, true);
    drop(first);
    runtime.shutdown_background();
    control.runners.daemon_ended(RUNNER);
    away(&at_work);
    eprintln!("=== the first daemon stopped");
    control.runners.hold(RUNNER, !reachable);
    let second = daemon_at(root, control).await;
    eprintln!("=== the second daemon is up");
    (second, at_work)
}

/// A report after the session started: the launch is answered.
async fn launch_answered(control: &Control) {
    let (passed, _) = control.runners.reports();
    until("a report of the session", || {
        control.runners.reports().0 > passed
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
}

pub(crate) fn provider(root: &Path, tweak: impl FnOnce(&mut RunnerSetup)) -> Control {
    logged();
    ensure_pdo_on_path();
    seed(AGENT_YAML, vec![("w", "do it".to_string())])(root).unwrap();
    let (_, control) = TestExtension::new(Refusal::Nothing);
    let mut setup = RunnerSetup::under(root);
    setup.tmux_cmd = Some(AT_WORK.to_string());
    tweak(&mut setup);
    control.runners.enable(setup);
    control
}

pub(crate) async fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// `w` of each agent: its status, its reason, whether its process runs, its
/// last events.
async fn told(daemon: &TestDaemon, agents: &[Agent]) -> Vec<Value> {
    let mut all = Vec::new();
    for agent in agents {
        let run = run_state(daemon, &agent.run_id).await;
        let of_w: Vec<Value> = events(daemon, &agent.run_id)
            .await
            .into_iter()
            .filter(|e| e["node_id"] == "w")
            .map(|e| json!([e["ts"], e["kind"], e["payload"]["reason"]]))
            .collect();
        all.push(json!({
            "run": agent.run_id,
            "status": run["nodes"]["w"]["status"],
            "failure_reason": run["nodes"]["w"]["failure_reason"],
            "process_alive": runs(agent.pid),
            "events_of_w": of_w,
        }));
    }
    all
}

/// Every agent still at work: its node running, its process alive.
async fn all_at_work(daemon: &TestDaemon, agents: &[Agent], when: &str) {
    // A session the daemon closes takes a moment to end.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let told = told(daemon, agents).await;
    let fine = told
        .iter()
        .all(|a| a["status"] == "running" && a["process_alive"] == true);
    let text = serde_json::to_string_pretty(&told).unwrap();
    eprintln!("=== {when}: {text}");
    assert!(
        fine,
        "{when}: a live agent was taken for dead and its session closed: {text}"
    );
}

/// D1b: the link open, heartbeats received, the first report held back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sweep_between_the_link_and_the_first_report_interrupts_no_live_agent() {
    let root = tempfile::tempdir().unwrap();
    let control = provider(root.path(), |_| {});
    let _guard = control.runners.guard();
    let (daemon, agents) = restarted(root.path(), &control, 1, false, |_| {
        control.runners.hold_reports(true)
    })
    .await;
    all_at_work(&daemon, &agents, "the Runner out of reach").await;

    let (passed, held) = control.runners.reports();
    control.runners.hold(RUNNER, false);
    // Whoever asks first opens the link: a sweep, or the dialog watch.
    daemon.run_stale_detection_tick().await;
    until("the Runner's reports, held back", || {
        control.runners.reports().1 >= held + 2
    })
    .await;
    assert_eq!(control.runners.reports().0, passed, "no report came");
    daemon.run_stale_detection_tick().await;
    all_at_work(&daemon, &agents, "a sweep before the first report").await;
}

/// The same with no frame held: a Runner that beats as `pdo runner` does by
/// default, two agents on it, ONE sweep, which itself opens the link.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_sweep_that_opens_the_link_itself_interrupts_neither_of_two_live_agents() {
    let root = tempfile::tempdir().unwrap();
    let control = provider(root.path(), |setup| setup.heartbeat_ms = 5_000);
    let _guard = control.runners.guard();
    let (daemon, agents) = restarted(root.path(), &control, 2, false, |_| {}).await;
    all_at_work(&daemon, &agents, "the Runner out of reach").await;

    control.runners.hold(RUNNER, false);
    let linked_before = !control.runners.is_presumed_lost(RUNNER);
    let before = control.runners.reports();
    daemon.run_stale_detection_tick().await;
    eprintln!(
        "=== linked before the sweep: {linked_before}, after: {}; reports (passed, held) before: \
         {before:?}, after: {:?}",
        !control.runners.is_presumed_lost(RUNNER),
        control.runners.reports()
    );
    all_at_work(&daemon, &agents, "the sweep that opened the link").await;
}

/// What is not known to live is not said up: a Pipeline Manager never started
/// on the Runner is started there, its first message with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pipeline_manager_asked_before_the_first_report_starts_with_its_message() {
    let root = tempfile::tempdir().unwrap();
    let control = provider(root.path(), |_| {});
    let _guard = control.runners.guard();
    let (daemon, agents) = restarted(root.path(), &control, 1, false, |_| {
        control.runners.hold_reports(true)
    })
    .await;
    let (passed, held) = control.runners.reports();
    control.runners.hold(RUNNER, false);
    daemon.run_stale_detection_tick().await;
    until("the Runner's reports, held back", || {
        control.runners.reports().1 >= held + 2
    })
    .await;

    let run_id = &agents[0].run_id;
    let body = crate::provided_runner_resume_point::post(
        &daemon,
        &format!("/runs/{run_id}/review/comments/send"),
        json!({ "comments": [
            { "path": ".gitignore", "side": "new", "line": 1, "text": "Why AUBERGINE here?" }
        ] }),
    )
    .await;
    assert_eq!(control.runners.reports().0, passed, "no report came");
    assert_eq!(body["manager_started"], true, "{body}");
    let manager = pdo_session::domain::names::manager_session_name(run_id);
    let sessions = crate::test_extension::runners::sessions_under(
        &control.runners.tmux_tmpdir().unwrap(),
        &root.path().join("runner-root"),
    );
    assert!(sessions.contains(&manager), "{sessions:?}");
    let prompts = runner_worktree(&daemon, run_id).await.join(".pdo/prompts");
    let told = std::fs::read_dir(&prompts)
        .unwrap()
        .flatten()
        .filter_map(|file| std::fs::read_to_string(file.path()).ok())
        .any(|text| text.contains("Why AUBERGINE here?"));
    assert!(told, "its first message, in {}", prompts.display());
}

/// Control: the same restart, the sweep after the first report.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn control_a_sweep_after_the_first_report_leaves_live_agents_at_work() {
    let root = tempfile::tempdir().unwrap();
    let control = provider(root.path(), |_| {});
    let _guard = control.runners.guard();
    let (daemon, agents) = restarted(root.path(), &control, 1, false, |_| {}).await;
    let (passed, _) = control.runners.reports();
    control.runners.hold(RUNNER, false);
    // One agent: the sweep that opens the link reads it before.
    daemon.run_stale_detection_tick().await;
    until("the first reports", || {
        control.runners.reports().0 >= passed + 2
    })
    .await;
    daemon.run_stale_detection_tick().await;
    all_at_work(&daemon, &agents, "a sweep after the first report").await;
}

/// Control: the Runner within reach when the daemon starts, its reports held:
/// the inventory of the boot recovery says its sessions live.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn control_a_runner_within_reach_at_the_start_has_its_sessions_inventoried() {
    let root = tempfile::tempdir().unwrap();
    let control = provider(root.path(), |_| {});
    let _guard = control.runners.guard();
    let (daemon, agents) = restarted(root.path(), &control, 1, true, |_| {
        control.runners.hold_reports(true)
    })
    .await;
    assert!(!control.runners.is_presumed_lost(RUNNER), "linked at boot");
    daemon.run_stale_detection_tick().await;
    all_at_work(&daemon, &agents, "a sweep before the first report").await;
}

/// Control: a session that died while no daemon ran is found dead, and it
/// alone, after the first report.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn control_a_session_that_died_while_the_daemon_was_away_is_found_dead_alone() {
    let root = tempfile::tempdir().unwrap();
    let control = provider(root.path(), |_| {});
    let _guard = control.runners.guard();
    let (daemon, agents) = restarted(root.path(), &control, 2, false, |agents| {
        let _ = std::process::Command::new("kill")
            .args(["-KILL", &agents[0].pid.to_string()])
            .status();
        // The Runner sees it before the next daemon starts.
        // blocking: the first daemon stopped, the second one is not started yet
        std::thread::sleep(Duration::from_secs(1));
    })
    .await;
    // Linked without a sweep: the dialog watch, or this read of a pane.
    control.runners.hold(RUNNER, false);
    until("the link", || !control.runners.is_presumed_lost(RUNNER)).await;
    let (passed, _) = control.runners.reports();
    until("the first reports", || {
        control.runners.reports().0 >= passed + 2
    })
    .await;
    daemon.run_stale_detection_tick().await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let told = told(&daemon, &agents).await;
    let text = serde_json::to_string_pretty(&told).unwrap();
    eprintln!("=== {text}");
    assert_eq!(told[0]["status"], "interrupted", "{text}");
    assert_eq!(told[1]["status"], "running", "{text}");
    assert_eq!(told[1]["process_alive"], true, "{text}");
}

/// Until `w`, interrupted by the loss of its Runner, runs on again. Read in
/// the journal: a Runner that links again at once leaves `w` interrupted for
/// less than a poll of its state.
async fn lost_then_back(daemon: &TestDaemon, run_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let journal = events(daemon, run_id).await;
        let mut of_w = journal.iter().filter(|e| e["node_id"] == "w");
        // `any` consumes up to its match: the start is looked for after the loss.
        let back = of_w.any(|e| {
            e["kind"] == "node_interrupted" && e["payload"]["reason_code"] == "runner_lost"
        }) && of_w.any(|e| e["kind"] == "node_started");
        if back && run_state(daemon, run_id).await["nodes"]["w"]["status"] == "running" {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "w was never seen lost with its Runner, then back; journal: {journal:#?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The same gap with no restart of the daemon: a Runner presumed lost that
/// links again (CORE-502) is reached by a new end, its cache empty too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_sweep_before_the_first_report_of_a_runner_back_from_a_loss_interrupts_no_live_agent() {
    logged();
    let f = fixture_of(AGENT_YAML, vec![("w", "do it".to_string())], |setup| {
        setup.tmux_cmd = Some(AT_WORK.to_string());
        setup.relink_signals = true;
    })
    .await;
    let run_id = crate::provided_runner::create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let clone = runner_worktree(&f.daemon, &run_id).await;
    let pid = wait_file(&clone.join("agent.pid")).await.parse().unwrap();
    launch_answered(&f.control).await;
    let agents = [Agent { run_id, pid }];
    f.control.runners.hold_reports(true);
    assert!(f.control.runners.presume_lost(RUNNER));
    let run_id = &agents[0].run_id;
    lost_then_back(&f.daemon, run_id).await;
    eprintln!("=== back, its node runs on again");
    f.daemon.run_stale_detection_tick().await;
    all_at_work(&f.daemon, &agents, "a sweep before the first report").await;
}

/// A background command launched, then a turn that ended on a text.
const LAUNCHED: &str =
    include_str!("../../pdo-harness/tests/fixtures/background_work/bash_launched.jsonl");
const TURN_ENDED: &str =
    include_str!("../../pdo-harness/tests/fixtures/turn_state/turn_ended.jsonl");

/// The agent of `run_id` launched a background command, by its transcript on
/// the Runner and in the mirror of a daemon over `root`.
async fn launched_background_work(daemon: &TestDaemon, root: &Path, run_id: &str) {
    let file = format!("{}.jsonl", daemon.pinned_session_id(run_id, "w").await);
    let clone = runner_worktree(daemon, run_id).await;
    let on_runner = root
        .join("runner-home/.claude/projects")
        .join(encode_working_dir(&clone));
    std::fs::create_dir_all(&on_runner).unwrap();
    append(&on_runner.join(&file), &format!("{LAUNCHED}{TURN_ENDED}"));
    let mirror = root
        .join(".pdo/runs")
        .join(run_id)
        .join("transcripts")
        .join(encode_working_dir(&worktree_dir_for_run(root, run_id)))
        .join(&file);
    until("the open work in the mirror", || open_in(&mirror)).await;
}

/// `POST {path}`: its status and its body.
async fn posted(daemon: &TestDaemon, path: &str, body: Value) -> (u16, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}{path}", daemon.url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    (status, resp.json().await.unwrap_or(Value::Null))
}

/// `w` recovered on a Runner just linked that declared no session (one of
/// before protocol revision 5), before its first report, its background work
/// open; `away` ran while no daemon did. What the recovery
/// answered, then what the end of a turn did.
async fn recovered_before_the_first_report(
    root: &Path,
    away: impl FnOnce(&[Agent]),
) -> ((u16, Value), (u16, Value)) {
    let control = provider(root, |setup| setup.declares_nothing = true);
    let _guard = control.runners.guard();
    let (daemon, agents) = restarted(root, &control, 1, false, |agents| {
        control.runners.hold_reports(true);
        away(agents);
    })
    .await;
    let run_id = &agents[0].run_id;
    let (passed, _) = control.runners.reports();
    control.runners.hold(RUNNER, false);
    launched_background_work(&daemon, root, run_id).await;

    let recovered = posted(
        &daemon,
        &format!("/runs/{run_id}/commands"),
        json!({ "kind": "recover_node", "node_id": "w", "iter": 1 }),
    )
    .await;
    let ended = posted(
        &daemon,
        &format!("/runs/{run_id}/nodes/w/done"),
        json!({ "iter": 1, "auto": true }),
    )
    .await;
    assert_eq!(control.runners.reports().0, passed, "no report came");
    (recovered, ended)
}

/// CORE-740: a recovery asked while the session lives resumes nothing, known
/// to live or not: its background work is still open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recovery_before_the_first_report_leaves_the_work_of_a_live_session_open() {
    let root = tempfile::tempdir().unwrap();
    let ((status, body), ended) = recovered_before_the_first_report(root.path(), |_| {}).await;
    assert_eq!(status, 409, "{body}");
    assert_eq!(body["error"], "reattach_failed", "{body}");
    assert_eq!(ended.0, 409, "{}", ended.1);
    assert_eq!(ended.1["error"], "background_work_open", "{}", ended.1);
}

/// The other way round: a session that died while no daemon ran is resumed,
/// and its background work died with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_recovery_before_the_first_report_closes_the_work_of_a_dead_session() {
    let root = tempfile::tempdir().unwrap();
    let ((status, body), ended) = recovered_before_the_first_report(root.path(), |agents| {
        let _ = std::process::Command::new("kill")
            .args(["-KILL", &agents[0].pid.to_string()])
            .status();
        // blocking: the first daemon stopped, the second one is not started yet
        std::thread::sleep(Duration::from_secs(1));
    })
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["mechanism"], "reattach", "{body}");
    assert_ne!(ended.1["error"], "background_work_open", "{}", ended.1);
    eprintln!("=== the end of its turn: {} {}", ended.0, ended.1);
}
