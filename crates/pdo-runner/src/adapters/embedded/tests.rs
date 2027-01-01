//! The embedded Runner over in-memory tmux: the launch guard, the reliable
//! events resent until acknowledged, the opening of the link.

use std::sync::Arc;

use super::testing::{runner, FakeTmux, LossySink};
use crate::application::{LaunchError, Runner, RunnerLink};
use crate::domain::contract::{AttemptKey, Hello, NodeCommand, NodeTail, RunnerEvent, Sequenced};
use crate::domain::guarantees::Admission;
use pdo_session::application::ports::Tmux;

fn command(dir: &std::path::Path, attempt: u32) -> NodeCommand {
    NodeCommand {
        key: AttemptKey::new("r", "n", 1, attempt),
        session: "pdo-r-n-iter-1".into(),
        repo: dir.to_path_buf(),
        branch: None,
        secondary_repos: vec![],
        profile: None,
        skills: vec![],
        working_dir: dir.to_path_buf(),
        prompt: "echo hi".into(),
        tail: NodeTail::Script {
            timeout_secs: 5,
            env: vec![],
        },
        sandbox: None,
        turn_end_hook: false,
        interactive: false,
        session_env: vec![],
        iterations: crate::domain::contract::Iterations::InSequence,
        hosted: None,
        unopened: None,
    }
}

#[test]
fn a_second_launch_of_one_tentative_launches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let tmux = Arc::new(FakeTmux::default());
    let runner = runner(tmux.clone(), Arc::new(LossySink::default()));
    runner.launch_node(&command(dir.path(), 1)).unwrap();
    let second = runner.launch_node(&command(dir.path(), 1));
    assert!(matches!(second, Err(LaunchError::AlreadyLaunched { .. })));
    assert_eq!(tmux.created.lock().unwrap().len(), 1, "one session only");
}

#[test]
fn a_new_attempt_whose_earlier_session_still_runs_stops_it_and_runs_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let tmux = Arc::new(FakeTmux::default());
    let runner = runner(tmux.clone(), Arc::new(LossySink::default()));
    runner.launch_node(&command(dir.path(), 1)).unwrap();
    // Attempt 1's session still runs (a presumed loss killed nothing): a
    // Tentative never adopts it (ADR-0050 §2).
    runner.launch_node(&command(dir.path(), 2)).unwrap();
    assert_eq!(
        tmux.created.lock().unwrap().len(),
        2,
        "a session of its own"
    );
    assert_eq!(
        tmux.session_env("pdo-r-n-iter-1", "PDO_ATTEMPT").as_deref(),
        Some("2")
    );
    // Attempt 1's launch was given back with its session.
    let launches = runner.launches();
    assert!(!launches.holds(&AttemptKey::new("r", "n", 1, 1)));
    assert!(launches.holds(&AttemptKey::new("r", "n", 1, 2)));
}

#[test]
fn a_failed_launch_gives_its_tentative_back() {
    let dir = tempfile::tempdir().unwrap();
    let tmux = Arc::new(FakeTmux::default());
    let runner = runner(tmux.clone(), Arc::new(LossySink::default()));
    // The prompt directory cannot be created under a file: the launch fails.
    let file = dir.path().join("not-a-dir");
    std::fs::write(&file, "").unwrap();
    let mut cmd = command(&file, 1);
    cmd.session = "pdo-other".into();
    assert!(matches!(
        runner.launch_node(&cmd),
        Err(LaunchError::Failed(_))
    ));
    cmd.working_dir = dir.path().to_path_buf();
    runner.launch_node(&cmd).unwrap();
}

#[test]
fn a_reliable_event_lost_twice_is_sent_until_acknowledged_and_applied_once() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Arc::new(LossySink::default());
    *sink.drop_first.lock().unwrap() = 2;
    let runner = runner(Arc::new(FakeTmux::default()), sink.clone());
    let link = RunnerLink::open(runner.clone()).unwrap();
    // The reply to the launch never reached the decision side (it went down
    // before acknowledging it): the Runner keeps it and sends it again.
    let reply = runner.launch_node(&command(dir.path(), 1)).unwrap();
    assert_eq!(runner.unacknowledged(), vec![reply]);
    runner.resend_unacknowledged(); // lost (1)
    runner.resend_unacknowledged(); // lost (2)
    runner.resend_unacknowledged(); // arrives
    runner.resend_unacknowledged(); // arrives again
    let delivered: Vec<Sequenced> = sink.delivered.lock().unwrap().clone();
    assert_eq!(delivered.len(), 2);
    let mut applied = 0;
    for event in &delivered {
        assert!(matches!(event.event, RunnerEvent::NodeLaunched { .. }));
        if link.admit(event, || false) == Admission::Fresh {
            applied += 1;
        }
        link.ack(event);
    }
    assert_eq!(applied, 1, "applied once");
    assert!(
        runner.unacknowledged().is_empty(),
        "acknowledged: never sent again"
    );
}

