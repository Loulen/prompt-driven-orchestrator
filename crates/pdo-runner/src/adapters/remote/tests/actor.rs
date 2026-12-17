//! The actor of a Run on a provided Runner survives what rebuilds the
//! daemon's knowledge of it: a daemon restart restoring it, a lost Runner
//! reached again holding it. Its git operations keep asking the credentials
//! of its creator.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use pdo_extension_api::{Actor, AssignmentRequest, RunnerId};
use pdo_kernel::extension_host::GitCredentials;

use super::fake::*;
use crate::application::registry::HeldRun;
use crate::application::relay::NetworkGit;

const RUN: &str = "20261217-000001-abc0001";

/// A `NetworkGit` recording the actor of every credentials asked.
#[derive(Default)]
struct SeenActors(Mutex<Vec<Option<Actor>>>);

impl SeenActors {
    fn last(&self) -> Option<Option<Actor>> {
        self.0.lock().unwrap().last().cloned()
    }
}

impl NetworkGit for SeenActors {
    fn credentials(&self, _url: &str, actor: Option<&Actor>, _clone: bool) -> GitCredentials {
        self.0.lock().unwrap().push(actor.cloned());
        GitCredentials::daemon()
    }
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "iam".into(),
        id: "alice".into(),
    }
}

fn workspace() -> PathBuf {
    PathBuf::from("/runner").join(RUN)
}

/// The actor the next fetch of the Run's mirror asks credentials for.
fn fetch_actor(w: &World, seen: &SeenActors) -> Option<Option<Actor>> {
    seen.0.lock().unwrap().clear();
    let _ = w.registry.reset_mirror(RUN, w.repo.path());
    seen.last()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restored_run_asks_git_credentials_for_its_creator() {
    let seen = Arc::new(SeenActors::default());
    let before = world_with_git(seen.clone());
    let mut request = AssignmentRequest::new(RUN);
    request.actor = Some(alice());
    before.registry.assign(&request, before.repo.path());
    assert_eq!(fetch_actor(&before, &seen), Some(Some(alice())));

    // The daemon restarts: a fresh registry restores the Run from its journal.
    let after = world_with_git(seen.clone());
    let r1 = RunnerId::new("r1");
    let repo = after.repo.path();
    after
        .registry
        .restore(RUN, &r1, repo, &workspace(), Some(alice()));
    assert_eq!(fetch_actor(&after, &seen), Some(Some(alice())));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_without_creator_restored_keeps_the_local_operator() {
    let seen = Arc::new(SeenActors::default());
    let w = world_with_git(seen.clone());
    let r1 = RunnerId::new("r1");
    w.registry
        .restore(RUN, &r1, w.repo.path(), &workspace(), None);
    assert_eq!(fetch_actor(&w, &seen), Some(None));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restore_without_actor_keeps_the_adopted_one() {
    let seen = Arc::new(SeenActors::default());
    let w = world_with_git(seen.clone());
    let mut request = AssignmentRequest::new(RUN);
    request.actor = Some(alice());
    w.registry.assign(&request, w.repo.path());
    let r1 = RunnerId::new("r1");
    w.registry
        .restore(RUN, &r1, w.repo.path(), &workspace(), None);
    assert_eq!(fetch_actor(&w, &seen), Some(Some(alice())));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_runner_reached_again_keeps_the_creator_of_its_runs() {
    let seen = Arc::new(SeenActors::default());
    let w = world_with_git(seen.clone());
    assigned(&w, RUN);
    let r1 = RunnerId::new("r1");
    w.registry.mark_lost(&r1, "presumed lost");

    let held = vec![HeldRun {
        run_id: RUN.to_string(),
        daemon_root: w.repo.path().to_path_buf(),
        workspace_root: workspace(),
        actor: Some(alice()),
    }];
    let registry = w.registry.clone();
    let id = r1.clone();
    tokio::task::spawn_blocking(move || registry.reach_again(&id, &held))
        .await
        .unwrap()
        .unwrap();
    assert!(!w.registry.is_lost(&r1));
    assert_eq!(fetch_actor(&w, &seen), Some(Some(alice())));
}
