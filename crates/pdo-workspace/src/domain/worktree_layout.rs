//! Where a Run's folders live, and what their branches are called: the
//! canonical path math every other context relies on (ADR-0009).
//!
//! A Run's own folder — its **run dir** — holds everything of it: `worktree/`
//! (or `work/` for a Run sans dépôt), `nodes/`, `repos/`, `skills/`, its
//! `pipeline.yaml`. Where it is is decided once, at creation, by the **Racine
//! des Runs** ([`run_dir_for`]), and frozen with the Run: every reader goes
//! through the frozen run dir, never through the instance setting again.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The run dir of a Run created with no Racine des Runs in a repository:
/// `<repo>/.pdo/runs/<id>/`, the layout of every Run before the setting.
pub fn default_run_dir(repo_root: &Path, run_id: &str) -> PathBuf {
    repo_root.join(".pdo").join("runs").join(run_id)
}

/// The run dir of a NEW Run (CONTEXT.md § *Racine des Runs*, *Run sans
/// dépôt*):
///
/// - a Racine des Runs set, a repository: `<root>/<repository name>/<id>/`;
/// - a Racine des Runs set, no repository: `<root>/<id>/`;
/// - no Racine, a repository: `<repo>/.pdo/runs/<id>/` ([`default_run_dir`]);
/// - no Racine, no repository: `<home>/.pdo/runs/<id>/`.
///
/// `None` only for a Run without repository nor Racine when `home` is unknown.
pub fn run_dir_for(
    runs_root: Option<&Path>,
    repo_root: Option<&Path>,
    home: Option<&Path>,
    run_id: &str,
) -> Option<PathBuf> {
    match (runs_root, repo_root) {
        (Some(root), Some(repo)) => Some(root.join(repo_folder_name(repo)).join(run_id)),
        (Some(root), None) => Some(root.join(run_id)),
        (None, Some(repo)) => Some(default_run_dir(repo, run_id)),
        (None, None) => home.map(|home| home.join(".pdo").join("runs").join(run_id)),
    }
}

/// The Racine des Runs on disk, `~` standing for `home`: `None` when none is
/// set, or when it needs a home and there is none (the caller tells the two
/// apart by `stored`).
pub fn runs_root_on_disk(stored: Option<&str>, home: Option<&Path>) -> Option<PathBuf> {
    let root = stored.map(str::trim).filter(|s| !s.is_empty())?;
    crate::domain::clone::expand_home(root, home)
}

/// The Racine des Runs as it is stored: trimmed, without a trailing `/`,
/// `None` for a blank one (back to the repository). An absolute path or one
/// under `~`; anything else is refused, naming why.
pub fn normalize_runs_root(raw: &str) -> Result<Option<String>, String> {
    let root = raw.trim();
    if root.is_empty() {
        return Ok(None);
    }
    let trimmed = root.trim_end_matches('/');
    let root = if trimmed.is_empty() { "/" } else { trimmed };
    if root == "~" || root.starts_with("~/") || root.starts_with('/') {
        Ok(Some(root.to_string()))
    } else {
        Err(format!(
            "the runs root must be an absolute path or start with ~/: {root}"
        ))
    }
}

/// The folder a repository's Runs get under the Racine des Runs: its name,
/// `repo` when it has none (`/`).
fn repo_folder_name(repo_root: &Path) -> String {
    repo_root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty() && name != "." && name != "..")
        .unwrap_or_else(|| "repo".to_string())
}

/// The Run's worktree, in its run dir.
pub fn worktree_in(run_dir: &Path) -> PathBuf {
    run_dir.join("worktree")
}

/// The working folder of a Run sans dépôt, in its run dir: every node of the
/// Run works there, no git.
pub fn work_dir_in(run_dir: &Path) -> PathBuf {
    run_dir.join("work")
}

/// A node iteration's sub-worktree, in its run dir.
pub fn sub_worktree_in(run_dir: &Path, node_id: &str, iter: i64) -> PathBuf {
    run_dir
        .join("nodes")
        .join(node_id)
        .join(format!("iter-{iter}"))
}

/// The tree a Run's shared nodes, its Manager and its shell work in: `work/`
/// for a Run sans dépôt, its worktree otherwise.
pub fn shared_tree_in(run_dir: &Path, no_repo: bool) -> PathBuf {
    if no_repo {
        work_dir_in(run_dir)
    } else {
        worktree_in(run_dir)
    }
}

/// Where a node iteration works: its sub-worktree when isolated, the Run's
/// shared tree otherwise. A Run sans dépôt has no git to cut a sub-worktree
/// from: every node works in its `work/`.
pub fn node_tree_in(
    run_dir: &Path,
    no_repo: bool,
    isolated: bool,
    node_id: &str,
    iter: i64,
) -> PathBuf {
    if isolated && !no_repo {
        sub_worktree_in(run_dir, node_id, iter)
    } else {
        shared_tree_in(run_dir, no_repo)
    }
}

/// A secondary's snapshot, in its run dir ([`secondary_snapshot_path`]).
pub fn secondary_snapshot_in(run_dir: &Path, alias: &str) -> PathBuf {
    run_dir.join("repos").join(alias)
}

