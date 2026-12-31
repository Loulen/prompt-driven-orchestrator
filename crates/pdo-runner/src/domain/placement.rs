//! Where a Run lives on a Runner that does not share the daemon's disk.
//!
//! The daemon keeps its own copy of the Run (the **mirror**): its worktree
//! under the Run's repository, as for a Run on the embedded Runner. The Runner
//! clones the Run under a root of its own, with the same layout relative to
//! the repository (`.pdo/runs/<id>/worktree`, `nodes/`, `repos/`). A path of
//! the daemon is the Runner's once its repository prefix is swapped for that
//! root: [`Placement::to_runner`] for a path, [`Placement::text_to_runner`]
//! for the prompt and the environment that name paths.
//!
//! A Run without a repository has no such root: its own, on both sides, is
//! its **run dir** (`…/.pdo/runs/<id>`), and it works in its `work/`. Its
//! root says it ([`without_repository`]), so [`run_dir_at`] and
//! [`run_tree_at`] find any Run's folders from its root.

use std::path::{Path, PathBuf};

use pdo_workspace::domain::worktree_layout::{default_run_dir, shared_tree_in};

/// Whether `root`, the root of Run `run_id` on the daemon or on its Runner,
/// is that of a Run without a repository: its own run dir.
pub fn without_repository(root: &Path, run_id: &str) -> bool {
    root.ends_with(default_run_dir(Path::new(""), run_id))
}

/// The run dir of `run_id` from its `root`.
pub fn run_dir_at(root: &Path, run_id: &str) -> PathBuf {
    if without_repository(root, run_id) {
        root.to_path_buf()
    } else {
        default_run_dir(root, run_id)
    }
}

/// The tree the shared nodes of `run_id` work in, from its `root`: its
/// worktree, or its `work/` without a repository.
pub fn run_tree_at(root: &Path, run_id: &str) -> PathBuf {
    shared_tree_in(&run_dir_at(root, run_id), without_repository(root, run_id))
}

/// Whether `run_id` can name a directory under the Runner's root: never a
/// path of its own (`..`, a separator).
pub fn plain_id(run_id: &str) -> bool {
    !run_id.is_empty()
        && run_id != "."
        && run_id != ".."
        && run_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The two roots of one Run: the daemon's repository and the Runner's
/// workspace root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub daemon_root: PathBuf,
    pub runner_root: PathBuf,
}

impl Placement {
    pub fn new(daemon_root: impl Into<PathBuf>, runner_root: impl Into<PathBuf>) -> Self {
        Self {
            daemon_root: daemon_root.into(),
            runner_root: runner_root.into(),
        }
    }

    /// The Runner's path for a daemon path under the Run's repository; any
    /// other path is left as is.
    pub fn to_runner(&self, path: &Path) -> PathBuf {
        swap(path, &self.daemon_root, &self.runner_root)
    }

    /// The daemon's path for a path the Runner names.
    pub fn to_daemon(&self, path: &Path) -> PathBuf {
        swap(path, &self.runner_root, &self.daemon_root)
    }

    /// `text` with every path of the daemon's repository written as the
    /// Runner's: the prompt, a variable of the environment. Only a whole path
    /// component boundary is swapped (`/repo` in `/repo/x` or `/repo` alone,
    /// never in `/repository`).
    pub fn text_to_runner(&self, text: &str) -> String {
        let from = self.daemon_root.to_string_lossy();
        let to = self.runner_root.to_string_lossy();
        if from.is_empty() || from == to {
            return text.to_string();
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(from.as_ref()) {
            let after = &rest[at + from.len()..];
            let boundary = after
                .chars()
                .next()
                .is_none_or(|c| c == '/' || !is_path_char(c));
            out.push_str(&rest[..at]);
            out.push_str(if boundary { &to } else { &from });
            rest = after;
        }
        out.push_str(rest);
        out
    }

    /// The pairs with every value's daemon paths written as the Runner's.
    pub fn env_to_runner(&self, env: &[(String, String)]) -> Vec<(String, String)> {
        env.iter()
            .map(|(k, v)| (k.clone(), self.text_to_runner(v)))
            .collect()
    }
}

fn is_path_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '~')
}

fn swap(path: &Path, from: &Path, to: &Path) -> PathBuf {
    match path.strip_prefix(from) {
        Ok(rest) if rest.as_os_str().is_empty() => to.to_path_buf(),
        Ok(rest) => to.join(rest),
        Err(_) => path.to_path_buf(),
    }
}

