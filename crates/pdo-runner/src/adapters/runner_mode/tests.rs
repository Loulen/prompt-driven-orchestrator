use std::sync::Arc;
use std::time::Duration;

use pdo_extension_api::{ReferenceRepos, RunnerModeArgs};

use super::liveness::dead_pane_grace;
use super::{CurrentLink, RunnerModeOptions, RunnerSide};
use crate::adapters::embedded::testing::{runner, FakeTmux};
use crate::application::transport::EventSink;

fn args(list: &[&str]) -> RunnerModeArgs {
    RunnerModeArgs::new(list.iter().map(|s| s.to_string()).collect())
}

/// A Runner's state under `root`, over `tmux`, its reliable events in `sent`,
/// linked to nobody.
pub(super) fn side_over(
    root: &std::path::Path,
    tmux: Arc<FakeTmux>,
    sent: Arc<dyn EventSink>,
) -> Arc<RunnerSide> {
    let options =
        RunnerModeOptions::from_args(&args(&["--root", &root.to_string_lossy()])).unwrap();
    Arc::new(RunnerSide::new(
        options,
        runner(tmux.clone(), sent),
        tmux,
        Arc::new(CurrentLink::default()),
        root.to_path_buf(),
        None,
    ))
}

#[test]
fn the_options_of_pdo_runner_are_read_from_its_command_line() {
    let options = RunnerModeOptions::from_args(&args(&[
        "--root",
        "/r",
        "--name=r1",
        "--heartbeat-ms",
        "200",
        "--tmux-cmd",
        "exec true",
        "--connect",
        "127.0.0.1:1",
    ]))
    .unwrap();
    assert_eq!(options.root, std::path::PathBuf::from("/r"));
    assert_eq!(options.name, "r1");
    assert_eq!(options.heartbeat, Duration::from_millis(200));
    assert_eq!(options.resend, Duration::from_millis(15_000));
    assert_eq!(options.tmux_cmd_override.as_deref(), Some("exec true"));
}

#[test]
fn a_duration_that_is_no_number_is_refused_naming_it() {
    let err =
        RunnerModeOptions::from_args(&args(&["--root", "/r", "--resend-ms", "soon"])).unwrap_err();
    assert!(err.to_string().contains("--resend-ms"), "{err}");
}

#[tokio::test]
async fn without_a_transport_pdo_runner_refuses_to_start() {
    let dir = tempfile::tempdir().unwrap();
    let options =
        RunnerModeOptions::from_args(&args(&["--root", &dir.path().to_string_lossy()])).unwrap();
    let err = super::serve(options, |_, _| None).await.unwrap_err();
    assert!(err.to_string().contains("runner_transport"), "{err}");
}

struct Mute;

impl pdo_extension_api::FrameLink for Mute {
    fn send(
        &self,
        _frame: pdo_extension_api::RunnerFrame,
    ) -> Result<(), pdo_extension_api::LinkDown> {
        Ok(())
    }
}

