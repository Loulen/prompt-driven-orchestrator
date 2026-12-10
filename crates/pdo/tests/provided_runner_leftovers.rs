//! A test of a provided Runner leaves nothing running: its Runner process,
//! that process' tmux server, the agents of its sessions and what they
//! detached stop when the test ends, a test that panics too. Checked from
//! `/proc`: no process whose executable or working directory lies under the
//! test's folder survives, and the socket of its tmux server is gone.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::provided_runner::{agent_fixture, create_run, runner_worktree, wait_node};
use crate::test_extension::reaper;

/// An agent that detaches a process deaf to the hang-up of its tmux
/// server, then waits.
const DETACHING_AGENT: &str = "nohup sleep 600 >/dev/null 2>&1 & sleep 600";

/// The sockets of PDO's tmux servers (`pdo-*`) one of whose sessions works
/// under `root`.
fn sockets_with_sessions_under(root: &Path) -> Vec<PathBuf> {
    let tmp = std::env::var_os("TMUX_TMPDIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    std::fs::read_dir(tmp)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|dir| dir.file_name().to_string_lossy().starts_with("tmux-"))
        .flat_map(|dir| {
            std::fs::read_dir(dir.path())
                .into_iter()
                .flatten()
                .flatten()
        })
        .filter(|socket| socket.file_name().to_string_lossy().starts_with("pdo-"))
        .map(|socket| socket.path())
        .filter(|socket| {
            Command::new("tmux")
                .env_remove("TMUX")
                .args(["-u", "-S"])
                .arg(socket)
                .args(["list-sessions", "-F", "#{session_path}"])
                .output()
                .is_ok_and(|out| {
                    String::from_utf8_lossy(&out.stdout)
                        .lines()
                        .any(|path| Path::new(path).starts_with(&root))
                })
        })
        .collect()
}

#[test]
fn a_provided_runner_test_that_panics_leaves_no_process_nor_socket() {
    if !cfg!(target_os = "linux") || Command::new("tmux").arg("-V").output().is_err() {
        eprintln!("skipped: needs /proc and tmux");
        return;
    }
    // What the test saw before it panicked: its folder, its server's socket.
    let seen: Arc<Mutex<Option<(PathBuf, Vec<PathBuf>)>>> = Arc::default();
    let witness = seen.clone();
    let test = std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async move {
                let f = agent_fixture(DETACHING_AGENT).await;
                let run_id = create_run(&f.daemon).await;
                wait_node(&f.daemon, &run_id, "w", "running").await;
                let clone = runner_worktree(&f.daemon, &run_id).await;
                let root = f.daemon.repo_root().to_path_buf();
                let deadline = Instant::now() + Duration::from_secs(30);
                // The agent at work, and what it detached, in the clone.
                while reaper::processes_under(&clone).len() < 2 {
                    assert!(Instant::now() < deadline, "the agent never ran");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                let sockets = sockets_with_sessions_under(&root);
                assert!(!sockets.is_empty(), "a tmux server for the Runner");
                *witness.lock().unwrap() = Some((root, sockets));
                panic!("a test that fails with its Runner at work");
            })
    })
    .join();
    assert!(test.is_err(), "the test panicked");
    let (root, sockets) = seen.lock().unwrap().clone().expect("the test got that far");

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = reaper::processes_under(&root);
        if left.is_empty() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "processes left under {}: {left:?}",
            root.display()
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    for socket in sockets {
        assert!(!socket.exists(), "the socket {} is left", socket.display());
    }
}