/// The Run's worktree under the default layout ([`default_run_dir`]).
pub fn worktree_dir_for_run(repo_root: &Path, run_id: &str) -> PathBuf {
    worktree_in(&default_run_dir(repo_root, run_id))
}

/// A node iteration's sub-worktree under the default layout.
pub fn sub_worktree_path(
    repo_root: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> PathBuf {
    sub_worktree_in(&default_run_dir(repo_root, run_id), node_id, iter)
}

pub fn sub_worktree_branch(run_id: &str, node_id: &str, iter: i64) -> String {
    format!("pdo/sub-{run_id}-{node_id}-iter-{iter}")
}

/// On-disk location of a secondary repo's read-only snapshot (#465, ADR-0042).
///
/// A **third sibling** of `worktree/` and `nodes/` under the Run directory:
/// `<repo_root>/.pdo/runs/<run_id>/repos/<alias>/`. Living under `repo_root`
/// (the primary) is deliberate — the sandbox already bind-mounts `repo_root` at
/// an identical path (invariant D3), so the snapshot is visible in-sandbox with
/// **no new mount**, and `remove_dir_all(<run_dir>)` at cleanup reclaims it.
///
/// `alias` MUST already be disambiguated by the caller (two secondaries with the
/// same basename would otherwise collide here) — the path never re-derives it
/// from the repo basename.
pub fn secondary_snapshot_path(repo_root: &Path, run_id: &str, alias: &str) -> PathBuf {
    secondary_snapshot_in(&default_run_dir(repo_root, run_id), alias)
}

/// The names a person knows a delivery by: the Run's (its name, else its
/// Pipeline's) and the Node's (its name, if it has one). Computed by the Run
/// context and carried to the Runner that writes the commit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryNames {
    pub run: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
}

/// What a delivery commit is about: the NodeRun, and the names it is known by.
/// `names: None` (an older daemon, a test) keeps the legacy subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryLabel {
    pub node_id: String,
    pub iter: i64,
    pub names: Option<DeliveryNames>,
}

impl DeliveryLabel {
    /// A NodeRun known by its id only: the legacy subject.
    pub fn of_node(node_id: &str, iter: i64) -> Self {
        Self {
            node_id: node_id.to_string(),
            iter,
            names: None,
        }
    }

    /// The same NodeRun, known by its Run's and Node's names.
    pub fn with_names(mut self, names: Option<DeliveryNames>) -> Self {
        self.names = names;
        self
    }
}

/// A name fit for a one-line subject: trimmed, every whitespace run (newlines
/// included) collapsed to one space; `None` when nothing is left.
fn one_line(name: &str) -> Option<String> {
    let cleaned = name.split_whitespace().collect::<Vec<_>>().join(" ");
    (!cleaned.is_empty()).then_some(cleaned)
}

/// The message PDO puts on the commit it creates for a NodeRun's leftover changes
/// (#654 / ADR-0060): `<Run> > <Node> iter-<N>: completed`, the Node falling back
/// to its id; without a Run name, the legacy `<node-id> iter-<N>: completed`.
/// Deterministic, and the **only** thing PDO writes on it: no trailer, no author
/// override, so a repo's own hooks and conventions see an ordinary commit. The
/// subject always ends in `iter-<N>: completed`, so a grep on it finds them all.
pub fn delivery_commit_message(label: &DeliveryLabel) -> String {
    let DeliveryLabel {
        node_id,
        iter,
        names,
    } = label;
    let run = names.as_ref().and_then(|n| one_line(&n.run));
    let node = names
        .as_ref()
        .and_then(|n| n.node.as_deref())
        .and_then(one_line)
        .unwrap_or_else(|| node_id.clone());
    match run {
        Some(run) => format!("{run} > {node} iter-{iter}: completed"),
        None => format!("{node_id} iter-{iter}: completed"),
    }
}

/// The run's artifact store, relative to its worktree root. Written by PDO for
/// every node's ports (`<node>/iter-<N>/<port>/…`) and read back by the inspector;
/// never a deliverable, so the delivery keeps it out of the Run branch whatever
/// the target repo's `.gitignore` says (#796).
pub const RUN_ARTIFACTS_RELATIVE: &str = ".pdo/artifacts";