#[tokio::test]
async fn a_closed_link_is_opened_again_and_the_runner_stops_only_when_it_cannot_be() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dir = tempfile::tempdir().unwrap();
    let options = RunnerModeOptions::from_args(&args(&[
        "--root",
        &dir.path().to_string_lossy(),
        "--reconnect-ms",
        "300",
    ]))
    .unwrap();
    let opened = Arc::new(AtomicUsize::new(0));
    let counter = opened.clone();
    super::serve(options, move |inbound, _| {
        // Two links, each closed by the daemon's side at once; then none.
        if counter.fetch_add(1, Ordering::SeqCst) >= 2 {
            return None;
        }
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            inbound.closed("the daemon went away");
        });
        Some(Box::new(Mute) as Box<dyn pdo_extension_api::FrameLink>)
    })
    .await
    .unwrap();
    assert!(
        opened.load(Ordering::SeqCst) >= 3,
        "linked twice, then tried again"
    );
}

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn a_clone_kept_by_the_runner_restarts_from_the_commit_the_daemon_names() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, bare, root) = (
        dir.path().join("repo"),
        dir.path().join("remote.git"),
        dir.path().join("root"),
    );
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
    git(dir.path(), &["init", "-q", "--bare", "remote.git"]);
    let run = "20261201-000001-abc0001";
    let branch = format!("pdo/run-{run}");
    git(&repo, &["branch", &branch]);
    git(
        &repo,
        &[
            "push",
            "-q",
            &bare.to_string_lossy(),
            &format!("{branch}:{branch}"),
        ],
    );
    let pushed = git(&repo, &["rev-parse", &branch]);
    let prepare = crate::domain::contract::PrepareRun {
        run_id: run.into(),
        clone_url: None,
        branch: branch.clone(),
        fork_sha: Some(pushed.clone()),
        git_env: vec![],
        identity: Default::default(),
        reset_to: None,
        keep_folder: false,
    };
    let references = super::reference::ReferenceStore::new(&root, ReferenceRepos::DEFAULT);
    let (workspace, _) =
        super::clone::clone_run(&root, &references, &prepare, &bare.to_string_lossy()).unwrap();
    let worktree = pdo_workspace::domain::worktree_layout::worktree_dir_for_run(&workspace, run);
    assert_eq!(git(&worktree, &["rev-parse", "HEAD"]), pushed);

    // The node commits there, never pushes; its Runner is lost and comes
    // back with its disk.
    git(
        &worktree,
        &["commit", "-q", "--allow-empty", "-m", "unpushed"],
    );
    assert_ne!(git(&worktree, &["rev-parse", "HEAD"]), pushed);
    std::fs::write(worktree.join("left.txt"), "untracked").unwrap();
    std::fs::create_dir_all(worktree.join(".pdo/artifacts")).unwrap();
    std::fs::write(worktree.join(".pdo/artifacts/kept.md"), "output").unwrap();

    let relaunch = crate::domain::contract::PrepareRun {
        reset_to: Some(pushed.clone()),
        ..prepare
    };
    super::clone::clone_run(&root, &references, &relaunch, &bare.to_string_lossy()).unwrap();
    assert_eq!(
        git(&worktree, &["rev-parse", "HEAD"]),
        pushed,
        "the relaunch starts from the last pushed commit"
    );
    assert!(!git(&worktree, &["log", "--format=%s"]).contains("unpushed"));
    assert!(
        !worktree.join("left.txt").exists(),
        "what it left untracked goes"
    );
    assert!(
        worktree.join(".pdo/artifacts/kept.md").exists(),
        "its artifacts stay"
    );
}

/// A clone the Runner fails leaves nothing on its disk (CORE-405 FP): the Run
/// does not exist, so neither does its directory under the Runner's root.
#[test]
fn a_clone_that_fails_leaves_no_directory_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, bare, root) = (
        dir.path().join("repo"),
        dir.path().join("remote.git"),
        dir.path().join("root"),
    );
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "init"]);
    git(dir.path(), &["init", "-q", "--bare", "remote.git"]);
    git(&repo, &["push", "-q", &bare.to_string_lossy(), "main:main"]);
    let run = "20261201-000002-abc0002";
    // The clone works; the Run's branch is not on the remote.
    let prepare = crate::domain::contract::PrepareRun {
        run_id: run.into(),
        clone_url: None,
        branch: format!("pdo/run-{run}"),
        fork_sha: None,
        git_env: vec![],
        identity: Default::default(),
        reset_to: None,
        keep_folder: false,
    };
    let references = super::reference::ReferenceStore::new(&root, ReferenceRepos::DEFAULT);
    assert!(
        super::clone::clone_run(&root, &references, &prepare, &bare.to_string_lossy()).is_err()
    );
    assert!(
        !root.join(run).exists(),
        "the failed clone is removed from the Runner's disk"
    );
}

/// A dead pane waits for many beats, however slow: tmux never closes it
/// before a beat read its exit and its last lines (CORE-399).
#[test]
fn a_dead_pane_waits_for_many_beats() {
    assert_eq!(
        dead_pane_grace(Duration::from_millis(200)),
        Duration::from_secs(60)
    );
    assert_eq!(
        dead_pane_grace(Duration::from_secs(5)),
        Duration::from_secs(60)
    );
    assert_eq!(
        dead_pane_grace(Duration::from_secs(10)),
        Duration::from_secs(120)
    );
}

/// A link that keeps what the Runner sends.
struct Recording(std::sync::Arc<std::sync::Mutex<Vec<crate::domain::contract::FromRunner>>>);

impl pdo_extension_api::FrameLink for Recording {
    fn send(
        &self,
        frame: pdo_extension_api::RunnerFrame,
    ) -> Result<(), pdo_extension_api::LinkDown> {
        if let Ok(message) = crate::domain::contract::wire::from_frame(frame) {
            self.0.lock().unwrap().push(message);
        }
        Ok(())
    }
}