/// The Run a path of a Run belongs to: the `<id>` of `…/.pdo/runs/<id>/…`.
pub fn run_of_path(path: &Path) -> Option<String> {
    let mut components = path.components().map(|c| c.as_os_str());
    while let Some(c) = components.next() {
        if c == ".pdo" {
            let mut ahead = components.clone();
            if ahead.next().is_some_and(|c| c == "runs") {
                return ahead
                    .next()
                    .map(|id| id.to_string_lossy().to_string())
                    .filter(|id| !id.is_empty());
            }
        }
    }
    None
}

/// The repository a Run's path belongs to: what precedes `.pdo/runs/<id>`.
pub fn repo_of_path(path: &Path) -> Option<PathBuf> {
    let mut root = PathBuf::new();
    let mut components = path.components().peekable();
    while let Some(c) = components.next() {
        if c.as_os_str() == ".pdo" {
            return Some(root);
        }
        root.push(c);
        if components.peek().is_none() {
            break;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement() -> Placement {
        Placement::new("/repo", "/runner/r1")
    }

    #[test]
    fn a_run_without_repository_is_rooted_at_its_own_run_dir() {
        let (repo, own) = (Path::new("/repo"), Path::new("/home/x/.pdo/runs/r1"));
        assert!(!without_repository(repo, "r1"));
        assert!(without_repository(own, "r1"));
        // Another Run's folder is the repository of no Run: never its own.
        assert!(!without_repository(own, "r2"));
        assert_eq!(run_dir_at(repo, "r1"), repo.join(".pdo/runs/r1"));
        assert_eq!(run_dir_at(own, "r1"), own);
        assert_eq!(run_tree_at(repo, "r1"), repo.join(".pdo/runs/r1/worktree"));
        assert_eq!(run_tree_at(own, "r1"), own.join("work"));

        let p = Placement::new(own, "/runner/r1/.pdo/runs/r1");
        assert_eq!(
            p.to_runner(&own.join("work/a.md")),
            PathBuf::from("/runner/r1/.pdo/runs/r1/work/a.md")
        );
    }

    #[test]
    fn a_path_of_the_run_moves_under_the_runner_root() {
        let p = placement();
        assert_eq!(
            p.to_runner(Path::new("/repo/.pdo/runs/r1/worktree")),
            PathBuf::from("/runner/r1/.pdo/runs/r1/worktree")
        );
        assert_eq!(p.to_runner(Path::new("/repo")), PathBuf::from("/runner/r1"));
        assert_eq!(
            p.to_runner(Path::new("/elsewhere/x")),
            PathBuf::from("/elsewhere/x")
        );
        assert_eq!(
            p.to_daemon(Path::new("/runner/r1/.pdo/runs/r1/worktree")),
            PathBuf::from("/repo/.pdo/runs/r1/worktree")
        );
    }

    #[test]
    fn the_prompt_names_the_runner_paths_and_only_whole_components() {
        let p = placement();
        let text = "read /repo/.pdo/runs/r1/worktree/.pdo/artifacts/a.md, not /repository/x; \
                    cwd=/repo";
        assert_eq!(
            p.text_to_runner(text),
            "read /runner/r1/.pdo/runs/r1/worktree/.pdo/artifacts/a.md, not /repository/x; \
             cwd=/runner/r1"
        );
        assert_eq!(
            p.env_to_runner(&[("PDO_LIVE_DIR".into(), "/repo/.pdo/runs/r1/live".into())]),
            vec![(
                "PDO_LIVE_DIR".to_string(),
                "/runner/r1/.pdo/runs/r1/live".to_string()
            )]
        );
    }

    #[test]
    fn a_path_of_a_run_names_its_run_and_its_repository() {
        let path = Path::new("/home/u/repo/.pdo/runs/20261130-1-abc/nodes/n/iter-1");
        assert_eq!(run_of_path(path).as_deref(), Some("20261130-1-abc"));
        assert_eq!(repo_of_path(path), Some(PathBuf::from("/home/u/repo")));
        assert_eq!(run_of_path(Path::new("/home/u/repo/src")), None);
        assert_eq!(
            run_of_path(Path::new("/home/u/repo/.pdo/pipelines/x")),
            None
        );
    }
}
