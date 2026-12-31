//! Between the opening of a link and the first report of the Runner's
//! sessions on it (`SessionsProbe`), the daemon knows nothing of them but what
//! the Welcome declared: none is dead (CORE-737). The daemon just restarted:
//! its cache of probes is empty.

use std::path::PathBuf;
use std::time::Duration;

use pdo_extension_api::RunnerId;

use super::fake::*;
use crate::adapters::remote::RemoteTimeouts;
use crate::application::registry::HeldRun;
use crate::application::relay::RunOwner;
use crate::application::sessions::Sessions;
use crate::domain::contract::{
    DeclaredSession, FromRunner, RunnerEvent, Sequenced, SessionProbe, SESSIONS_DECLARED_REVISION,
};

const RUN: &str = "20261230-000002-abc0002";
const SESSION: &str = "pdo-20261230-000002-abc0002-w-iter-1";

fn event(event: RunnerEvent) -> FromRunner {
    FromRunner::Event(Sequenced { seq: 9, event })
}

fn report(sessions: Vec<SessionProbe>) -> FromRunner {
    event(RunnerEvent::SessionsProbe {
        sessions,
        host: None,
    })
}

/// The Run on its Runner, whose Welcome declares [`SESSION`] live when
/// `declared`, the link just opened: no event came on it yet.
async fn linked(w: World, declared: bool) -> World {
    *w.end.revision.lock().unwrap() = SESSIONS_DECLARED_REVISION;
    if declared {
        *w.end.declares.lock().unwrap() = vec![DeclaredSession {
            session: SESSION.into(),
            run_id: RUN.into(),
            node_id: "w".into(),
            iter: 1,
            attempt: Some(1),
        }];
    }
    assigned(&w, RUN);
    assert!(w.registry.session_alive(SESSION), "no link yet: unknown");
    let registry = w.registry.clone();
    let held = vec![HeldRun {
        run_id: RUN.to_string(),
        daemon_root: PathBuf::from("/daemon"),
        workspace_root: PathBuf::from("/runner").join(RUN),
        owner: RunOwner::default(),
    }];
    tokio::task::spawn_blocking(move || registry.reach_again(&RunnerId::new("r1"), &held))
        .await
        .unwrap()
        .unwrap();
    w
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_the_welcome_declares_is_not_dead_before_the_first_report() {
    let mut w = linked(world_timed(RemoteTimeouts::default()), true).await;
    let declared = w.declared.recv().await.unwrap().sessions;
    assert_eq!(declared[0].session, SESSION, "declared live");
    assert!(
        w.registry.session_alive(SESSION),
        "declared live in the Welcome, no report yet: read as dead"
    );
    assert!(!w.registry.session_dead(SESSION));
}

/// A Runner before revision 5 declares nothing: unknown is not a death. Nor
/// is it alive: a Pipeline Manager never started there would read as up.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_no_welcome_declares_is_unknown_before_the_first_report() {
    let w = linked(world_timed(RemoteTimeouts::default()), false).await;
    assert!(
        !w.registry.session_dead(SESSION),
        "no report yet: read as dead"
    );
    assert!(!w.registry.session_alive(SESSION), "nothing says it lives");
}

/// The heartbeat alone, once what the opening said of the freshness is past
/// (300 ms here): the same gap, whatever the opening does.
#[tokio::test(flavor = "multi_thread")]
async fn a_bare_heartbeat_before_the_first_report_makes_no_session_dead() {
    let w = linked(world(), true).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(w.registry.session_alive(SESSION), "no beat: unknown");
    w.end.send_from_runner(event(RunnerEvent::Heartbeat));
    assert!(
        !w.registry.session_dead(SESSION),
        "a heartbeat says nothing of the sessions: read as dead"
    );
    assert!(w.registry.session_alive(SESSION), "declared by the Welcome");
}

/// Control: the first report settles it, either way.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_report_says_which_sessions_live() {
    let w = linked(world_timed(RemoteTimeouts::default()), true).await;
    w.end.send_from_runner(report(vec![SessionProbe {
        session: SESSION.into(),
        alive: true,
        last_output_ms: None,
        closed_ms: None,
    }]));
    assert!(w.registry.session_alive(SESSION));
    assert!(!w.registry.session_dead(SESSION));
    w.end.send_from_runner(report(vec![]));
    assert!(!w.registry.session_alive(SESSION), "gone from the report");
    assert!(w.registry.session_dead(SESSION), "gone from the report");
}
