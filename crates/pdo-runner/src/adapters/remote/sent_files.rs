//! Files of a Run's worktree sent to its Runner while a session works there
//! (a « Fichier importé en cours de Run »): the seed's request, that a Runner
//! takes at any time, without a launch.

use std::path::PathBuf;

use anyhow::Context;

use super::RemoteRunner;
use crate::domain::contract::FileBlob;

impl RemoteRunner {
    /// `files`, relative to the Run's worktree, from the mirror to the same
    /// place on the Runner, in that order. Each replaces the Runner's copy:
    /// a send the daemon gave up on may have left one there. A batch is
    /// waited for as long as a command, and the first one the Runner does not
    /// take ends the send.
    pub(super) fn send_mirrored(&self, run_id: &str, files: &[PathBuf]) -> anyhow::Result<()> {
        let root = self.placement(run_id)?.daemon_root;
        let worktree = self.mirror_worktree(run_id)?;
        let blobs = files
            .iter()
            .map(|file| {
                let path = worktree.join(file);
                let bytes =
                    std::fs::read(&path).with_context(|| format!("read {}", path.display()))?;
                Ok(FileBlob {
                    path: path.strip_prefix(&root)?.to_string_lossy().into_owned(),
                    bytes,
                    gzip: false,
                    link: None,
                    overwrite: true,
                    dir: false,
                })
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        self.seed_files(run_id, blobs, None, self.wiring.timeouts.command)
    }
}
