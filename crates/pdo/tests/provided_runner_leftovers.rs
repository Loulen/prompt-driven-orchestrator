//! A test of a provided Runner leaves nothing running: its Runner process,
//! that process' tmux server, the agents of its sessions and what they
//! detached stop when the test ends, a test that panics too. Checked from
//! `/proc`: no process whose executable or working directory lies under the
//! test's folder survives, and the socket of its tmux server is gone, a
//! server that exited on its own before the test ended too (tmux leaves its
//! socket then).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::provided_runner::{agent_fixture, create_run, runner_worktree, wait_node};
use crate::test_extension::reaper;
use crate::test_extension::runners::pdo_sockets_under;

/// An agent that detaches a process deaf to the hang-up of its tmux
/// server, then waits.
const DETACHING_AGENT: &str = "nohup sleep 600 >/dev/null 2>&1 & sleep 600";

/// The sockets of PDO's tmux servers (`pdo-*`) under `tmux_tmpdir` (the
/// Runners' `$TMUX_TMPDIR`) one of whose sessions works under `root`.
fn sockets_with_sessions_under(tmux_tmpdir: &Path, root: &Path) -> Vec<PathBuf> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    pdo_sockets_under(tmux_tmpdir)
        .into_iter()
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

/// Whether no server listens on `socket` any more (refused, as the
/// fixture judges it), or it is gone.
fn no_server_on(socket: &Path) -> bool {
    use std::io::ErrorKind::{ConnectionRefused, NotFound};
    matches!(
        std::os::unix::net::UnixStream::connect(socket),
        Err(e) if matches!(e.kind(), ConnectionRefused | NotFound)
    )
}

/// Set the modification time of `path` to now, a socket too (it opens for
/// neither reading nor writing).
fn touch(path: &Path) {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: a valid C string; null times mean now.
    let done = unsafe { libc::utimensat(libc::AT_FDCWD, path.as_ptr(), std::ptr::null(), 0) };
    assert_eq!(done, 0, "{}", std::io::Error::last_os_error());
}

/// The folder of a test, and the sockets of its tmux servers.
type Seen = (PathBuf, Vec<PathBuf>);

#[test]
fn a_provided_runner_test_that_panics_leaves_no_process_nor_socket() {
    if !cfg!(target_os = "linux") || Command::new("tmux").arg("-V").output().is_err() {
        eprintln!("skipped: needs /proc and tmux");
        return;
    }
    // What the test saw before it panicked: its folder, its server's socket.
    let seen: Arc<Mutex<Option<Seen>>> = Arc::default();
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
                let tmux_tmpdir = f.control.runners.tmux_tmpdir().unwrap();
                let deadline = Instant::now() + Duration::from_secs(30);
                // The agent at work, and what it detached, in the clone.
                while reaper::processes_under(&clone).len() < 2 {
                    assert!(Instant::now() < deadline, "the agent never ran");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                let sockets = sockets_with_sessions_under(&tmux_tmpdir, &root);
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
        // blocking: a sync #[test], its daemon's runtime already gone
        std::thread::sleep(Duration::from_millis(100));
    }
    for socket in sockets {
        assert!(!socket.exists(), "the socket {} is left", socket.display());
    }
}

#[tokio::test]
async fn a_provided_runner_test_whose_server_ended_on_its_own_leaves_no_socket() {
    if !cfg!(target_os = "linux") || Command::new("tmux").arg("-V").output().is_err() {
        eprintln!("skipped: needs /proc and tmux");
        return;
    }
    let f = agent_fixture(
        "sleep 2; mkdir -p .pdo/artifacts/w/iter-1/out; \
         echo done > .pdo/artifacts/w/iter-1/out/output.md; pdo complete; sleep 600",
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    wait_node(&f.daemon, &run_id, "w", "running").await;
    let root = f.daemon.repo_root().to_path_buf();
    let tmux_tmpdir = f.control.runners.tmux_tmpdir().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let sockets = loop {
        let sockets = sockets_with_sessions_under(&tmux_tmpdir, &root);
        if !sockets.is_empty() {
            break sockets;
        }
        assert!(Instant::now() < deadline, "no tmux server for the Runner");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    // Completed: the Runner reaps its session, and its server, left with
    // none, exits on its own before the test ends.
    wait_node(&f.daemon, &run_id, "w", "completed").await;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !sockets.iter().all(|socket| no_server_on(socket)) {
        assert!(Instant::now() < deadline, "the server never exited");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // As a server started a moment before the test ended (a second session
    // after the first one's reaping): its dead socket is a recent one.
    for socket in sockets.iter().filter(|socket| socket.exists()) {
        touch(socket);
    }

    drop(f);
    for socket in sockets {
        assert!(!socket.exists(), "the socket {} is left", socket.display());
    }
}