#[test]
fn a_resend_after_a_restart_is_deduplicated_against_the_durable_log() {
    let dir = tempfile::tempdir().unwrap();
    let sink = Arc::new(LossySink::default());
    let runner = runner(Arc::new(FakeTmux::default()), sink.clone());
    runner.launch_node(&command(dir.path(), 1)).unwrap();
    // The decision side restarted before acknowledging: a fresh link, an
    // empty ledger, the event sent again when it opens.
    sink.delivered.lock().unwrap().clear();
    let link = RunnerLink::open(runner.clone()).unwrap();
    let resent = sink.delivered.lock().unwrap().clone();
    assert_eq!(resent.len(), 1);
    assert_eq!(link.admit(&resent[0], || true), Admission::Duplicate);
    link.ack(&resent[0]);
    assert!(runner.unacknowledged().is_empty());
}

#[test]
fn the_link_opens_on_the_protocol_both_speak() {
    let runner = runner(
        Arc::new(FakeTmux::default()),
        Arc::new(LossySink::default()),
    );
    let link = RunnerLink::open(runner.clone()).unwrap();
    assert_eq!(link.protocol(), crate::PROTOCOL_VERSION);
    assert_eq!(link.runner_name(), super::EMBEDDED_RUNNER);
    let refused = runner
        .hello(&Hello {
            protocols: vec![99],
            revision: 0,
        })
        .unwrap_err();
    assert!(refused.to_string().contains("[99]"));
}

#[test]
fn the_inventory_says_which_sessions_live() {
    let dir = tempfile::tempdir().unwrap();
    let tmux = Arc::new(FakeTmux::default());
    let runner = runner(tmux, Arc::new(LossySink::default()));
    runner.launch_node(&command(dir.path(), 1)).unwrap();
    let live = runner.inventory(&[
        (AttemptKey::new("r", "n", 1, 1), "pdo-r-n-iter-1".into()),
        (AttemptKey::new("r", "m", 1, 1), "pdo-r-m-iter-1".into()),
    ]);
    assert_eq!(
        live.iter().map(|l| l.session_alive).collect::<Vec<_>>(),
        vec![true, false]
    );
}

fn init_test_repo(dir: &std::path::Path) {
    let run = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap()
    };
    run(&["init"]);
    run(&["config", "user.email", "test@test.com"]);
    run(&["config", "user.name", "Test"]);
    std::fs::write(dir.join("README.md"), "# test\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "initial"]);
}

/// The real `git merge-base --is-ancestor` behind the boot recovery's
/// merged-without-event probe.
#[test]
fn branch_is_merged_into_tracks_ancestry() {
    use crate::application::reads::Reads;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    init_test_repo(root);
    let runner = runner(
        Arc::new(FakeTmux::default()),
        Arc::new(LossySink::default()),
    );
    let (pipeline_branch, sub_branch) = ("pdo/run-r", "pdo/sub-r-impl-iter-1");
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap()
    };
    git(&["branch", pipeline_branch]);
    git(&["checkout", "-b", sub_branch]);
    std::fs::write(root.join("work.txt"), "node work\n").unwrap();
    git(&["add", "work.txt"]);
    git(&["commit", "-m", "node work"]);
    git(&["checkout", pipeline_branch]);
    git(&["merge", "--no-ff", "--no-edit", sub_branch]);
    assert!(runner.branch_is_merged_into(root, sub_branch, pipeline_branch));

    git(&["checkout", sub_branch]);
    std::fs::write(root.join("more.txt"), "extra\n").unwrap();
    git(&["add", "more.txt"]);
    git(&["commit", "-m", "extra unmerged work"]);
    assert!(!runner.branch_is_merged_into(root, sub_branch, pipeline_branch));
    assert!(!runner.branch_is_merged_into(root, "pdo/sub-does-not-exist", pipeline_branch));
}

mod in_launch {
    //! A session reserved and not answered yet is alive for the sweep while
    //! tmux creates it (CORE-679); the answer, a stop or a failure lifts it.

    use super::*;
    use crate::application::sessions::Sessions;
    use crate::domain::contract::AttemptKey;

    const SESSION: &str = "pdo-r-n-iter-1";

    fn key(attempt: u32) -> AttemptKey {
        AttemptKey::new("r", "n", 1, attempt)
    }

