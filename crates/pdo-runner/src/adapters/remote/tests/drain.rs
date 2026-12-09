//! A provided Runner that drains (ADR-0133): no Run is placed there; a
//! Drain on its stop signal is lifted once its provider names it and a new
//! Instance of it answers; a Drain its provider asked never is.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use pdo_extension_api::{Assignment, AssignmentRequest, DrainCause, DrainReport, RunnerId};

use super::fake::*;
use crate::application::registry::{Placed, DRAIN_WALK_PAUSE};

const RUN: &str = "20261130-000010-abc0010";

#[tokio::test(flavor = "multi_thread")]
async fn a_run_given_to_a_runner_that_drains_waits_saying_so() {
    let w = world();
    let a = RunnerId::new("A");
    w.registry.start_drain(&a, DrainCause::Signal);
    *w.end.answer.lock().unwrap() = Some(Assignment::Runner(a.clone()));
    let Placed::Waits(Some(why)) = w
        .registry
        .assign(&AssignmentRequest::new("d"), w.repo.path())
    else {
        panic!("a Run given to a Runner that drains waits, saying why");
    };
    assert!(why.contains("drains"), "{why}");
    assert!(w.registry.provided_for("d").is_none());
}

/// A Run on `r1`, its link opened by a process that says `instance`; then
/// `r1` drains for `cause`.
async fn drains_as(w: &World, instance: Option<&str>, cause: DrainCause) -> RunnerId {
    let r1 = RunnerId::new("r1");
    *w.end.instance.lock().unwrap() = instance.map(String::from);
    assigned(w, RUN);
    assert_eq!(linked(w).await.as_deref(), instance);
    w.registry.start_drain(&r1, cause);
    r1
}

/// The Instance the link of `r1` says, opened if none is.
async fn linked(w: &World) -> Option<String> {
    let provided = w.registry.provided_for(RUN).unwrap();
    tokio::task::spawn_blocking(move || provided.instance())
        .await
        .unwrap()
}

/// The process of `r1` stops; the next one to link says `instance`.
fn restarts_as(w: &World, instance: &str) {
    w.end.close_link();
    *w.end.instance.lock().unwrap() = Some(instance.into());
}

/// Where a new Run `run_id` goes, asked off the runtime's workers.
async fn placed(w: &World, run_id: &str) -> Placed {
    let (registry, repo, run) = (
        w.registry.clone(),
        w.repo.path().to_path_buf(),
        run_id.to_string(),
    );
    tokio::task::spawn_blocking(move || registry.assign(&AssignmentRequest::new(run), &repo))
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_drained_on_its_stop_signal_takes_runs_once_a_new_instance_answers() {
    let w = world();
    let r1 = drains_as(&w, Some("first"), DrainCause::Signal).await;
    let lifts = Arc::new(AtomicUsize::new(0));
    let counted = lifts.clone();
    w.registry.on_drain_lifted(Arc::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
    }));
    assert!(matches!(placed(&w, "a").await, Placed::Waits(Some(_))));
    assert!(w.registry.drain_walk_pause().is_some(), "the walks pause");

    restarts_as(&w, "second");
    let Placed::On(affectation) = placed(&w, "b").await else {
        panic!("a Runner back as a new process takes the Run");
    };
    assert_eq!(affectation.runner, Some(r1.clone()));
    assert!(!w.registry.is_draining(&r1));
    assert_eq!(*w.end.lifted.lock().unwrap(), vec![r1]);
    assert_eq!(lifts.load(Ordering::SeqCst), 1, "the waiting Runs walked");
    assert_eq!(w.registry.drain_walk_pause(), None, "its pause is over");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_same_instance_linked_again_keeps_its_drain_on_its_stop_signal() {
    let w = world();
    let r1 = drains_as(&w, Some("first"), DrainCause::Signal).await;
    // A cut, not a restart: the same process links again.
    restarts_as(&w, "first");
    assert!(matches!(placed(&w, "a").await, Placed::Waits(Some(_))));
    assert!(w.registry.is_draining(&r1));
    // Gone, and nothing links: it still drains.
    w.end.close_link();
    *w.end.reachable.lock().unwrap() = false;
    assert!(matches!(placed(&w, "b").await, Placed::Waits(Some(_))));
    assert!(w.registry.is_draining(&r1));
    assert!(w.end.lifted.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_drain_its_provider_asked_is_never_lifted_by_a_new_instance() {
    let w = world();
    let r1 = drains_as(&w, Some("first"), DrainCause::Asked).await;
    restarts_as(&w, "second");
    assert!(matches!(placed(&w, "a").await, Placed::Waits(Some(_))));
    assert!(w.registry.is_draining(&r1));

    // A stop signal of that new process during it, which it announces on
    // its link: the asked Drain still holds the Runner.
    assert_eq!(linked(&w).await.as_deref(), Some("second"));
    w.registry.start_drain(&r1, DrainCause::Signal);
    restarts_as(&w, "third");
    assert!(matches!(placed(&w, "b").await, Placed::Waits(Some(_))));
    // Once the asked Drain ends, the new process lifts the one on the signal.
    w.registry
        .end_drain(&r1, DrainCause::Asked, &DrainReport::default());
    assert!(w.registry.is_draining(&r1), "the signal's Drain stays");
    assert!(matches!(placed(&w, "c").await, Placed::On(_)));
    assert!(!w.registry.is_draining(&r1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_drain_its_provider_asked_ends_with_it() {
    let w = world();
    let r1 = drains_as(&w, Some("first"), DrainCause::Asked).await;
    w.registry
        .end_drain(&r1, DrainCause::Asked, &DrainReport::default());
    assert!(!w.registry.is_draining(&r1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_that_says_no_instance_drains_until_it_is_lost() {
    let w = world();
    let r1 = drains_as(&w, None, DrainCause::Signal).await;
    restarts_as(&w, "second");
    assert!(matches!(placed(&w, "a").await, Placed::Waits(Some(_))));
    w.registry.mark_lost(&r1, "gone");
    assert!(!w.registry.is_draining(&r1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_overruled_for_a_drain_is_warned_once_and_pauses_the_walks_a_moment() {
    let w = world();
    let r1 = drains_as(&w, Some("first"), DrainCause::Signal).await;
    assert_eq!(w.registry.drain_walk_pause(), None);
    let _ = placed(&w, "a").await;
    let pause = w.registry.drain_walk_pause().expect("the walks pause");
    assert!(pause <= DRAIN_WALK_PAUSE);
    tokio::time::sleep(DRAIN_WALK_PAUSE).await;
    assert_eq!(w.registry.drain_walk_pause(), None);
    // Asked again: no second warning for it, one for another Run.
    let registry = w.registry.clone();
    let firsts = tokio::task::spawn_blocking(move || {
        [
            registry.overrule_for_drain("a", &r1),
            registry.overrule_for_drain("b", &r1),
        ]
    })
    .await
    .unwrap();
    assert_eq!(firsts, [false, true]);
    // One walk put off at a time.
    assert!(w.registry.put_off_walk());
    assert!(!w.registry.put_off_walk());
    w.registry.walk_goes();
    assert!(w.registry.put_off_walk());
}
