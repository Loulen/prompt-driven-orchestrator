//! The size of a terminal opened while its session launches: the browser's
//! last one, even sent as the terminal opens (CORE-727).

use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use pdo_session::application::ports::{RemoteTerminal, RemoteTerminals};

use super::fake::*;
use crate::application::Runner;
use crate::domain::contract::{RunnerRequest, ToRunner};

const RUN: &str = "20261230-000001-abc0001";
const SESSION: &str = "pdo-20261230-000001-abc0001-n-iter-1";

/// The sizes the Runner was told behind the opening of the terminal.
fn resizes(end: &FakeEnd) -> Vec<(u16, u16)> {
    let others = end.others.lock().unwrap();
    others
        .iter()
        .filter_map(|m| match m {
            ToRunner::TerminalResize { cols, rows, .. } => Some((*cols, *rows)),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_size_sent_as_the_terminal_opens_reaches_the_runner_after_the_open() {
    let w = world_timed(crate::adapters::remote::RemoteTimeouts::default());
    assigned(&w, RUN);
    let terminal: Arc<Mutex<Option<Arc<RemoteTerminal>>>> = Arc::default();
    // What the Runner was told before the open, once it is there.
    let (opened, told_before) = mpsc::channel();
    let opened = Mutex::new(opened);
    let (registry, end) = (w.registry.clone(), Arc::downgrade(&w.end));
    *w.end.on_request.lock().unwrap() = Some(Arc::new(move |request| match request {
        // The browser opens the terminal while the session launches.
        RunnerRequest::LaunchNode(_) => {
            let opening = registry.open(SESSION, 80, 24).expect("a remote terminal");
            *terminal.lock().unwrap() = Some(Arc::new(opening));
        }
        // It sends its size once the open was written, before it is received.
        RunnerRequest::TerminalOpen { .. } => {
            let terminal = terminal.lock().unwrap().clone().expect("opened");
            let (resized, done) = mpsc::channel();
            std::thread::spawn(move || {
                (terminal.resize)(58, 13);
                let _ = resized.send(());
            });
            let _ = done.recv_timeout(Duration::from_millis(300));
            let end = end.upgrade().expect("the fake Runner");
            let _ = opened.lock().unwrap().send(resizes(&end));
        }
        _ => {}
    }));
    let wt = w.repo.path().join(".pdo/runs").join(RUN).join("worktree");
    let (registry, cmd) = (w.registry.clone(), command(RUN, wt, "go".into()));
    let before = tokio::task::spawn_blocking(move || {
        registry.launch_node(&cmd).unwrap();
        told_before.recv_timeout(Duration::from_secs(10))
    })
    .await
    .unwrap()
    .expect("the terminal opens once its session is launched");
    assert_eq!(before, [], "a size the Runner has no terminal for is lost");

    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while resizes(&w.end) != [(58, 13)] {
        assert!(
            std::time::Instant::now() < deadline,
            "{:?}",
            resizes(&w.end)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
