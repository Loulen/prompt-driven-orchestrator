//! The `live/` and `out/` folders of the Tentatives running here, relayed to
//! the daemon at every beat and before a Point de reprise is pushed: the
//! daemon reads a node's live artifacts from its own copy of the Run
//! (ADR-0089), which nothing else fills while the node runs, and restores its
//! outputs from it when the node is relaunched on another Runner (CORE-505).
//!
//! Best-effort and idempotent: a report carries the files changed since the
//! last one that left (whole, compressed, within a budget), and the ones
//! gone; a report that could not leave is made again at the next beat, and
//! everything is sent again once the link is opened again. A daemon older
//! than the live event ignores it; the outputs go only to a daemon that
//! speaks [`OUTPUTS_RELAY_REVISION`](crate::domain::contract::OUTPUTS_RELAY_REVISION).

use std::path::{Path, PathBuf};

use tracing::{debug, warn};

use super::RunnerSide;
use crate::adapters::files;
#[cfg(test)]
use crate::domain::contract::FileBlob;
use crate::domain::contract::{AttemptKey, FromRunner, RunnerEvent};
use crate::domain::folder_relay::{
    forget_versions, is_scratch, plan, record, Fingerprint, RelayedFolder, MAX_RELAYED_FILES,
    REPORT_BUDGET_BYTES,
};

impl RunnerSide {
    /// Relay what changed in the `live/` folder, and the `out/` folder when
    /// the link carries it, of every Tentative running here; forget the ones
    /// that ended.
    pub(super) fn relay_folders(&self) {
        let mut live: Vec<AttemptKey> = self
            .tentatives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect();
        live.sort();
        live.dedup();
        self.folders_reported
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|(key, _), _| live.contains(key));
        let folders = RelayedFolder::relayed_on(self.link.revision());
        for key in live {
            if let Ok(run) = self.run(&key.run_id) {
                self.relay_tentative(&run.workspace_root, &key, &folders);
            }
        }
    }

    /// Relay the folders of the Tentatives of Run `run_id` running here: what
    /// a Point de reprise is pushed after, so that the daemon holds its
    /// outputs at the latest at each turn end.
    pub(super) fn relay_folders_of_run(&self, run_id: &str) {
        let keys: Vec<AttemptKey> = self
            .tentatives
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|k| k.run_id == run_id)
            .cloned()
            .collect();
        let Ok(run) = self.run(run_id) else {
            return;
        };
        let folders = RelayedFolder::relayed_on(self.link.revision());
        for key in keys {
            self.relay_tentative(&run.workspace_root, &key, &folders);
        }
    }

    fn relay_tentative(&self, workspace_root: &Path, key: &AttemptKey, folders: &[RelayedFolder]) {
        for &folder in folders {
            let dir = folder_dir(workspace_root, key, folder);
            self.relay_folder_of(key, folder, &dir);
        }
    }

    fn relay_folder_of(&self, key: &AttemptKey, folder: RelayedFolder, dir: &Path) {
        let at = (key.clone(), folder);
        let name = folder.dir_name();
        // From the listing to the record: a beat and a turn end relaying the
        // same folder at once never plan against each other's record (a
        // stale listing would say removed a file the other just sent), and
        // no report crosses the completion.
        let _gate = self.live_gate.lock().unwrap_or_else(|e| e.into_inner());
        let now = list(dir);
        let report = {
            let reported = self
                .folders_reported
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            plan(
                folder,
                reported.get(&at).unwrap_or(&Default::default()),
                &now,
                REPORT_BUDGET_BYTES,
            )
        };
        for (path, len) in &report.too_large {
            warn!("{key}: {name}/{path} ({len} bytes) is too large to relay to the daemon");
        }
        let mut sent: Vec<(String, Fingerprint)> = report
            .too_large
            .iter()
            .filter_map(|(path, _)| now.iter().find(|(p, _)| p == path).cloned())
            .collect();
        if report.is_empty() {
            if !sent.is_empty() {
                let mut reported = self
                    .folders_reported
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                record(reported.entry(at).or_default(), &report, &sent);
            }
            return;
        }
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
        let event = match folder {
            RelayedFolder::Live => RunnerEvent::LiveArtifacts {
                key: key.clone(),
                files: blobs,
                removed: report.removed.clone(),
            },
            RelayedFolder::Outputs => RunnerEvent::OutputsChanged {
                key: key.clone(),
                files: blobs,
                removed: report.removed.clone(),
            },
        };
        let sequenced = self.embedded.record(event);
        if !self.send(&FromRunner::Event(sequenced)) {
            debug!("{key}: {name}/ not relayed, the link is down");
            return;
        }
        let mut reported = self
            .folders_reported
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        record(reported.entry(at).or_default(), &report, &sent);
    }

    /// The link was opened again (to a daemon that may have restarted):
    /// every relayed file is sent again, and a file removed while the link
    /// was down is still said removed.
    pub(super) fn forget_folder_reports(&self) {
        let _gate = self.live_gate.lock().unwrap_or_else(|e| e.into_inner());
        for reported in self
            .folders_reported
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values_mut()
        {
            forget_versions(reported);
        }
    }
}

/// Where Tentative `key` keeps `folder` in the Runner's clone.
fn folder_dir(workspace_root: &Path, key: &AttemptKey, folder: RelayedFolder) -> PathBuf {
    pdo_workspace::domain::worktree_layout::worktree_dir_for_run(workspace_root, &key.run_id)
        .join(pdo_workspace::domain::worktree_layout::RUN_ARTIFACTS_RELATIVE)
        .join(&key.node_id)
        .join(format!("iter-{}", key.iter))
        .join(folder.dir_name())
}

/// The regular files under `dir` (paths relative to it, sorted), scratch
/// files and links aside, at most [`MAX_RELAYED_FILES`].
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
        if out.len() >= MAX_RELAYED_FILES {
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
    fn the_relayed_folders_are_the_iterations_in_the_runs_worktree() {
        let key = AttemptKey::new("r1", "n", 2, 1);
        let live = folder_dir(Path::new("/root"), &key, RelayedFolder::Live);
        assert!(
            live.ends_with(".pdo/runs/r1/worktree/.pdo/artifacts/n/iter-2/live"),
            "{}",
            live.display()
        );
        let out = folder_dir(Path::new("/root"), &key, RelayedFolder::Outputs);
        assert!(
            out.ends_with(".pdo/runs/r1/worktree/.pdo/artifacts/n/iter-2/out"),
            "{}",
            out.display()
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
