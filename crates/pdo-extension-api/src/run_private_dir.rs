//! The Dossier privé of a Run: a folder of its own, outside its worktree,
//! readable by the user its sessions run as and nobody else, made before its
//! first Node and gone with it. An extension names it in a variable
//! ([`RUN_PRIVATE_DIR`]); a `pdo runner` whose sessions run under another Unix
//! user makes it itself ([`RunnerPrivateDirs`]).

use std::fmt;
use std::path::PathBuf;

/// How an extension names the Dossier privé of the Run in the value of a
/// variable it adds to a session ([`Extension::node_env`](crate::Extension::node_env),
/// [`Extension::session_env`](crate::Extension::session_env)): written alone
/// or inside a path (`{run_private_dir}/config`). The Runner that carries the
/// Run replaces it by the folder's absolute path at every launch, resume and
/// Retry included, on the host and in a Sandbox: the extension never knows the
/// path, which only means something on that Runner. A session outside a Run
/// has no such folder: the text stays as it is.
pub const RUN_PRIVATE_DIR: &str = "{run_private_dir}";

/// Who makes and removes the Dossiers privés of a `pdo runner`'s Runs, for an
/// extension whose sessions do not run as the Runner's own user
/// ([`Extension::runner_private_dirs`](crate::Extension::runner_private_dirs)).
/// Without one, the core makes `<root>/.private/<run id>` as the Runner's user.
///
/// Both methods run on a blocking thread of the Runner and may be called again
/// for the same Run, after a restart included: neither may rely on what this
/// process remembers.
pub trait RunnerPrivateDirs: Send + Sync {
    /// Make the folder of `run_id` if it does not exist, and answer its
    /// absolute path: outside the Run's workspace, owned by the user its
    /// sessions run as, closed to every other (`0700`), its own for each Run.
    /// Called when the Run is prepared, then before each of its sessions: the
    /// content already there stays. `Err(reason)` fails the preparation or the
    /// launch, with that reason.
    fn create(&self, run_id: &str) -> Result<PathBuf, String>;

    /// Remove the folder of `run_id` and all it holds, once the Run's sessions
    /// are stopped: it is archived, forgotten or no longer this Runner's.
    /// `Ok` when there is none. `Err(reason)`: something of it is left; the
    /// core keeps the Run's workspace and asks again the next time the daemon
    /// tells the Runner which Runs it holds.
    fn remove(&self, run_id: &str) -> Result<(), String>;
}

impl fmt::Debug for dyn RunnerPrivateDirs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RunnerPrivateDirs")
    }
}
