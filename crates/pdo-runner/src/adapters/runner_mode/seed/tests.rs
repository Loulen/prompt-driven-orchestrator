//! The skills a seed delivers into a worktree on the Runner: written,
//! excluded from git and from the delivery commit; a versioned homonym left
//! the repository's.

use std::path::Path;
use std::process::Command;

use pdo_workspace::adapters::git::manifest::materialized_paths;
use pdo_workspace::adapters::git::worktrees::stage_and_commit;
use pdo_workspace::domain::commit_identity::CommitIdentity;

use super::seed;
use crate::domain::contract::{FileBlob, SeededSkills};

const RUN: &str = "20261210-000001-abc0507";
const TREE: &str = ".pdo/runs/20261210-000001-abc0507/nodes/w/iter-1";

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A clone rooted at `root`, with a sub-worktree at [`TREE`] on its own
/// branch; `versioned` committed first under `.agents/skills/`. Its identity is
/// in its configuration: the delivery commit under test reads it there.
fn clone_with_sub_worktree(root: &Path, versioned: Option<&str>) -> std::path::PathBuf {
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.name", "t"]);
    git(root, &["config", "user.email", "t@e"]);
    std::fs::write(root.join("README.md"), "hi\n").unwrap();
    if let Some(name) = versioned {
        let dir = root.join(".agents/skills").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("SKILL.md"), "the repository's\n").unwrap();
    }
    git(root, &["add", "-A"]);
    git(root, &["commit", "-q", "-m", "init"]);
    let tree = root.join(TREE);
    git(
        root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "pdo/sub-w",
            &tree.to_string_lossy(),
        ],
    );
    tree
}

fn file(path: &str, text: &str) -> FileBlob {
    FileBlob {
        path: path.into(),
        bytes: text.as_bytes().to_vec(),
        gzip: false,
        link: None,
        overwrite: false,
        dir: false,
    }
}

fn link(path: &str, target: &str) -> FileBlob {
    FileBlob {
        link: Some(target.into()),
        ..file(path, "")
    }
}

/// What the daemon's seed ships for skill `name` delivered into [`TREE`].
fn skill_blobs(name: &str) -> Vec<FileBlob> {
    vec![
        file(
            &format!("{TREE}/.agents/skills/{name}/SKILL.md"),
            "PDO's copy\n",
        ),
        link(
            &format!("{TREE}/.claude/skills/{name}"),
            &format!("../../.agents/skills/{name}"),
        ),
    ]
}

fn skills(names: &[&str]) -> SeededSkills {
    SeededSkills {
        worktree: TREE.into(),
        paths: names
            .iter()
            .flat_map(|n| [format!(".agents/skills/{n}"), format!(".claude/skills/{n}")])
            .collect(),
    }
}

#[test]
fn a_seeded_skill_is_in_the_sub_worktree_and_never_committed() {
    let root = tempfile::tempdir().unwrap();
    let tree = clone_with_sub_worktree(root.path(), None);
    let mut blobs = skill_blobs("pdo-components");
    blobs.push(file(&format!("{TREE}/work.txt"), "the node's\n"));

    seed(root.path(), RUN, &blobs, Some(&skills(&["pdo-components"]))).unwrap();

    assert_eq!(
        std::fs::read_to_string(tree.join(".claude/skills/pdo-components/SKILL.md")).unwrap(),
        "PDO's copy\n"
    );
    let manifest: Vec<String> = materialized_paths(&tree)
        .unwrap()
        .into_iter()
        .map(|p| String::from_utf8(p).unwrap())
        .collect();
    assert_eq!(
        manifest,
        [
            ".agents/skills/pdo-components",
            ".claude/skills/pdo-components"
        ]
    );
    assert_eq!(git(&tree, &["status", "--porcelain"]), "?? work.txt\n");
    stage_and_commit(
        &tree,
        &pdo_workspace::adapters::git::worktrees::DeliveryLabel::of_node("w", 1),
        &CommitIdentity::default(),
    )
    .unwrap()
    .expect("the node's work is committed");
    assert_eq!(
        git(&tree, &["show", "--name-only", "--format=", "HEAD"]),
        "work.txt\n"
    );
}

#[test]
fn a_versioned_homonym_stays_the_repositorys() {
    let root = tempfile::tempdir().unwrap();
    let tree = clone_with_sub_worktree(root.path(), Some("tdd"));
    let mut blobs = skill_blobs("tdd");
    blobs.push(file(
        &format!("{TREE}/.agents/skills/tdd/extra.md"),
        "PDO's\n",
    ));

    seed(root.path(), RUN, &blobs, Some(&skills(&["tdd"]))).unwrap();

    assert_eq!(
        std::fs::read_to_string(tree.join(".agents/skills/tdd/SKILL.md")).unwrap(),
        "the repository's\n"
    );
    assert!(!tree.join(".agents/skills/tdd/extra.md").exists());
    assert!(materialized_paths(&tree).unwrap().is_empty());
}

#[test]
fn a_seed_without_skills_only_writes_its_files() {
    let root = tempfile::tempdir().unwrap();
    let written = seed(
        root.path(),
        RUN,
        &[file(".pdo/artifacts/_input/output.md", "in\n")],
        None,
    )
    .unwrap();
    assert_eq!(written, 1);
}
