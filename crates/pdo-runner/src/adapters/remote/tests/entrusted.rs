//! The Runs a provided Runner is told it is entrusted (ADR-0136): its
//! Affectations, each live or ended, when its link opens, whenever one of them
//! ends or is archived, and once a Run set aside from it runs again elsewhere;
//! never before the Affectations are loaded, nor to a Runner below revision 6.

use std::path::Path;

use pdo_extension_api::RunnerId;

use super::fake::*;
use crate::application::{Runner, RunnerRegistry};
use crate::domain::contract::{RunnerRequest, ENTRUSTED_RUNS_REVISION};
use crate::domain::end_of_run::{EntrustedRun, RunTidy};

const A: &str = "20261210-000001-abc0001";
const B: &str = "20261210-000002-abc0002";

/// Every list of entrusted Runs the fake Runner was told, in order.
fn lists(w: &World) -> Vec<Vec<EntrustedRun>> {
    w.end
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter_map(|r| match r {
            RunnerRequest::EntrustedRuns { runs } => Some(runs.clone()),
            _ => None,
        })
        .collect()
}

/// The end of `run`, tidied.
fn ends(registry: &RunnerRegistry, run: &str) {
    let stopping = registry.launch_gate().stop(run);
    registry.end_of_run(run, Path::new("/daemon/run"), RunTidy::Ended, stopping);
}

