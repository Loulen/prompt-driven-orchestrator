//! The versions of the harnesses a provided Runner declares (revision 10):
//! its Welcome's at the opening of each link, replaced by each event; none
//! from a Runner that declares nothing.

use std::collections::BTreeMap;

use pdo_extension_api::RunnerId;

use super::fake::*;
use crate::domain::contract::{
    FromRunner, HarnessVersions, RunnerEvent, Sequenced, HARNESS_VERSIONS_REVISION,
    PROTOCOL_REVISION,
};

const RUN: &str = "20261222-000001-abc0001";

fn versions(pairs: &[(&str, &str)]) -> HarnessVersions {
    pairs
        .iter()
        .map(|(h, v)| (h.to_string(), v.to_string()))
        .collect()
}

/// Open the link to the Runner of `RUN` (a purge goes through it).
async fn link(w: &World) {
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || registry.provided_for(RUN).unwrap().purge_caches(RUN))
        .await
        .unwrap();
}

fn declare(w: &World, seq: u64, harnesses: HarnessVersions) {
    w.end.send_from_runner(FromRunner::Event(Sequenced {
        seq,
        event: RunnerEvent::HarnessVersions { harnesses },
    }));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_versions_a_runner_declares_at_the_opening_are_kept_then_replaced_by_its_events() {
    let w = world();
    *w.end.revision.lock().unwrap() = PROTOCOL_REVISION;
    let first = versions(&[("claude", "2.1.333"), ("pi", "0.85.1")]);
    *w.end.harnesses.lock().unwrap() = Some(first.clone());
    assigned(&w, RUN);
    link(&w).await;
    let r1 = RunnerId::new("r1");
    assert_eq!(
        w.registry.provided_harness_versions(),
        BTreeMap::from([(r1.clone(), first)])
    );

    let updated = versions(&[("claude", "2.1.355")]);
    declare(&w, 7, updated.clone());
    assert_eq!(
        w.registry.provided_harness_versions().get(&r1),
        Some(&updated),
        "a new declaration replaces the old one whole"
    );

    // Lost, its last declaration stays readable.
    w.registry.mark_lost(&r1, "gone");
    assert_eq!(
        w.registry.provided_harness_versions().get(&r1),
        Some(&updated)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_that_declares_nothing_has_no_versions_and_no_error() {
    let w = world();
    *w.end.revision.lock().unwrap() = PROTOCOL_REVISION;
    assigned(&w, RUN);
    link(&w).await;
    assert!(w.registry.provided_harness_versions().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_below_revision_10_declares_none_whatever_its_welcome_carries() {
    let w = world();
    *w.end.revision.lock().unwrap() = HARNESS_VERSIONS_REVISION - 1;
    *w.end.harnesses.lock().unwrap() = Some(versions(&[("claude", "2.1.355")]));
    assigned(&w, RUN);
    link(&w).await;
    assert!(w.registry.provided_harness_versions().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_link_declares_anew_and_an_older_process_clears_what_the_previous_said() {
    let w = world();
    *w.end.revision.lock().unwrap() = PROTOCOL_REVISION;
    *w.end.harnesses.lock().unwrap() = Some(versions(&[("claude", "2.1.355")]));
    assigned(&w, RUN);
    link(&w).await;
    assert_eq!(w.registry.provided_harness_versions().len(), 1);
    // The Runner comes back as a process of an earlier revision.
    w.end.close_link();
    *w.end.revision.lock().unwrap() = HARNESS_VERSIONS_REVISION - 1;
    link(&w).await;
    assert!(
        w.registry.provided_harness_versions().is_empty(),
        "nothing of the previous process is shown as declared"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn an_event_sent_while_the_link_opens_is_not_replaced_by_its_older_welcome() {
    let w = world();
    *w.end.revision.lock().unwrap() = PROTOCOL_REVISION;
    *w.end.harnesses.lock().unwrap() = Some(versions(&[("claude", "2.1.333")]));
    *w.end.declares_on_hello.lock().unwrap() = Some(versions(&[("claude", "2.1.355")]));
    assigned(&w, RUN);
    link(&w).await;
    assert_eq!(
        w.registry
            .provided_harness_versions()
            .get(&RunnerId::new("r1")),
        Some(&versions(&[("claude", "2.1.355")]))
    );
}
