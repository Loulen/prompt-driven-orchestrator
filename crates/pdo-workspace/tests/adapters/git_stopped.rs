//! A git that reaches a remote and is given up (a cancel, a bound, a caller
//! that leaves) takes the helpers it started with it: `git-remote-http` waits
//! for a silent host for as long as the host holds the connection.

use std::collections::BTreeMap;
use std::future::Future;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use pdo_workspace::adapters::git::clone::{
    clone_full, clone_shallow, ls_remote, remote_has_tag, CloneError,
};
use pdo_workspace::adapters::git::fetch::fetch_all_remotes_within;
use pdo_workspace::domain::branches::FetchErrorKind;
use pdo_workspace::domain::clone::CloneFailure;

use crate::common::{init_test_repo, run_git};

/// Past any bound a test waits for.
const LONG: Duration = Duration::from_secs(60);

/// A host that takes the connection and never answers.
struct SilentHost {
    url: String,
    _listener: TcpListener,
}

impl SilentHost {
    fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        Self {
            url: format!("http://127.0.0.1:{port}/slow.git"),
            _listener: listener,
        }
    }

    /// The process group and the command line of every process that names
    /// this host.
    fn processes(&self) -> Vec<(i32, String)> {
        let out = std::process::Command::new("ps")
            .args(["-A", "-ww", "-o", "pgid=", "-o", "args="])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter(|line| line.contains(&self.url))
            .filter_map(|line| line.trim().split_once(' '))
            .map(|(group, args)| (group.parse().unwrap(), args.trim().to_string()))
            .collect()
    }

    /// Until git's helper talks to this host.
    async fn reached(&self) {
        let since = Instant::now();
        while !self
            .processes()
            .iter()
            .any(|(_, args)| args.contains("git-remote-http"))
        {
            assert!(since.elapsed() < LONG, "{:?}", self.processes());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// No process is left: a killed one may take a moment to go.
    async fn assert_left_alone(&self) {
        let since = Instant::now();
        while !self.processes().is_empty() {
            assert!(
                since.elapsed() < Duration::from_secs(10),
                "still running: {:?}",
                self.processes()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// `asking` dropped once git's helper talks to this host.
    async fn left_mid_way<T: std::fmt::Debug>(&self, asking: impl Future<Output = T>) {
        tokio::select! {
            ended = asking => panic!("the caller leaves before the end: {ended:?}"),
            () = self.reached() => {}
        }
        self.assert_left_alone().await;
    }
}

#[tokio::test]
async fn a_cancelled_clone_leaves_no_process() {
    let dest = tempfile::tempdir().unwrap();
    let env = BTreeMap::new();

    let host = SilentHost::new();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let (target, silent) = (dest.path().join("full"), |_: &str| {});
    let (ended, ()) = tokio::join!(clone_full(&host.url, &target, &env, &silent, rx), async {
        host.reached().await;
        tx.send(()).unwrap();
    });
    assert_eq!(ended, Err(CloneFailure::Cancelled));
    host.assert_left_alone().await;
    assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 0);

    let host = SilentHost::new();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let target = dest.path().join("shallow");
    let (ended, ()) = tokio::join!(
        clone_shallow(&host.url, None, &target, &env, rx, LONG),
        async {
            host.reached().await;
            tx.send(()).unwrap();
        }
    );
    assert_eq!(ended, Err(CloneError::Cancelled));
    host.assert_left_alone().await;
}

#[tokio::test]
async fn a_bound_reached_or_a_caller_gone_leaves_no_process() {
    let dest = tempfile::tempdir().unwrap();
    let env = BTreeMap::new();

    let host = SilentHost::new();
    let (_tx, rx) = tokio::sync::oneshot::channel();
    let target = dest.path().join("shallow");
    let bound = Duration::from_secs(1);
    let ended = clone_shallow(&host.url, None, &target, &env, rx, bound).await;
    assert_eq!(ended, Err(CloneError::Timeout));
    host.assert_left_alone().await;

    let host = SilentHost::new();
    let work = tempfile::tempdir().unwrap();
    init_test_repo(work.path());
    run_git(work.path(), &["remote", "add", "origin", &host.url]);
    let error = fetch_all_remotes_within(work.path(), &env, bound).await;
    assert_eq!(error.expect("no answer").kind, FetchErrorKind::Timeout);
    host.assert_left_alone().await;

    let host = SilentHost::new();
    host.left_mid_way(ls_remote(&host.url, &env)).await;
    let host = SilentHost::new();
    host.left_mid_way(remote_has_tag(&host.url, "v1", &env, LONG))
        .await;
}

#[tokio::test]
async fn a_clone_stays_in_the_daemons_process_group() {
    // Ctrl+C on a daemon in a terminal reaches its group: the daemon ends at
    // once, with no time to stop its clones, and they end by that signal.
    let host = SilentHost::new();
    let dest = tempfile::tempdir().unwrap();
    let env = BTreeMap::new();
    let (_tx, rx) = tokio::sync::oneshot::channel();
    let (target, silent) = (dest.path().join("app"), |_: &str| {});
    let processes = tokio::select! {
        ended = clone_full(&host.url, &target, &env, &silent, rx) => panic!("{ended:?}"),
        () = host.reached() => host.processes(),
    };
    // SAFETY: a plain system call.
    let ours = unsafe { libc::getpgrp() };
    assert!(
        processes.iter().all(|(group, _)| *group == ours),
        "{ours}: {processes:?}"
    );
}
