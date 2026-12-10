//! The disk of `pdo runner` (CORE-397): the *Purge des caches* of a Run's
//! clone, on the daemon's demand, and the *Santé du disque* it sends with its
//! heartbeat — its filesystem read at every beat, the *Empreinte disque* of
//! each clone measured every `--disk-measure-ms` and after a purge.

use std::path::{Path, PathBuf};

use tracing::{info, warn};

use super::RunnerSide;
use crate::adapters::disk::{probe_filesystem, purge_build_caches, walk_footprint};
use crate::domain::contract::{carries_disk, PurgeReport, RunnerEvent};
use crate::domain::disk::{DiskReport, FilesystemUsage, RunDisk};

/// The last measurement of the footprints of the Runner's clones.
#[derive(Debug, Clone, Default)]
pub(crate) struct Measured {
    pub runs: Vec<RunDisk>,
    pub at: Option<String>,
}

/// Whether `run_id` can name a directory under the Runner's root: never a
/// path of its own (`..`, a separator).
pub(super) fn plain_id(run_id: &str) -> bool {
    !run_id.is_empty()
        && run_id != "."
        && run_id != ".."
        && run_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl RunnerSide {
    /// Where `run_id` is cloned: as the daemon prepared it, or under the
    /// root (a Runner restarted since keeps its clones there).
    pub(super) fn clone_of(&self, run_id: &str) -> Option<PathBuf> {
        if let Ok(run) = self.run(run_id) {
            return Some(run.workspace_root);
        }
        plain_id(run_id).then(|| self.options.root.join(run_id))
    }

    /// Purge the *Caches de build* of `run_id`'s clone: its run directory
    /// (worktree, sub-worktrees, secondary repositories), as the embedded
    /// Runner purges the daemon's. Its footprint is measured again after.
    pub(super) fn purge_caches(&self, run_id: &str) -> PurgeReport {
        let Some(root) = self.clone_of(run_id) else {
            return PurgeReport {
                errors: vec![format!("`{run_id}` names no Run")],
                ..Default::default()
            };
        };
        let run_dir = pdo_workspace::domain::worktree_layout::default_run_dir(&root, run_id);
        let report = purge_build_caches(&run_dir);
        info!(
            "run {run_id}: build caches purged: {} byte(s) freed in {} cache(s)",
            report.bytes_freed,
            report.purged.len()
        );
        for error in &report.errors {
            warn!("run {run_id}: build cache purge failed on {error}");
        }
        self.measure_disk();
        report
    }

    /// Measure the footprint of every clone under the root.
    pub(super) fn measure_disk(&self) {
        let runs = measure_clones(&self.options.root);
        *self.disk.lock().unwrap_or_else(|e| e.into_inner()) = Measured {
            runs,
            at: Some(pdo_kernel::clock::now_iso()),
        };
    }

    /// The *Santé du disque* to send with the heartbeat, when the link
    /// carries it (protocol 3).
    pub(super) fn disk_report(&self) -> Option<RunnerEvent> {
        if !carries_disk(self.link.protocol()) {
            return None;
        }
        let measured = self.disk.lock().unwrap_or_else(|e| e.into_inner()).clone();
        Some(RunnerEvent::DiskReport(DiskReport {
            filesystems: filesystems(&self.options.root),
            runs: measured.runs,
            measured_at: measured.at,
        }))
    }
}

/// The filesystem that holds `root`; none when it cannot be read.
fn filesystems(root: &Path) -> Vec<FilesystemUsage> {
    match probe_filesystem(root) {
        Ok(fs) => vec![FilesystemUsage {
            mount: fs.mount.to_string_lossy().into_owned(),
            total_bytes: fs.total_bytes,
            available_bytes: fs.available_bytes,
            used_bytes: fs.used_bytes,
        }],
        Err(e) => {
            warn!("disk report: {} cannot be read: {e}", root.display());
            Vec::new()
        }
    }
}

/// The footprint of each clone under `root` (one directory per Run), its
/// repository included; by run id. A hidden directory is not a Run: the
/// Dépôts de référence ([`super::reference::REFERENCE_DIR`]) are left out.
fn measure_clones(root: &Path) -> Vec<RunDisk> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut runs: Vec<RunDisk> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| {
            let run_id = e.file_name().to_string_lossy().into_owned();
            let footprint = walk_footprint(&e.path())?;
            Some(RunDisk { run_id, footprint })
        })
        .collect();
    runs.sort_by(|a, b| a.run_id.cmp(&b.run_id));
    runs
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAG: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55\n";

    #[test]
    fn a_run_id_never_walks_out_of_the_root() {
        assert!(plain_id("20261204-125339-20b12b5"));
        for id in ["", ".", "..", "../x", "a/b", "a\\b"] {
            assert!(!plain_id(id), "{id:?}");
        }
    }

    #[test]
    fn each_clone_is_measured_with_its_caches() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("r1/.pdo/runs/r1/worktree/target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("CACHEDIR.TAG"), TAG).unwrap();
        std::fs::write(target.join("blob"), [0u8; 100]).unwrap();
        std::fs::write(root.path().join("r1/README"), [0u8; 10]).unwrap();
        std::fs::create_dir_all(root.path().join("r0")).unwrap();
        std::fs::write(root.path().join("stray-file"), b"x").unwrap();
        let reference = root.path().join(super::super::reference::REFERENCE_DIR);
        std::fs::create_dir_all(&reference).unwrap();
        std::fs::write(reference.join("pack"), [0u8; 50]).unwrap();

        let runs = measure_clones(root.path());

        let ids: Vec<&str> = runs.iter().map(|r| r.run_id.as_str()).collect();
        assert_eq!(ids, ["r0", "r1"]);
        let tag = TAG.len() as u64;
        assert_eq!(runs[1].footprint.footprint_bytes, 100 + tag + 10);
        assert_eq!(runs[1].footprint.build_cache_bytes, 100 + tag);
        assert_eq!(runs[0].footprint.footprint_bytes, 0);
    }

    #[test]
    fn the_filesystem_of_the_root_is_read() {
        let root = tempfile::tempdir().unwrap();
        let fs = filesystems(root.path());
        assert_eq!(fs.len(), 1);
        assert!(fs[0].total_bytes > 0);
        assert!(filesystems(&root.path().join("gone")).is_empty());
    }
}
