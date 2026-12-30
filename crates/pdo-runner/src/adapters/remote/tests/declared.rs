//! What a provided Runner declares at the opening of a link (CORE-502): the
//! sessions still alive there reach the decision side, with the Runner that
//! declared them; a Runner declared lost is reached again only once its link
//! opens.

use std::path::PathBuf;

use pdo_extension_api::RunnerId;

use super::fake::*;
use crate::application::registry::HeldRun;
use crate::application::relay::RunOwner;
use crate::domain::contract::{DeclaredSession, SESSIONS_DECLARED_REVISION};

const RUN: &str = "20261209-000001-abc0001";

fn declared(iter: i64, attempt: Option<u32>) -> DeclaredSession {
    DeclaredSession {
        session: format!("pdo-{RUN}-w-iter-{iter}"),
        run_id: RUN.into(),
        node_id: "w".into(),
        iter,
        attempt,
    }
}

fn run_on_runner() -> Vec<HeldRun> {
    vec![HeldRun {
        run_id: RUN.to_string(),
        daemon_root: PathBuf::from("/daemon"),
        workspace_root: PathBuf::from("/runner").join(RUN),
        owner: RunOwner::default(),
    }]
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sessions_a_runner_declares_at_the_opening_of_its_link_reach_the_decision_side() {
    let mut w = world();
    *w.end.revision.lock().unwrap() = SESSIONS_DECLARED_REVISION;
    *w.end.declares.lock().unwrap() = vec![declared(1, Some(2)), declared(2, None)];
    assigned(&w, RUN);
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        registry.reach_again(&RunnerId::new("r1"), &run_on_runner())
    })
    .await
    .unwrap()
    .unwrap();

    let declaration = w.declared.recv().await.unwrap();
    assert_eq!(declaration.runner, RunnerId::new("r1"));
    assert_eq!(
        declaration.sessions,
        vec![declared(1, Some(2)), declared(2, None)]
    );
    // A link already open opens nothing again: nothing more is declared.
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        registry.reach_again(&RunnerId::new("r1"), &run_on_runner())
    })
    .await
    .unwrap()
    .unwrap();
    assert!(w.declared.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_that_declares_nothing_hands_nothing() {
    let mut w = world();
    assigned(&w, RUN);
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        registry.reach_again(&RunnerId::new("r1"), &run_on_runner())
    })
    .await
    .unwrap()
    .unwrap();
    assert!(w.declared.try_recv().is_err());
}

/// Sessions a peer declares without having negotiated revision 5 are not
/// ruled on: nothing of a later revision reaches a peer that says less.
#[tokio::test(flavor = "multi_thread")]
async fn sessions_declared_below_their_revision_hand_nothing() {
    let mut w = world();
    *w.end.revision.lock().unwrap() = SESSIONS_DECLARED_REVISION - 1;
    *w.end.declares.lock().unwrap() = vec![declared(1, Some(1))];
    assigned(&w, RUN);
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        registry.reach_again(&RunnerId::new("r1"), &run_on_runner())
    })
    .await
    .unwrap()
    .unwrap();
    assert!(w.declared.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_runner_is_reached_again_once_its_link_opens_and_stays_lost_otherwise() {
    let mut w = world();
    assigned(&w, RUN);
    let r1 = RunnerId::new("r1");
    w.registry.mark_lost(&r1, "presumed lost");
    assert_eq!(w.registry.lost_runners(), vec![r1.clone()]);

    // Not back yet: it stays lost, and nothing is declared.
    *w.end.reachable.lock().unwrap() = false;
    let registry = w.registry.clone();
    let id = r1.clone();
    let refused = tokio::task::spawn_blocking(move || registry.reach_again(&id, &run_on_runner()))
        .await
        .unwrap();
    assert!(refused.is_err());
    assert!(w.registry.is_lost(&r1));
    assert!(w.declared.try_recv().is_err());

    // Back: a fresh end replaces the lost one, holding the Run, and what it
    // declares reaches the decision side with it.
    *w.end.reachable.lock().unwrap() = true;
    *w.end.revision.lock().unwrap() = SESSIONS_DECLARED_REVISION;
    *w.end.declares.lock().unwrap() = vec![declared(1, Some(1))];
    let registry = w.registry.clone();
    let id = r1.clone();
    tokio::task::spawn_blocking(move || registry.reach_again(&id, &run_on_runner()))
        .await
        .unwrap()
        .unwrap();
    assert!(!w.registry.is_lost(&r1));
    assert!(w.registry.lost_runners().is_empty());
    assert_eq!(
        w.registry.workspace_root(RUN),
        Some(PathBuf::from("/runner").join(RUN))
    );
    let declaration = w.declared.recv().await.unwrap();
    assert_eq!(declaration.sessions, vec![declared(1, Some(1))]);
    assert!(!declaration.on.is_lost());
}
