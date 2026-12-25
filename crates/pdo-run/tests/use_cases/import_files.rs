//! `ImportFiles` on a provided Runner that cannot be reached, and on the
//! embedded one: what is refused, what stays on the daemon.

use std::path::PathBuf;
use std::sync::Arc;

use pdo_kernel::Actor;
use pdo_run::application::import_files::{ImportError, ImportFile, ImportedFile};
use pdo_run::domain::event::EventKind;
use pdo_runner::domain::seed_batches::MAX_SHIPPED_BYTES;

use crate::affectation_actor::{assigned_run, world_seeing, SeenActors};
use crate::fakes::*;

const RUN: &str = crate::affectation_actor::RUN;

fn file(name: &str, len: usize) -> ImportFile {
    ImportFile {
        name: name.into(),
        data: vec![7; len],
    }
}

/// A world whose Run is on a Runner that cannot be reached, `worker` running.
async fn on_an_unreachable_runner() -> World {
    let (w, _) = world_seeing(&Arc::new(SeenActors::default()));
    assigned_run(&w, None).await;
    w.runs
        .append_event()
        .execute(&event(RUN, EventKind::NodeStarted, Some("worker")))
        .await
        .unwrap();
    w.runs.load_assignments().await.unwrap();
    w
}

async fn import(w: &World, files: Vec<ImportFile>) -> Result<Vec<ImportedFile>, ImportError> {
    let actor = Actor::LocalOperator;
    let target = w.runs.import_target(&actor, RUN, "worker", None).await?;
    w.runs.import_files(&target, files).await
}

fn attachments(w: &World) -> PathBuf {
    worktree(w, RUN).join(".pdo/artifacts/_attachments")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_runner_that_cannot_be_reached_refuses_the_import_and_nothing_stays() {
    let w = on_an_unreachable_runner().await;
    let refused = import(&w, vec![file("a.png", 3)]).await.unwrap_err();
    let ImportError::RunnerDidNotTake { runner, cause } = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(runner, "r1");
    assert!(cause.contains("unreachable"), "{cause}");
    assert!(!attachments(&w).exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_import_keeps_the_files_of_the_others() {
    let w = on_an_unreachable_runner().await;
    let other = attachments(&w).join("second/kept.txt");
    std::fs::create_dir_all(other.parent().unwrap()).unwrap();
    std::fs::write(&other, "kept").unwrap();

    import(&w, vec![file("a.png", 3)]).await.unwrap_err();

    assert!(other.exists());
    assert!(!attachments(&w).join("worker").exists());
    assert!(
        attachments(&w).join(".gitignore").exists(),
        "still out of git"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_over_the_limit_of_the_link_is_refused_before_the_runner_is_asked() {
    let w = on_an_unreachable_runner().await;
    let over = MAX_SHIPPED_BYTES as usize + 1;
    let refused = import(&w, vec![file("a.png", 3), file("big.mp4", over)]).await;
    assert_eq!(
        refused.unwrap_err(),
        ImportError::FileTooLargeForRunner {
            file: "big.mp4".into(),
            runner: "r1".into(),
        }
    );
    assert!(!attachments(&w).exists());
}
