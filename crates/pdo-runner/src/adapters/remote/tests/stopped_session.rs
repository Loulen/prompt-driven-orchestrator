//! A session the daemon stopped, and a report its Runner wrote before that
//! stop: read before the reply to the stop or after it, it does not bring the
//! session back (CORE-727).

use std::sync::Arc;

use super::fake::*;
use crate::adapters::remote::RemoteTimeouts;
use crate::application::registry::RunnerRegistry;
use crate::application::sessions::Sessions;
use crate::application::Runner;
use crate::domain::contract::{FromRunner, RunnerEvent, Sequenced, SessionProbe};

const RUN: &str = "20261230-000001-abc0001";
const SESSION: &str = "pdo-20261230-000001-abc0001-n-iter-1";

/// Every gesture of the daemon that stops a session.
#[derive(Debug, Clone, Copy)]
enum Stop {
    /// A Restart.
    Node,
    /// The Pipeline Manager's.
    Session,
    Reap,
}

const STOPS: [Stop; 3] = [Stop::Node, Stop::Session, Stop::Reap];

fn alive_report() -> FromRunner {
    FromRunner::Event(Sequenced {
        seq: 9,
        event: RunnerEvent::SessionsProbe {
            sessions: vec![SessionProbe {
                session: SESSION.into(),
                alive: true,
                last_output_ms: None,
                closed_ms: None,
            }],
            host: None,
        },
    })
}

/// `w`, the session launched on its Runner.
async fn launched(w: World) -> World {
    assigned(&w, RUN);
    let wt = w.repo.path().join(".pdo/runs").join(RUN).join("worktree");
    let cmd = command(RUN, wt, "go".into());
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || registry.launch_node(&cmd))
        .await
        .unwrap()
        .unwrap();
    assert!(w.registry.session_alive(SESSION));
    w
}

async fn stop(w: &World, how: Stop) {
    let registry: Arc<RunnerRegistry> = w.registry.clone();
    let run_dir = w.repo.path().join(".pdo/runs").join(RUN);
    tokio::task::spawn_blocking(move || match how {
        Stop::Node => registry.kill_node_session(RUN, SESSION, false),
        Stop::Session => registry.kill_session(SESSION),
        Stop::Reap => {
            let reaped = registry.reap_node_session(&run_dir, RUN, "n", 1, false);
            assert_eq!(reaped, SESSION);
        }
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_read_before_the_reply_to_the_stop_does_not_bring_the_session_back() {
    for how in STOPS {
        let w = launched(world_timed(RemoteTimeouts::default())).await;
        *w.end.before_stop_reply.lock().unwrap() = Some(alive_report());
        stop(&w, how).await;
        assert!(
            w.end.before_stop_reply.lock().unwrap().is_none(),
            "{how:?}: the stop reached the Runner"
        );
        assert!(!w.registry.session_alive(SESSION), "{how:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_report_read_after_the_reply_to_the_stop_does_not_bring_the_session_back() {
    for how in STOPS {
        let w = launched(world_timed(RemoteTimeouts::default())).await;
        stop(&w, how).await;
        w.end.send_from_runner(alive_report());
        assert!(!w.registry.session_alive(SESSION), "{how:?}");
    }
}

/// The link drops the daemon's frames: the stop never reached the Runner,
/// whose session still runs. Takes the 10 s a gesture waits at least.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_the_runner_never_answered_leaves_the_session_alive() {
    let w = launched(world()).await;
    *w.end.drops.lock().unwrap() = true;
    stop(&w, Stop::Node).await;
    assert!(w.registry.session_alive(SESSION), "unknown is not a death");
    w.end.send_from_runner(alive_report());
    assert!(w.registry.session_alive(SESSION), "the Runner says it runs");
}