    #[test]
    fn a_session_reserved_and_not_created_yet_is_alive() {
        let runner = runner(
            Arc::new(FakeTmux::default()),
            Arc::new(LossySink::default()),
        );
        assert!(!runner.session_alive(SESSION));
        runner.expect_launch(&key(1), SESSION);
        assert!(runner.session_alive(SESSION));
    }

    #[test]
    fn the_answer_of_the_launch_lifts_the_mark() {
        let dir = tempfile::tempdir().unwrap();
        let tmux = Arc::new(FakeTmux::default());
        let runner = runner(tmux.clone(), Arc::new(LossySink::default()));
        runner.expect_launch(&key(1), SESSION);
        assert!(runner.session_in_launch(SESSION));
        runner.launch_node(&command(dir.path(), 1)).unwrap();
        assert!(runner.session_alive(SESSION));
        assert!(
            !runner.session_in_launch(SESSION),
            "a terminal attaches now"
        );
        // The session dies right after its creation: a death the sweep sees.
        tmux.kill(SESSION);
        assert!(!runner.session_alive(SESSION));
    }

    #[test]
    fn a_failed_launch_is_judged_on_tmux_alone() {
        let dir = tempfile::tempdir().unwrap();
        let runner = runner(
            Arc::new(FakeTmux::default()),
            Arc::new(LossySink::default()),
        );
        let file = dir.path().join("not-a-dir");
        std::fs::write(&file, "").unwrap();
        runner.expect_launch(&key(1), SESSION);
        assert!(matches!(
            runner.launch_node(&command(&file, 1)),
            Err(LaunchError::Failed(_))
        ));
        assert!(!runner.session_alive(SESSION));
    }

    #[test]
    fn a_refused_launch_answers_too() {
        let dir = tempfile::tempdir().unwrap();
        let tmux = Arc::new(FakeTmux::default());
        let runner = runner(tmux.clone(), Arc::new(LossySink::default()));
        runner.launch_node(&command(dir.path(), 1)).unwrap();
        tmux.kill(SESSION);
        runner.expect_launch(&key(1), SESSION);
        assert!(matches!(
            runner.launch_node(&command(dir.path(), 1)),
            Err(LaunchError::AlreadyLaunched { .. })
        ));
        assert!(!runner.session_alive(SESSION));
    }

    #[test]
    fn a_stopped_session_is_not_kept_alive_by_its_mark() {
        let dir = tempfile::tempdir().unwrap();
        let runner = runner(
            Arc::new(FakeTmux::default()),
            Arc::new(LossySink::default()),
        );
        runner.expect_launch(&key(1), SESSION);
        runner.kill_node_session("r", SESSION, false);
        assert!(!runner.session_alive(SESSION));

        runner.expect_launch(&key(2), SESSION);
        runner.reap_node_session(dir.path(), "r", "n", 1, false);
        assert!(!runner.session_alive(SESSION));

        runner.expect_launch(&key(3), SESSION);
        runner.kill_session(SESSION);
        assert!(!runner.session_alive(SESSION));
    }

    #[test]
    fn stopping_one_tentative_leaves_a_later_one_in_launch() {
        let runner = runner(
            Arc::new(FakeTmux::default()),
            Arc::new(LossySink::default()),
        );
        runner.expect_launch(&key(1), SESSION);
        runner.expect_launch(&key(2), SESSION);
        assert!(!runner.stop_tentative(&key(1), SESSION, false));
        assert!(runner.session_alive(SESSION));
        runner.stop_tentative(&key(2), SESSION, false);
        assert!(!runner.session_alive(SESSION));
    }

    #[test]
    fn a_relaunch_keeps_its_own_mark_while_it_stops_the_earlier_session() {
        let dir = tempfile::tempdir().unwrap();
        let tmux = Arc::new(FakeTmux::default());
        let runner = runner(tmux.clone(), Arc::new(LossySink::default()));
        runner.launch_node(&command(dir.path(), 1)).unwrap();
        runner.expect_launch(&key(2), SESSION);
        // Attempt 2 stops attempt 1's session before it creates its own,
        // of the same name: its mark stays until its own answer.
        runner
            .stop_superseded(
                &key(2),
                crate::domain::contract::Iterations::InSequence,
                false,
            )
            .unwrap();
        assert!(!tmux.session_exists(SESSION));
        assert!(runner.session_alive(SESSION));
    }

    #[test]
    fn the_inventory_asks_tmux_never_the_marks() {
        let runner = runner(
            Arc::new(FakeTmux::default()),
            Arc::new(LossySink::default()),
        );
        runner.expect_launch(&key(1), SESSION);
        let live = runner.inventory(&[(key(1), SESSION.into())]);
        assert!(!live[0].session_alive, "boot recovery judges on tmux");
    }
}
