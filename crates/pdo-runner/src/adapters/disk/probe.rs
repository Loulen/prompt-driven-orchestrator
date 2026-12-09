//! The disk as the *Santé du disque* reads it: the filesystem that holds a
//! root of Runs (statvfs, its mount point, its device), and the walk that
//! measures a Run's *Empreinte disque* with the part of its *Caches de build*.

use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::domain::build_cache::{is_valid_cachedir_tag, CACHEDIR_TAG, CACHEDIR_TAG_SIGNATURE};
use crate::domain::disk::{used_pct, Footprint};
use std::collections::HashSet;

/// One filesystem, as statvfs tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct FsUsage {
    /// The highest ancestor of the probed path on the same device.
    pub mount: PathBuf,
    /// The device id (`st_dev`): two roots on one filesystem share it.
    pub device: u64,
    pub total_bytes: u64,
    /// What an unprivileged process may still write (`f_bavail`).
    pub available_bytes: u64,
    /// What is written (`f_blocks - f_bfree`).
    pub used_bytes: u64,
    /// As `df` computes it, unrounded: the level compares it, the payload
    /// rounds it.
    pub used_pct: f64,
}

/// The filesystem that holds `path` (which must exist).
pub fn probe_filesystem(path: &Path) -> io::Result<FsUsage> {
    let path = path.canonicalize()?;
    let device = std::fs::metadata(&path)?.dev();
    let raw = statvfs(&path)?;
    Ok(FsUsage {
        mount: mount_of(&path, device),
        device,
        total_bytes: raw.blocks.saturating_mul(raw.fragment_size),
        available_bytes: raw.available.saturating_mul(raw.fragment_size),
        used_bytes: raw
            .blocks
            .saturating_sub(raw.free)
            .saturating_mul(raw.fragment_size),
        used_pct: used_pct(raw.blocks, raw.free, raw.available),
    })
}

struct RawStatvfs {
    blocks: u64,
    free: u64,
    available: u64,
    fragment_size: u64,
}

#[allow(clippy::unnecessary_cast)] // the field widths differ between Linux and macOS
fn statvfs(path: &Path) -> io::Result<RawStatvfs> {
    let stat = rustix::fs::statvfs(path).map_err(io::Error::from)?;
    Ok(RawStatvfs {
        blocks: stat.f_blocks as u64,
        free: stat.f_bfree as u64,
        available: stat.f_bavail as u64,
        fragment_size: stat.f_frsize as u64,
    })
}

/// The highest ancestor of `path` (canonical) still on `device`: its mount
/// point, without reading the mount table.
fn mount_of(path: &Path, device: u64) -> PathBuf {
    let mut mount = path.to_path_buf();
    for ancestor in path.ancestors().skip(1) {
        match std::fs::metadata(ancestor) {
            Ok(meta) if meta.dev() == device => mount = ancestor.to_path_buf(),
            _ => break,
        }
    }
    mount
}

/// The *Empreinte disque* of the directory `run_dir` (a Run's worktree, its
/// sub-worktrees and its secondary repositories): the apparent size of its
/// files, and the part under a directory that holds a valid `CACHEDIR.TAG`.
/// Symlinks are not followed, so it cannot cycle nor count outside the Run;
/// a file hard-linked several times (Cargo links its outputs between
/// `deps/` and the profile dir) counts once. `None` when `run_dir` does not
/// exist; an unreadable entry is skipped.
pub fn walk_footprint(run_dir: &Path) -> Option<Footprint> {
    if !run_dir.is_dir() {
        return None;
    }
    let mut footprint = Footprint::default();
    let mut linked: HashSet<(u64, u64)> = HashSet::new();
    // (directory, whether it is inside a cache)
    let mut stack = vec![(run_dir.to_path_buf(), false)];
    while let Some((dir, inherited)) = stack.pop() {
        let in_cache = inherited || holds_valid_tag(&dir);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_symlink() {
                continue;
            }
            if file_type.is_dir() {
                stack.push((entry.path(), in_cache));
            } else if file_type.is_file() {
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if meta.nlink() > 1 && !linked.insert((meta.dev(), meta.ino())) {
                    continue; // another link of a file already counted
                }
                footprint.footprint_bytes = footprint.footprint_bytes.saturating_add(meta.len());
                if in_cache {
                    footprint.build_cache_bytes =
                        footprint.build_cache_bytes.saturating_add(meta.len());
                }
            }
        }
    }
    Some(footprint)
}

