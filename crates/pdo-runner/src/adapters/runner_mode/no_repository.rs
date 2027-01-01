//! A Run without a repository on this Runner (revision 12): nothing is cloned
//! nor pushed; the Run has its own folder under the root, at the place a
//! cloned Run has its run dir, so its tidy, its footprint and its *Purge des
//! caches* find it as they find a clone.

use std::path::{Path, PathBuf};

use anyhow::Context;
use pdo_workspace::domain::worktree_layout::default_run_dir;

use super::RunnerSide;
use crate::domain::contract::{Delivery, NodeEnded, NodeOutcome, RunnerEvent, Sequenced};
use crate::domain::contract::{PrepareRun, WireDeliver};
use crate::domain::placement::{plain_id, run_tree_at};

/// Make the folder of the Run under `root`: its run dir, with the `work/`
/// its nodes share. A folder already there keeps its files when the Run
/// never left this Runner ([`PrepareRun::keep_folder`]) and is emptied
/// otherwise. Its run dir, and whether it kept its files.
pub(super) fn make_folder(root: &Path, prepare: &PrepareRun) -> anyhow::Result<(PathBuf, bool)> {
    let run_id = &prepare.run_id;
    anyhow::ensure!(plain_id(run_id), "`{run_id}` names no Run");
    let workspace = root.join(run_id);
    let run_dir = default_run_dir(&workspace, run_id);
    let work = run_tree_at(&run_dir, run_id);
    let kept = prepare.keep_folder && work.is_dir();
    if !kept && workspace.exists() {
        std::fs::remove_dir_all(&workspace)
            .with_context(|| format!("empty the Run's folder {}", workspace.display()))?;
    }
    std::fs::create_dir_all(&work)
        .with_context(|| format!("create the Run's folder {}", work.display()))?;
    Ok((run_dir, kept))
}

/// The Fin de nœud of a Tentative without a branch to deliver onto: its
/// outputs and its transcripts are attached to it as to any other.
pub(super) fn node_ended(side: &RunnerSide, deliver: &WireDeliver) -> Sequenced {
    side.embedded.record(RunnerEvent::NodeEnded(NodeEnded {
        key: deliver.key.clone(),
        outcome: NodeOutcome::Completed,
        delivery: Delivery::NotDelivered,
        outputs: Vec::new(),
        commit: None,
        transcript_refs: Vec::new(),
        files: Vec::new(),
        transcripts: Vec::new(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prepare(keep_folder: bool) -> PrepareRun {
        PrepareRun {
            run_id: "r1".into(),
            clone_url: None,
            branch: String::new(),
            fork_sha: None,
            git_env: Vec::new(),
            identity: Default::default(),
            reset_to: None,
            keep_folder,
        }
    }

    #[test]
    fn a_folder_keeps_its_files_only_for_a_run_that_never_left() {
        let root = tempfile::tempdir().unwrap();
        let (run_dir, kept) = make_folder(root.path(), &prepare(true)).unwrap();
        assert!(!kept, "nothing was there");
        assert_eq!(run_dir, root.path().join("r1/.pdo/runs/r1"));
        std::fs::write(run_dir.join("work/notes.md"), "n").unwrap();

        let (_, kept) = make_folder(root.path(), &prepare(true)).unwrap();
        assert!(kept && run_dir.join("work/notes.md").exists());

        let (_, kept) = make_folder(root.path(), &prepare(false)).unwrap();
        assert!(!kept);
        assert_eq!(std::fs::read_dir(run_dir.join("work")).unwrap().count(), 0);
    }

    #[test]
    fn a_name_that_is_a_path_makes_and_removes_nothing() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("runs")).unwrap();
        std::fs::write(root.path().join("kept"), "k").unwrap();
        for name in ["..", "../x", ""] {
            let named = PrepareRun {
                run_id: name.into(),
                ..prepare(false)
            };
            assert!(make_folder(&root.path().join("runs"), &named).is_err());
        }
        assert!(root.path().join("kept").exists());
    }
}
