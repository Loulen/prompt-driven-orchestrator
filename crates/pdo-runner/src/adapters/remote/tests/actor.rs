//! The owner of a Run on a provided Runner, its creator and its Projet,
//! survives what rebuilds the daemon's knowledge of it: a daemon restart
//! restoring it, a lost Runner reached again holding it. Its git operations
//! keep asking the credentials of that creator in that Projet.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pdo_extension_api::{Actor, AssignmentRequest, RunnerId};
use pdo_kernel::extension_host::{GitAddress, GitCredentials};

use super::fake::*;
use crate::application::registry::{FormerRunner, HeldRun};
use crate::application::relay::{NetworkGit, RunOwner};

const RUN: &str = "20261217-000001-abc0001";

/// A `NetworkGit` recording the owner of every credentials asked.
#[derive(Default)]
struct SeenOwners(Mutex<Vec<RunOwner>>);

impl SeenOwners {
    fn last(&self) -> Option<RunOwner> {
        self.0.lock().unwrap().last().cloned()
    }
}

impl NetworkGit for SeenOwners {
    fn credentials(
        &self,
        _: &str,
        _: &GitAddress,
        owner: &RunOwner,
        _clone: bool,
    ) -> GitCredentials {
        self.0.lock().unwrap().push(owner.clone());
        GitCredentials::daemon()
    }
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "iam".into(),
        id: "alice".into(),
    }
}

/// A Run Alice launched in the Projet `payments`.
fn alices() -> RunOwner {
    RunOwner {
        actor: Some(alice()),
        project: Some("payments".into()),
    }
}

/// The Affectation asked for that Run.
fn alices_request() -> AssignmentRequest {
    AssignmentRequest::new(RUN)
        .by(Some(alice()))
        .in_project(Some("payments".into()))
}

fn workspace() -> PathBuf {
    PathBuf::from("/runner").join(RUN)
}

/// The owner the next fetch of the Run's mirror asks credentials for.
fn fetch_owner(w: &World, seen: &SeenOwners) -> Option<RunOwner> {
    seen.0.lock().unwrap().clear();
    let _ = w.registry.reset_mirror(RUN, w.repo.path());
    seen.last()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restored_run_asks_git_credentials_for_its_creator_in_its_project() {
    let seen = Arc::new(SeenOwners::default());
    let before = world_with_git(seen.clone());
    before
        .registry
        .assign(&alices_request(), before.repo.path());
    assert_eq!(fetch_owner(&before, &seen), Some(alices()));

    // The daemon restarts: a fresh registry restores the Run from its journal.
    let after = world_with_git(seen.clone());
    let r1 = RunnerId::new("r1");
    let repo = after.repo.path();
    after
        .registry
        .restore(RUN, &r1, repo, &workspace(), alices());
    assert_eq!(fetch_owner(&after, &seen), Some(alices()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_without_creator_restored_keeps_the_local_operator() {
    let seen = Arc::new(SeenOwners::default());
    let w = world_with_git(seen.clone());
    let r1 = RunnerId::new("r1");
    w.registry
        .restore(RUN, &r1, w.repo.path(), &workspace(), RunOwner::default());
    assert_eq!(fetch_owner(&w, &seen), Some(RunOwner::default()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_without_owner_keeps_the_adopted_one() {
    let seen = Arc::new(SeenOwners::default());
    let w = world_with_git(seen.clone());
    w.registry.assign(&alices_request(), w.repo.path());
    let r1 = RunnerId::new("r1");
    w.registry
        .restore(RUN, &r1, w.repo.path(), &workspace(), RunOwner::default());
    assert_eq!(fetch_owner(&w, &seen), Some(alices()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_runner_reached_again_keeps_the_owner_of_its_runs() {
    let seen = Arc::new(SeenOwners::default());
    let w = world_with_git(seen.clone());
    assigned(&w, RUN);
    let r1 = RunnerId::new("r1");
    w.registry.mark_lost(&r1, "presumed lost");

    let held = vec![HeldRun {
        run_id: RUN.to_string(),
        daemon_root: w.repo.path().to_path_buf(),
        workspace_root: workspace(),
        owner: alices(),
    }];
    let registry = w.registry.clone();
    let id = r1.clone();
    tokio::task::spawn_blocking(move || registry.reach_again(&id, &held))
        .await
        .unwrap()
        .unwrap();
    assert!(!w.registry.is_lost(&r1));
    assert_eq!(fetch_owner(&w, &seen), Some(alices()));
}

/// Set aside, a Run is forgotten by the Runner it left with its Affectation:
/// its Point de reprise, restored on the daemon's machine or deleted, is still
/// reached with the credentials of its creator.
#[tokio::test(flavor = "multi_thread")]
async fn a_run_that_left_its_runner_has_its_resume_point_reached_for_its_creator() {
    let seen = Arc::new(SeenOwners::default());
    let w = world_with_git(seen.clone());
    w.registry.assign(&alices_request(), w.repo.path());
    w.registry.forget(RUN);
    seen.0.lock().unwrap().clear();

    let former = FormerRunner {
        id: RunnerId::new("r1"),
        owner: alices(),
        repo: w.repo.path().to_path_buf(),
    };
    let refs = [format!("refs/pdo/runs/{RUN}/n/shared")];
    let restored = w
        .registry
        .restore_resume_point(RUN, w.repo.path(), &refs, Some(&former));
    assert!(restored.is_err(), "its remote was asked: {restored:?}");
    let deleted = w.registry.delete_resume_points(RUN, &former);
    assert!(deleted.is_err(), "its remote was asked: {deleted:?}");
    assert_eq!(*seen.0.lock().unwrap(), [alices(), alices()]);
}
