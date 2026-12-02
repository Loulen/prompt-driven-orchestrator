//! One `git worktree add` at a time per repository. git is not safe for two
//! of them at once: while one writes `.git/worktrees/<name>/`, the other
//! lists every worktree and reads that half-written folder (« fatal: failed
//! to read .git/worktrees/worktree5/commondir »), and the Run it was creating
//! is refused. Seen with concurrent Run creations (`admission_concurrency`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The lock of `repo`'s worktree administration, the same for every spelling
/// of its path.
fn lock_of(repo: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let key = repo.canonicalize().unwrap_or_else(|_| repo.to_path_buf());
    LOCKS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .entry(key)
        .or_default()
        .clone()
}

/// Run `add` (a `git worktree add` in `repo`) with no other one of `repo`
/// running in this process.
pub(super) fn adding_a_worktree<T>(repo: &Path, add: impl FnOnce() -> T) -> T {
    let lock = lock_of(repo);
    let _held = lock.lock().unwrap_or_else(|p| p.into_inner());
    add()
}

#[cfg(test)]
mod tests {
    use super::super::create_worktree;

    fn git(dir: &std::path::Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn worktrees_added_at_once_in_one_repository_are_all_made() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(
            &repo,
            &[
                "-c",
                "user.email=t@e.x",
                "-c",
                "user.name=T",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "init",
            ],
        );
        const AT_ONCE: usize = 24;
        let start = std::sync::Arc::new(std::sync::Barrier::new(AT_ONCE));
        let threads: Vec<_> = (0..AT_ONCE)
            .map(|i| {
                let (repo, start) = (repo.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    let dir = repo.join(format!(".pdo/runs/r{i}/worktree"));
                    create_worktree(&repo, &dir, &format!("pdo/run-r{i}"), "main")
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap().unwrap();
        }
    }
}