/// Open the link to `r1` (its inventory asks it).
async fn open_link(w: &World) {
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        let _ = registry.inventory(&[(
            crate::domain::contract::AttemptKey::new(A, "n", 1, 1),
            "s".into(),
        )]);
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_that_links_is_handed_to_the_decision_side_which_tells_it_its_runs() {
    let mut w = world();
    *w.end.revision.lock().unwrap() = ENTRUSTED_RUNS_REVISION;
    assigned(&w, A);
    assigned(&w, B);
    w.registry.mark_ended(A);
    w.registry.assignments_loaded();
    assert!(lists(&w).is_empty(), "no link open yet: nothing told");

    open_link(&w).await;
    // Declared nothing, handed all the same: the decision side tells it.
    let declaration = w.declared.recv().await.unwrap();
    assert!(declaration.sessions.is_empty());
    w.registry.entrust_on(&declaration.runner, &declaration.on);
    assert_eq!(
        lists(&w),
        vec![vec![EntrustedRun::ended(A), EntrustedRun::live(B)]]
    );

    // B ends, then A is archived: told each time.
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        ends(&registry, B);
        registry.forget_run(A);
    })
    .await
    .unwrap();
    let told = lists(&w);
    assert_eq!(
        told[1],
        vec![EntrustedRun::ended(A), EntrustedRun::ended(B)]
    );
    assert_eq!(told.last().unwrap(), &vec![EntrustedRun::ended(B)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_launches_again_is_live_again() {
    let w = world();
    *w.end.revision.lock().unwrap() = ENTRUSTED_RUNS_REVISION;
    assigned(&w, A);
    w.registry.assignments_loaded();
    let wt = w.repo.path().join(".pdo/runs").join(A).join("worktree");
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        ends(&registry, A);
        // Reopened: a node launches again.
        registry
            .launch_node(&command(A, wt, String::new()))
            .unwrap();
        registry.entrust(&RunnerId::new("r1"));
    })
    .await
    .unwrap();
    assert_eq!(
        lists(&w).last().unwrap(),
        &vec![EntrustedRun::live(A)],
        "{:?}",
        lists(&w)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_told_before_the_affectations_are_loaded_nor_to_an_older_runner() {
    let w = world();
    *w.end.revision.lock().unwrap() = ENTRUSTED_RUNS_REVISION;
    assigned(&w, A);
    open_link(&w).await;
    w.registry.entrust(&RunnerId::new("r1"));
    assert!(lists(&w).is_empty(), "the Affectations are not loaded yet");

    let older = world();
    *older.end.revision.lock().unwrap() = ENTRUSTED_RUNS_REVISION - 1;
    assigned(&older, A);
    older.registry.assignments_loaded();
    open_link(&older).await;
    older.registry.entrust(&RunnerId::new("r1"));
    assert!(lists(&older).is_empty(), "a Runner below revision 6");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_whose_journal_could_not_be_read_is_live_for_every_runner() {
    let w = world();
    assigned(&w, A);
    w.registry.mark_ended(A);
    // Unread at boot: wherever it is, no Runner tidies it.
    w.registry.mark_unread(A);
    w.registry.mark_unread(B);
    assert_eq!(
        w.registry.entrusted_to(&RunnerId::new("r1")),
        vec![EntrustedRun::live(A), EntrustedRun::live(B)]
    );
    let mut elsewhere = w.registry.entrusted_to(&RunnerId::new("r2"));
    elsewhere.sort_by(|a, b| a.run_id.cmp(&b.run_id));
    assert_eq!(
        elsewhere,
        vec![EntrustedRun::live(A), EntrustedRun::live(B)]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_set_aside_stays_live_on_the_runner_it_left_until_it_is_gone() {
    let w = world();
    let r1 = RunnerId::new("r1");
    assigned(&w, A);
    // Set aside (ADR-0133): its Affectation given back, its workspace kept
    // for a Reprise there.
    w.registry.set_aside_from(A, &r1);
    w.registry.record(A, None);
    assert_eq!(w.registry.entrusted_to(&r1), vec![EntrustedRun::live(A)]);
    assert!(w.registry.entrusted_to(&RunnerId::new("r2")).is_empty());

    // Resumed on another Runner: the one it left lets it go.
    w.registry.record(A, Some(RunnerId::new("r2")));
    assert!(w.registry.entrusted_to(&r1).is_empty());
    assert_eq!(
        w.registry.entrusted_to(&RunnerId::new("r2")),
        vec![EntrustedRun::live(A)]
    );

    // Set aside again, then archived: gone everywhere.
    w.registry.set_aside_from(A, &RunnerId::new("r2"));
    w.registry.record(A, None);
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || registry.forget_run(A))
        .await
        .unwrap();
    assert!(w.registry.entrusted_to(&RunnerId::new("r2")).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_runner_a_run_left_is_told_when_it_runs_ends_is_archived_or_is_set_aside_elsewhere() {
    let r2 = RunnerId::new("r2");
    for then in ["runs", "ends", "archived", "set aside"] {
        let w = world();
        *w.end.revision.lock().unwrap() = ENTRUSTED_RUNS_REVISION;
        assigned(&w, A);
        // Stays on `r1`: tells its lists from those of `r2`, which the same
        // fake end records.
        assigned(&w, B);
        open_link(&w).await;
        w.registry.assignments_loaded();
        w.registry.set_aside_from(A, &RunnerId::new("r1"));
        // Resumed on another one: `r1` still holds its workspace.
        w.registry.record(A, Some(r2.clone()));
        let (registry, elsewhere) = (w.registry.clone(), r2.clone());
        tokio::task::spawn_blocking(move || match then {
            "runs" => registry.runs_again(A),
            "ends" => ends(&registry, A),
            // Archived while it lives, without an end before.
            "archived" => registry.forget_run(A),
            _ => registry.set_aside_from(A, &elsewhere),
        })
        .await
        .unwrap();
        let without_it = vec![EntrustedRun::live(B)];
        let told = lists(&w);
        assert_eq!(
            told.iter().filter(|runs| **runs == without_it).count(),
            1,
            "{then}: `r1` told once that it holds it no more: {told:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_runs_again_is_only_entrusted_to_the_runner_it_is_on() {
    let r1 = RunnerId::new("r1");
    // Back on the Runner it left: that one keeps it, and is told nothing.
    let w = world();
    *w.end.revision.lock().unwrap() = ENTRUSTED_RUNS_REVISION;
    assigned(&w, A);
    open_link(&w).await;
    w.registry.assignments_loaded();
    let before = lists(&w).len();
    w.registry.set_aside_from(A, &r1);
    w.registry.runs_again(A);
    assert_eq!(lists(&w).len(), before, "{:?}", lists(&w));
    assert_eq!(w.registry.entrusted_to(&r1), vec![EntrustedRun::live(A)]);

    // On the embedded Runner: the one it left lets it go.
    w.registry.set_aside_from(A, &r1);
    w.registry.record(A, None);
    w.registry.runs_again(A);
    assert_eq!(lists(&w).last().unwrap(), &vec![]);
}

/// A node launched after the end of its Run was read: that end stops nothing.
#[tokio::test(flavor = "multi_thread")]
async fn the_end_of_a_run_launched_again_since_is_not_tidied() {
    let w = world();
    assigned(&w, A);
    let gate = w.registry.launch_gate();
    let ended_at = gate.moment();
    let wt = w.repo.path().join(".pdo/runs").join(A).join("worktree");
    let registry = w.registry.clone();
    tokio::task::spawn_blocking(move || {
        registry
            .launch_node(&command(A, wt, String::new()))
            .unwrap();
    })
    .await
    .unwrap();
    assert!(gate.stop_unless_launched(A, ended_at).is_none());
    assert!(gate.stop_unless_launched(B, ended_at).is_some());
    assert!(gate.stop_unless_launched(A, gate.moment()).is_some());
}