/// Whether `dir` holds a `CACHEDIR.TAG` with the signature (only its start is
/// read). A symlinked tag marks nothing.
fn holds_valid_tag(dir: &Path) -> bool {
    use std::io::Read;
    let tag = dir.join(CACHEDIR_TAG);
    match std::fs::symlink_metadata(&tag) {
        Ok(meta) if meta.is_file() => {}
        _ => return false,
    }
    let Ok(file) = std::fs::File::open(&tag) else {
        return false;
    };
    let mut head = Vec::with_capacity(CACHEDIR_TAG_SIGNATURE.len());
    if file
        .take(CACHEDIR_TAG_SIGNATURE.len() as u64)
        .read_to_end(&mut head)
        .is_err()
    {
        return false;
    }
    is_valid_cachedir_tag(&head)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    fn tag(dir: &Path, contents: &[u8]) -> u64 {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(CACHEDIR_TAG), contents).unwrap();
        contents.len() as u64
    }

    #[test]
    fn a_missing_run_dir_has_no_footprint() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(walk_footprint(&tmp.path().join("nope")), None);
    }

    #[test]
    fn a_tagged_dir_counts_in_both_totals_a_fake_tag_only_in_the_footprint() {
        let tmp = tempfile::tempdir().unwrap();
        let run = tmp.path();
        write(&run.join("worktree/src/main.rs"), 100);
        let real = tag(&run.join("worktree/target"), CACHEDIR_TAG_SIGNATURE);
        write(&run.join("worktree/target/debug/deps/big.rlib"), 5_000);
        let fake = tag(&run.join("worktree/fake"), b"not a cache dir");
        write(&run.join("worktree/fake/blob"), 1_000);
        // The sub-worktrees and the secondary repositories are the Run's too.
        let node_cache = tag(&run.join("nodes/n1/target"), CACHEDIR_TAG_SIGNATURE);
        write(&run.join("nodes/n1/target/x"), 300);
        write(&run.join("repos/other/README.md"), 20);

        let f = walk_footprint(run).unwrap();
        assert_eq!(
            f.build_cache_bytes,
            real + 5_000 + node_cache + 300,
            "the tagged dirs (and their tags) are caches"
        );
        assert_eq!(
            f.footprint_bytes,
            100 + real + 5_000 + fake + 1_000 + node_cache + 300 + 20
        );
    }

    #[test]
    fn a_symlink_is_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let outside = tmp.path().join("outside");
        write(&outside.join("huge"), 10_000);
        let run = tmp.path().join("run");
        write(&run.join("worktree/a"), 10);
        std::os::unix::fs::symlink(&outside, run.join("worktree/link")).unwrap();
        // A symlinked tag marks nothing.
        let tag_target = tmp.path().join("tag");
        std::fs::write(&tag_target, CACHEDIR_TAG_SIGNATURE).unwrap();
        std::fs::create_dir_all(run.join("worktree/sneaky")).unwrap();
        std::os::unix::fs::symlink(&tag_target, run.join("worktree/sneaky").join(CACHEDIR_TAG))
            .unwrap();
        write(&run.join("worktree/sneaky/b"), 7);

        let f = walk_footprint(&run).unwrap();
        assert_eq!(f.footprint_bytes, 17);
        assert_eq!(f.build_cache_bytes, 0);
    }

    #[test]
    fn a_hard_linked_file_counts_once() {
        let tmp = tempfile::tempdir().unwrap();
        let run = tmp.path();
        tag(&run.join("target"), CACHEDIR_TAG_SIGNATURE);
        write(&run.join("target/debug/deps/libx.rlib"), 1_000);
        std::fs::hard_link(
            run.join("target/debug/deps/libx.rlib"),
            run.join("target/debug/libx.rlib"),
        )
        .unwrap();
        let f = walk_footprint(run).unwrap();
        let tag_len = CACHEDIR_TAG_SIGNATURE.len() as u64;
        assert_eq!(f.footprint_bytes, 1_000 + tag_len);
        assert_eq!(f.build_cache_bytes, 1_000 + tag_len);
    }

    #[test]
    fn statvfs_tells_a_plausible_filesystem() {
        let tmp = tempfile::tempdir().unwrap();
        let fs = probe_filesystem(tmp.path()).unwrap();
        assert!(fs.total_bytes > 0);
        assert!(fs.available_bytes <= fs.total_bytes);
        assert!((0.0..=100.0).contains(&fs.used_pct), "{}", fs.used_pct);
        assert!(fs.used_bytes <= fs.total_bytes);
        let canonical = tmp.path().canonicalize().unwrap();
        assert!(canonical.starts_with(&fs.mount), "{:?}", fs.mount);
        assert_eq!(std::fs::metadata(&fs.mount).unwrap().dev(), fs.device);
    }

    #[test]
    fn two_paths_of_one_filesystem_share_device_and_mount() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("a/b")).unwrap();
        let one = probe_filesystem(tmp.path()).unwrap();
        let two = probe_filesystem(&tmp.path().join("a/b")).unwrap();
        assert_eq!(one.device, two.device);
        assert_eq!(one.mount, two.mount);
    }

    #[test]
    fn a_missing_path_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(probe_filesystem(&tmp.path().join("nope")).is_err());
    }
}
