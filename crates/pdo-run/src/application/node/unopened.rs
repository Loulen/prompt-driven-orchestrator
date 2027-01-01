//! The mark of a session that never opened (CORE-776): a file in the Run's
//! folder, put there before the node's `NodeStarted` is written, and deleted by
//! the first line the session runs. A `NodeStarted` only reserves the launch:
//! the mark still there after a stop of the daemon says that no agent ever
//! left. Its absence says nothing (an older launch, a file lost), and the node
//! is then read as one whose session died.

use std::path::{Path, PathBuf};

use tracing::warn;

/// Where the mark of `session` is, in the folder of its Run: out of every
/// tree an agent works in.
pub fn mark_path(run_dir: &Path, session: &str) -> PathBuf {
    run_dir.join(format!(".unopened-{session}"))
}

/// `session` is about to be reserved, then launched.
pub(crate) fn mark(run_dir: &Path, session: &str) {
    let path = mark_path(run_dir, session);
    if let Err(e) = std::fs::write(&path, "") {
        warn!(
            "{}: a stop before the launch won't show: {e}",
            path.display()
        );
    }
}

/// The launch of `session` was answered, or given up.
pub(crate) fn clear(run_dir: &Path, session: &str) {
    let path = mark_path(run_dir, session);
    match std::fs::remove_file(&path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            warn!("{}: not removed: {e}", path.display());
        }
        _ => {}
    }
}

pub(crate) fn is_marked(run_dir: &Path, session: &str) -> bool {
    mark_path(run_dir, session).exists()
}
