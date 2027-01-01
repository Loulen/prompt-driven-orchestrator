//! The knobs of the daemon the run context reads, set once at its composition.

use std::path::PathBuf;

/// The daemon's knobs the context reads.
#[derive(Debug, Clone, Default)]
pub struct RunsOptions {
    pub daemon_port: u16,
    /// The default tier of the Public URL: the machine's address, computed at
    /// boot from where the daemon listens. `None`: `http://localhost:<daemon_port>`.
    pub public_url_default: Option<String>,
    /// Extra WebSocket origins (`PDO_ALLOWED_WS_ORIGINS`), parsed at boot.
    pub allowed_ws_origins: Vec<String>,
    /// The daemon's repo root (its cwd): the default repository of a Run
    /// that names none.
    pub repo_root: PathBuf,
    /// The daemon's home root, which holds the durable store of the Runs
    /// archived (ADR-0020). `None`: `$HOME`.
    pub home_root: Option<PathBuf>,
    /// Debug-only: the first stale sweep panics (see [`Runs::arm_stale_panic`]).
    pub panic_on_stale_sweep: bool,
    /// Debug-only: the first spawn panics in its post-worktree span.
    pub panic_on_spawn: bool,
}
