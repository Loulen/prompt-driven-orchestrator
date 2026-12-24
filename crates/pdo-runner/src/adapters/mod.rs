//! The adapters of the runner context: the in-memory transport, the
//! embedded Runner, the daemon's end of a Runner an extension provides
//! ([`remote`]), the `pdo runner` mode that executes Runs in another process
//! ([`runner_mode`]), and the files and git they exchange ([`files`]).

pub mod disk;
pub mod embedded;
pub mod files;
pub mod host_diagnostics;
pub mod in_memory_transport;
pub(crate) mod port_pipe;
pub mod private_dirs;
pub mod processes;
pub mod remote;
pub mod resume_point;
pub mod routed_tmux;
pub mod runner_mode;
pub mod transcript_files;
pub mod worktree_wire;
