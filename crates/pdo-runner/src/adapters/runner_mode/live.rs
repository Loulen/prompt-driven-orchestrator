//! The `live/` folders of the Tentatives running here, relayed to the daemon
//! at every beat (ADR-0089): the daemon reads a node's live artifacts from
//! its own copy of the Run, which nothing else fills while the node runs.
//!
//! Best-effort and idempotent: a report carries the files changed since the
//! last one that left (whole, compressed, within a budget), and the ones
//! gone; a report that could not leave is made again at the next beat, and
//! everything is sent again once the link is opened again. A daemon older
//! than the event ignores it.

use std::path::{Path, PathBuf};

use tracing::{debug, warn};

use super::RunnerSide;
use crate::adapters::files;
#[cfg(test)]
use crate::domain::contract::FileBlob;
use crate::domain::contract::{AttemptKey, FromRunner, RunnerEvent};
use crate::domain::live_relay::{
    is_scratch, plan, record, Fingerprint, LIVE_REPORT_BUDGET_BYTES, MAX_LIVE_FILES,
};

impl RunnerSide {
    /// Relay what changed in the `live/` folder of every Tentative running
    /// here; forget the ones that ended.
    pub(super) fn relay_live(&self) {
        let mut live: Vec<AttemptKey> = self
            .tentatives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect();
        live.sort();
        live.dedup();
        self.live_reported
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|key, _| live.contains(key));
        for key in live {
            let Ok(run) = self.run(&key.run_id) else {
                continue;
            };
            let dir = live_dir(&run.workspace_root, &key);
            self.relay_live_of(&key, &dir);
        }
    }

    fn relay_live_of(&self, key: &AttemptKey, dir: &Path) {
        let now = list(dir);
        let report = {
            let reported = self.live_reported.lock().unwrap_or_else(|e| e.into_inner());
            plan(
                reported.get(key).unwrap_or(&Default::default()),
                &now,
                LIVE_REPORT_BUDGET_BYTES,
            )
        };
        for (path, len) in &report.too_large {
            warn!("{key}: live/{path} ({len} bytes) is too large to relay to the daemon");
        }
        let mut sent: Vec<(String, Fingerprint)> = report
            .too_large
            .iter()
            .filter_map(|(path, _)| now.iter().find(|(p, _)| p == path).cloned())
            .collect();
        if report.is_empty() {
            if !sent.is_empty() {
                let mut reported = self.live_reported.lock().unwrap_or_else(|e| e.into_inner());
                record(reported.entry(key.clone()).or_default(), &report, &sent);
            }
            return;
        }
        let _gate = self.live_gate.lock().unwrap_or_else(|e| e.into_inner());
        // Its completion was asked meanwhile: it carries these files.
        let still_live = self
            .tentatives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .any(|k| k == key);
        if !still_live {
            return;
        }
        let mut blobs = Vec::new();
        for (path, print) in &report.send {
            let file = dir.join(path);
            // Gone, unreadable, or written again since the listing: the next
            // beat sends it as it is then.
            let Some(blob) = files::gzip_blob(&file, path) else {
                continue;
            };
            let unchanged = std::fs::symlink_metadata(&file)
                .is_ok_and(|meta| meta.is_file() && fingerprint(&meta) == *print);
            if unchanged {
                blobs.push(blob);
                sent.push((path.clone(), *print));
            }
        }
        let event = RunnerEvent::LiveArtifacts {
            key: key.clone(),
            files: blobs,
            removed: report.removed.clone(),
        };
        let sequenced = self.embedded.record(event);
        if !self.send(&FromRunner::Event(sequenced)) {
            debug!("{key}: live artifacts not relayed, the link is down");
            return;
        }
        let mut reported = self.live_reported.lock().unwrap_or_else(|e| e.into_inner());
        record(reported.entry(key.clone()).or_default(), &report, &sent);
    }

    /// The link was opened again (to a daemon that may have restarted):
    /// every live file is sent again.
    pub(super) fn forget_live_reports(&self) {
        self.live_reported
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

/// Where Tentative `key` publishes its live artifacts in the Runner's clone.
fn live_dir(workspace_root: &Path, key: &AttemptKey) -> PathBuf {
    pdo_workspace::domain::worktree_layout::worktree_dir_for_run(workspace_root, &key.run_id)
        .join(pdo_workspace::domain::worktree_layout::RUN_ARTIFACTS_RELATIVE)
        .join(&key.node_id)
        .join(format!("iter-{}", key.iter))
        .join(LIVE_DIR)
}

/// The folder of an iteration a node publishes its live artifacts in: the
/// pipeline context's `LIVE_DIR`, which this context does not depend on.
const LIVE_DIR: &str = "live";

/// The regular files under `dir` (paths relative to it, sorted), scratch
/// files and links aside, at most [`MAX_LIVE_FILES`].
fn list(dir: &Path) -> Vec<(String, Fingerprint)> {
    let mut out = Vec::new();
    list_into(dir, Path::new(""), &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn list_into(dir: &Path, rel: &Path, out: &mut Vec<(String, Fingerprint)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        if out.len() >= MAX_LIVE_FILES {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if is_scratch(&name) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let rel = rel.join(&name);
        if meta.is_dir() {
            list_into(&entry.path(), &rel, out);
        } else if meta.is_file() {
            out.push((rel.to_string_lossy().to_string(), fingerprint(&meta)));
        }
    }
}

fn fingerprint(meta: &std::fs::Metadata) -> Fingerprint {
    let modified_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos() as i128);
    #[cfg(unix)]
    let inode = std::os::unix::fs::MetadataExt::ino(meta);
    #[cfg(not(unix))]
    let inode = 0;
    Fingerprint {
        len: meta.len(),
        modified_ns,
        inode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob_text(blob: &FileBlob) -> String {
        use std::io::Read;
        let mut out = String::new();
        flate2::read::GzDecoder::new(blob.bytes.as_slice())
            .read_to_string(&mut out)
            .unwrap();
        out
    }

    #[test]
    fn the_listing_keeps_files_and_folders_and_leaves_scratch_and_links_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("status.md"), "up").unwrap();
        std::fs::write(dir.path().join(".status.md.part"), "half").unwrap();
        std::fs::write(dir.path().join("status.md.tmp"), "half").unwrap();
        std::fs::create_dir_all(dir.path().join("shots")).unwrap();
        std::fs::write(dir.path().join("shots/one.png"), "png").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hostname", dir.path().join("link.md")).unwrap();
        let listed: Vec<String> = list(dir.path()).into_iter().map(|(p, _)| p).collect();
        assert_eq!(listed, vec!["shots/one.png", "status.md"]);
    }

    #[test]
    fn a_missing_folder_lists_nothing() {
        assert!(list(Path::new("/nonexistent/live")).is_empty());
    }

    #[test]
    fn the_live_folder_is_the_iterations_in_the_runs_worktree() {
        let key = AttemptKey::new("r1", "n", 2, 1);
        let dir = live_dir(Path::new("/root"), &key);
        assert!(
            dir.ends_with(".pdo/runs/r1/worktree/.pdo/artifacts/n/iter-2/live"),
            "{}",
            dir.display()
        );
    }

    #[test]
    fn a_blob_is_compressed_whole() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("status.md"), "# up").unwrap();
        let blob = files::gzip_blob(&dir.path().join("status.md"), "status.md").unwrap();
        assert!(blob.gzip && blob.overwrite);
        assert_eq!(blob_text(&blob), "# up");
    }
}