/// Where a session's prompt and its turn-end hook are written, relative to the
/// node's working directory: PDO's, never committed with the node's work.
pub const SESSION_PROMPTS_RELATIVE: &str = ".pdo/prompts";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worktree_dir_for_run_follows_canonical_schema() {
        assert_eq!(
            worktree_dir_for_run(Path::new("/repo"), "r1"),
            PathBuf::from("/repo/.pdo/runs/r1/worktree")
        );
    }

    #[test]
    fn sub_worktree_path_follows_canonical_schema() {
        let path = sub_worktree_path(Path::new("/repo"), "20260101-120000-abc", "impl-1", 1);
        assert_eq!(
            path,
            PathBuf::from("/repo/.pdo/runs/20260101-120000-abc/nodes/impl-1/iter-1")
        );
    }

    #[test]
    fn sub_worktree_branch_name() {
        let branch = sub_worktree_branch("20260101-120000-abc", "impl-1", 1);
        assert_eq!(branch, "pdo/sub-20260101-120000-abc-impl-1-iter-1");
    }

    #[test]
    fn secondary_snapshots_sit_beside_the_worktree() {
        assert_eq!(
            secondary_snapshot_path(Path::new("/repo"), "r1", "api"),
            PathBuf::from("/repo/.pdo/runs/r1/repos/api")
        );
    }

    #[test]
    fn a_new_run_dir_follows_the_racine_des_runs() {
        let root = Path::new("/mnt/runs");
        let repo = Path::new("/code/api");
        let home = Path::new("/home/me");
        assert_eq!(
            run_dir_for(Some(root), Some(repo), Some(home), "r1"),
            Some(PathBuf::from("/mnt/runs/api/r1"))
        );
        assert_eq!(
            run_dir_for(Some(root), None, Some(home), "r1"),
            Some(PathBuf::from("/mnt/runs/r1"))
        );
        assert_eq!(
            run_dir_for(None, Some(repo), Some(home), "r1"),
            Some(PathBuf::from("/code/api/.pdo/runs/r1"))
        );
        assert_eq!(
            run_dir_for(None, None, Some(home), "r1"),
            Some(PathBuf::from("/home/me/.pdo/runs/r1"))
        );
        assert_eq!(run_dir_for(None, None, None, "r1"), None);
        assert_eq!(
            run_dir_for(Some(root), Some(Path::new("/")), None, "r1"),
            Some(PathBuf::from("/mnt/runs/repo/r1"))
        );
    }

    #[test]
    fn a_node_works_in_its_sub_worktree_unless_the_run_has_no_repository() {
        let dir = Path::new("/runs/r1");
        assert_eq!(
            node_tree_in(dir, false, true, "n", 1),
            PathBuf::from("/runs/r1/nodes/n/iter-1")
        );
        assert_eq!(
            node_tree_in(dir, false, false, "n", 1),
            PathBuf::from("/runs/r1/worktree")
        );
        assert_eq!(
            node_tree_in(dir, true, true, "n", 1),
            PathBuf::from("/runs/r1/work")
        );
    }

    #[test]
    fn the_runs_root_is_stored_trimmed_cleared_or_refused() {
        assert_eq!(
            normalize_runs_root(" /mnt/runs/ ").unwrap().as_deref(),
            Some("/mnt/runs")
        );
        assert_eq!(
            normalize_runs_root("~/runs").unwrap().as_deref(),
            Some("~/runs")
        );
        assert_eq!(normalize_runs_root("  ").unwrap(), None);
        assert!(normalize_runs_root("runs")
            .unwrap_err()
            .contains("absolute"));
    }

    #[test]
    fn the_folders_of_a_run_sit_in_its_run_dir() {
        let dir = Path::new("/mnt/runs/api/r1");
        assert_eq!(worktree_in(dir), PathBuf::from("/mnt/runs/api/r1/worktree"));
        assert_eq!(work_dir_in(dir), PathBuf::from("/mnt/runs/api/r1/work"));
        assert_eq!(
            sub_worktree_in(dir, "impl", 2),
            PathBuf::from("/mnt/runs/api/r1/nodes/impl/iter-2")
        );
        assert_eq!(
            secondary_snapshot_in(dir, "web"),
            PathBuf::from("/mnt/runs/api/r1/repos/web")
        );
    }

    #[test]
    fn the_delivery_commit_names_the_node_and_iteration() {
        assert_eq!(
            delivery_commit_message(&DeliveryLabel::of_node("impl", 2)),
            "impl iter-2: completed"
        );
    }

    fn named(run: &str, node: Option<&str>) -> DeliveryLabel {
        DeliveryLabel::of_node("Zzs6lnUL", 1).with_names(Some(DeliveryNames {
            run: run.into(),
            node: node.map(Into::into),
        }))
    }

    #[test]
    fn the_delivery_commit_names_the_run_and_the_node() {
        assert_eq!(
            delivery_commit_message(&named("Auto implement-loop", Some("Spec writer"))),
            "Auto implement-loop > Spec writer iter-1: completed"
        );
    }

    #[test]
    fn a_name_spread_over_lines_keeps_the_subject_on_one() {
        assert_eq!(
            delivery_commit_message(&named("R", Some("  Two\nlines "))),
            "R > Two lines iter-1: completed"
        );
    }

    #[test]
    fn a_blank_or_absent_node_name_falls_back_to_the_node_id() {
        for node in [Some("   "), None] {
            assert_eq!(
                delivery_commit_message(&named("R", node)),
                "R > Zzs6lnUL iter-1: completed"
            );
        }
    }

    #[test]
    fn a_blank_run_name_keeps_the_legacy_subject() {
        assert_eq!(
            delivery_commit_message(&named(" ", Some("Writer"))),
            "Zzs6lnUL iter-1: completed"
        );
    }
}
