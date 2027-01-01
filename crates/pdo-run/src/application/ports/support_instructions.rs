//! What the session context gives the Run of an Agent de support.

use std::path::Path;

use super::BoxFuture;

/// The instructions of an Agent de support.
pub trait SupportInstructions: Send + Sync {
    /// What the agent working in `dir` reads from the instructions file of its
    /// harness, its skills delivered into `dir` first. `away`: its Runner is
    /// another machine than the daemon's.
    fn instructions<'a>(
        &'a self,
        dir: &'a Path,
        away: bool,
    ) -> BoxFuture<'a, Result<String, String>>;
}
