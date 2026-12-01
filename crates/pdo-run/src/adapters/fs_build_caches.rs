//! The embedded Runner's *Purge des caches*: a walk of a Run's directory on
//! the daemon's disk that removes every directory carrying a valid
//! `CACHEDIR.TAG` ([`crate::domain::build_cache`]).
//!
//! Three guards keep it to caches: it never follows a symbolic link (neither
//! to walk nor to read a tag), it never removes a directory holding a `.git`
//! (a worktree or a repository is not a cache, whatever it carries), and it
//! does not enter `.git` nor another daemon's `.pdo/runs` (a demo daemon
//! started in the worktree owns those Runs).

use std::fs;
use std::io::Read;
use std::path::Path;

use crate::application::ports::BuildCaches;
use crate::domain::build_cache::{
    is_valid_cachedir_tag, PurgeReport, CACHEDIR_TAG, CACHEDIR_TAG_SIGNATURE,
};

/// The [`BuildCaches`] of the embedded Runner.
#[derive(Debug, Default, Clone, Copy)]
pub struct FsBuildCaches;

impl BuildCaches for FsBuildCaches {
    fn purge(&self, run_dir: &Path) -> PurgeReport {
        let mut report = PurgeReport::default();
        if fs::symlink_metadata(run_dir).is_ok_and(|m| m.is_dir()) {
            if let Err(e) = fs::read_dir(run_dir) {
                report.errors.push(format!("{}: {e}", run_dir.display()));
            } else {
                walk(run_dir, &mut report);
            }
        }
        report
    }
}

fn walk(dir: &Path, report: &mut PurgeReport) {
    // An unreadable directory below the Run's is skipped, not reported: it is
    // no cache, and the report lists only the caches it could not remove.
    let Ok(entries) = fs::read_dir(dir) else {
        tracing::debug!(
            "build cache purge: {} is unreadable, skipped",
            dir.display()
        );
        return;
    };
    for entry in entries.flatten() {
        // `file_type` does not follow a symbolic link: a link to a directory is
        // neither walked nor purged.
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name();
        if name == ".git" || (name == "runs" && dir.file_name().is_some_and(|n| n == ".pdo")) {
            continue;
        }
        if is_cache(&path) {
            let bytes = tree_bytes(&path);
            match fs::remove_dir_all(&path) {
                Ok(()) => {
                    report.bytes_freed += bytes;
                    report.purged.push(path);
                }
                Err(e) => report.errors.push(format!("{}: {e}", path.display())),
            }
            continue;
        }
        walk(&path, report);
    }
}

/// Whether `dir` is a *Cache de build*: its `CACHEDIR.TAG` is a regular file
/// (not a link) carrying the signature, and it is not a worktree.
fn is_cache(dir: &Path) -> bool {
    let tag = dir.join(CACHEDIR_TAG);
    if !fs::symlink_metadata(&tag).is_ok_and(|m| m.is_file()) {
        return false;
    }
    if fs::symlink_metadata(dir.join(".git")).is_ok() {
        return false;
    }
    let mut head = Vec::with_capacity(CACHEDIR_TAG_SIGNATURE.len());
    let read = fs::File::open(&tag).and_then(|f| {
        f.take(CACHEDIR_TAG_SIGNATURE.len() as u64)
            .read_to_end(&mut head)
    });
    read.is_ok() && is_valid_cachedir_tag(&head)
}

/// The bytes of the regular files under `dir`, links not followed.
fn tree_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(t) if t.is_dir() => tree_bytes(&entry.path()),
            Ok(t) if t.is_file() => entry.metadata().map_or(0, |m| m.len()),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# cargo\n";

    fn write(path: &Path, content: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn purges_every_tagged_directory_and_counts_its_bytes() {
        let run = tempfile::tempdir().unwrap();
        let root = run.path();
        write(&root.join("worktree/target/CACHEDIR.TAG"), TAG.as_bytes());
        write(&root.join("worktree/target/debug/big"), &[0u8; 4096]);
        write(
            &root.join("nodes/impl/iter-1/target/CACHEDIR.TAG"),
            TAG.as_bytes(),
        );
        write(
            &root.join("repos/web/node/cache/CACHEDIR.TAG"),
            TAG.as_bytes(),
        );
        write(&root.join("worktree/src/main.rs"), b"fn main() {}");

        let report = FsBuildCaches.purge(root);

        assert!(!root.join("worktree/target").exists());
        assert!(!root.join("nodes/impl/iter-1/target").exists());
        assert!(!root.join("repos/web/node/cache").exists());
        assert!(root.join("worktree/src/main.rs").exists());
        assert_eq!(report.purged.len(), 3);
        assert_eq!(report.bytes_freed, 4096 + 3 * TAG.len() as u64);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
    }

    #[test]
    fn a_tag_without_the_signature_keeps_its_directory() {
        let run = tempfile::tempdir().unwrap();
        let fake = run.path().join("worktree/fake");
        write(&fake.join("CACHEDIR.TAG"), b"Signature: nope\n");
        write(&fake.join("keep"), b"x");

        let report = FsBuildCaches.purge(run.path());

        assert!(fake.join("keep").exists());
        assert_eq!(report, PurgeReport::default());
    }

    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_neither_followed_nor_purged() {
        let outside = tempfile::tempdir().unwrap();
        let cache = outside.path().join("cache");
        write(&cache.join("CACHEDIR.TAG"), TAG.as_bytes());
        let run = tempfile::tempdir().unwrap();
        let wt = run.path().join("worktree");
        fs::create_dir_all(&wt).unwrap();
        // A link to a tagged directory, and a link standing for a tag.
        std::os::unix::fs::symlink(&cache, wt.join("linked-cache")).unwrap();
        std::os::unix::fs::symlink(outside.path(), wt.join("linked-parent")).unwrap();
        let linked_tag = wt.join("linked-tag");
        fs::create_dir_all(&linked_tag).unwrap();
        std::os::unix::fs::symlink(cache.join("CACHEDIR.TAG"), linked_tag.join("CACHEDIR.TAG"))
            .unwrap();

        let report = FsBuildCaches.purge(run.path());

        assert!(cache.join("CACHEDIR.TAG").exists());
        assert!(linked_tag.exists());
        assert!(report.purged.is_empty(), "{:?}", report.purged);
    }

    #[test]
    fn a_worktree_and_another_daemons_runs_are_never_purged() {
        let run = tempfile::tempdir().unwrap();
        let wt = run.path().join("worktree");
        write(&wt.join(".git"), b"gitdir: elsewhere");
        write(&wt.join("CACHEDIR.TAG"), TAG.as_bytes());
        let nested = wt.join(".pdo/runs/child/worktree/target");
        write(&nested.join("CACHEDIR.TAG"), TAG.as_bytes());

        let report = FsBuildCaches.purge(run.path());

        assert!(wt.join(".git").exists());
        assert!(nested.exists());
        assert!(report.purged.is_empty(), "{:?}", report.purged);
    }

    #[test]
    fn a_missing_run_directory_purges_nothing() {
        let run = tempfile::tempdir().unwrap();
        assert_eq!(
            FsBuildCaches.purge(&run.path().join("gone")),
            PurgeReport::default()
        );
    }
}
