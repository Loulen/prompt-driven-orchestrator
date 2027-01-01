//! What the Sessions hébergées need from the outside world: the Runs that
//! execute them, and the records a daemon before the Runs de session left.

use std::path::PathBuf;

use pdo_extension_api::{HostedConfig, HostedRefusal, OpenSession};
use pdo_kernel::Actor;

use crate::application::ports::BoxFuture;
use crate::domain::hosted::HostedRecord;

/// The records left by a daemon before the Runs de session, and their state
/// folders: under the daemon's `~/.pdo/`.
pub trait HostedStore: Send + Sync {
    /// Every record, in the order the sessions were opened.
    fn load(&self) -> Vec<HostedRecord>;

    /// Write `record`, replacing the one of the same id.
    fn save(&self, record: &HostedRecord) -> Result<(), String>;

    /// Forget the record `id` and its state folder.
    fn remove(&self, id: &str);

    /// The state folder of the session `id`: its Artefacts live. Not created.
    fn state_dir(&self, id: &str) -> PathBuf;
}

/// The Runs de session (implemented by the `run` side): each gesture writes
/// what happened in the Run's log, from which the session's record follows in
/// the [`HostedRegistry`](super::HostedRegistry) before the gesture answers.
/// No gesture asks an Operation: the caller did.
pub trait HostedRuns: Send + Sync {
    /// Why no session opens in a folder of the daemon's machine now; `None`
    /// when one can.
    fn path_refused(&self) -> Option<String>;

    /// Create the Run of the session `open` asks for, and start it when there
    /// is a place for it. The id of the session.
    fn open<'a>(
        &'a self,
        extension: &'a str,
        actor: &'a Actor,
        open: &'a OpenSession,
    ) -> BoxFuture<'a, Result<String, HostedRefusal>>;

    /// Start the ended session of the Run `run_id` again, for `actor`.
    fn relaunch<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// Bring it back on a Runner once set aside, for `actor`, with the
    /// `answer` its agent reads first.
    fn resume<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        answer: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// End it, for `actor`.
    fn terminate<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// `config` is its configuration, for its next launch.
    fn configure<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        config: &'a HostedConfig,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// `zoom` percent is its Zoom du terminal.
    fn zoom<'a>(
        &'a self,
        run_id: &'a str,
        actor: &'a Actor,
        zoom: u16,
    ) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// Erase its Run, once ended: its log, its files, its branch.
    fn forget<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<(), HostedRefusal>>;

    /// Its process is gone, seen by the watch.
    fn exited<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, ()>;

    /// Why each of the Runs `run_ids` still waits may have changed: read it
    /// again.
    fn refresh_waits<'a>(&'a self, run_ids: &'a [String]) -> BoxFuture<'a, ()>;

    /// Whether the daemon knows the harness `name`.
    fn knows_harness<'a>(&'a self, name: &'a str) -> BoxFuture<'a, bool>;

    /// A session recorded before the Runs de session gave its place back:
    /// what waits for one may start.
    fn place_freed(&self);
}