fn drain_options(dir: &std::path::Path) -> RunnerModeOptions {
    RunnerModeOptions::from_args(&args(&[
        "--root",
        &dir.to_string_lossy(),
        "--drain-turn-ms",
        "1500",
        "--drain-grace-ms",
        "20000",
    ]))
    .unwrap()
}

#[tokio::test]
async fn on_its_stop_signal_without_a_daemon_that_drains_it_the_runner_stops_at_once() {
    use std::sync::{Arc, Mutex};
    let dir = tempfile::tempdir().unwrap();
    // Timed from the stop signal: what comes before it (the sessions a
    // previous process left, looked for on every tmux socket of the user)
    // depends on the machine's load, not on the Drain.
    let signalled = Arc::new(Mutex::new(None));
    let at = signalled.clone();
    super::serve_until(
        drain_options(dir.path()),
        |_, _| Some(Box::new(Mute) as Box<dyn pdo_extension_api::FrameLink>),
        async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            *at.lock().unwrap() = Some(std::time::Instant::now());
        },
    )
    .await
    .unwrap();
    let signalled = signalled.lock().unwrap().expect("the stop signal came");
    // The drain grace (20 s) not waited for: no daemon drains it.
    assert!(signalled.elapsed() < Duration::from_secs(10));
}

#[tokio::test]
async fn on_its_stop_signal_the_runner_announces_its_drain_and_stops_once_drained() {
    use crate::domain::contract::wire::to_frame;
    use crate::domain::contract::{FromRunner, Hello, Reply, RunnerRequest, ToRunner, Welcome};
    use std::sync::{Arc, Mutex};

    let dir = tempfile::tempdir().unwrap();
    let sent = Arc::new(Mutex::new(Vec::new()));
    let (recorded, inbound_slot) = (sent.clone(), Arc::new(Mutex::new(None)));
    let slot = inbound_slot.clone();
    let declared = Arc::new(Mutex::new(None));
    let seen = declared.clone();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(super::serve_until(
        drain_options(dir.path()),
        move |inbound: Arc<dyn pdo_extension_api::FrameSink>, inherited| {
            *seen.lock().unwrap() = Some(inherited);
            *slot.lock().unwrap() = Some(inbound);
            Some(Box::new(Recording(recorded.clone())) as Box<dyn pdo_extension_api::FrameLink>)
        },
        async {
            let _ = stop_rx.await;
        },
    ));
    let inbound = loop {
        if let Some(inbound) = inbound_slot.lock().unwrap().clone() {
            break inbound;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    // Nothing was left on its fresh root: it says so, zero included.
    assert_eq!(*declared.lock().unwrap(), Some(Some(0)));
    inbound.frame(to_frame(&ToRunner::Request {
        id: 1,
        request: Box::new(RunnerRequest::Hello(Hello::current())),
    }));
    let welcome = loop {
        let welcome = sent.lock().unwrap().iter().find_map(|m| match m {
            FromRunner::Reply {
                id: 1,
                reply: Reply::Ok { value },
            } => serde_json::from_value::<Welcome>(value.clone()).ok(),
            _ => None,
        });
        if let Some(welcome) = welcome {
            break welcome;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(welcome.inherited_sessions_stopped, Some(0));
    // Its Instance: this process, said on every link it opens.
    let instance = welcome.instance.clone().expect("it says its Instance");
    assert!(
        instance.starts_with(&format!("{}-", std::process::id())),
        "{instance}"
    );

    stop_tx.send(()).unwrap();
    loop {
        let announced = sent.lock().unwrap().iter().any(|m| {
            *m == FromRunner::Draining {
                turn_delay_ms: 1500,
            }
        });
        if announced {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Draining, it takes no new launch.
    assert!(!super::drain::refuses_while_draining(
        &RunnerRequest::PurgeCaches { run_id: "r".into() }
    ));
    let launch: RunnerRequest = serde_json::from_value(serde_json::json!({
        "request": "remove_secondary_snapshot", "dest": "/x"
    }))
    .unwrap();
    assert!(!super::drain::refuses_while_draining(&launch));
    assert!(!super::drain::refuses_while_draining(
        &RunnerRequest::ResendUnacknowledged
    ));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!serving.is_finished(), "it waits for the daemon");
    inbound.frame(to_frame(&ToRunner::Drained));
    tokio::time::timeout(Duration::from_secs(10), serving)
        .await
        .expect("stopped once drained")
        .unwrap()
        .unwrap();
}
