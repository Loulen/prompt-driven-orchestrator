//! A Run's **durable store** (ADR-0020): where its archiving keeps its
//! outputs and its Transcript gardé, under the daemon's home root. The home
//! root is the daemon's, not the process `$HOME`: a daemon given its own home
//! (a test's, an e2e suite's) keeps its archived Runs there.

use std::path::{Path, PathBuf};

use crate::Runs;

/// The folder of the Transcript gardé in a Run's durable store.
pub const KEPT_TRANSCRIPTS: &str = "transcripts";

/// The process `$HOME`, for the reads that have no daemon (the CLI) and the
/// default of a daemon given no home root.
pub fn dirs_next_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

/// The durable store of `run_id` under the home root `home`. Under the home,
/// so it survives `cleanup_run`'s removal of `<repo>/.pdo/runs/<id>`. `None`
/// when there is no home: callers skip, never fail a teardown.
pub fn durable_run_dir(home: Option<&Path>, run_id: &str) -> Option<PathBuf> {
    home.map(|home| home.join(".pdo").join("runs").join(run_id))
}

/// A Run's **Transcript gardé**, in its durable store under `home`.
pub fn kept_transcripts_dir(home: Option<&Path>, run_id: &str) -> Option<PathBuf> {
    durable_run_dir(home, run_id).map(|durable| durable.join(KEPT_TRANSCRIPTS))
}

impl Runs {
    /// The daemon's home root: the one it was given, else `$HOME`.
    pub fn home_root(&self) -> Option<&Path> {
        self.options.home_root.as_deref()
    }

    /// The durable store of `run_id`, under the daemon's home root.
    pub fn durable_run_dir(&self, run_id: &str) -> Option<PathBuf> {
        durable_run_dir(self.home_root(), run_id)
    }

    /// The Transcript gardé of `run_id`, under the daemon's home root.
    pub fn kept_transcripts_dir(&self, run_id: &str) -> Option<PathBuf> {
        kept_transcripts_dir(self.home_root(), run_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_durable_store_is_under_the_given_home() {
        let home = Path::new("/h");
        assert_eq!(
            durable_run_dir(Some(home), "r1"),
            Some(PathBuf::from("/h/.pdo/runs/r1"))
        );
        assert_eq!(
            kept_transcripts_dir(Some(home), "r1"),
            Some(PathBuf::from("/h/.pdo/runs/r1/transcripts"))
        );
    }

    #[test]
    fn there_is_no_durable_store_without_a_home() {
        assert_eq!(durable_run_dir(None, "r1"), None);
        assert_eq!(kept_transcripts_dir(None, "r1"), None);
    }
}
