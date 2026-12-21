//! What the platform context needs from the outside, as traits. The adapters of
//! `adapters/` implement the technical ones (SQLite, files, processes, HTTP);
//! the contexts downstream implement the ones about them (the Runs, the
//! instance settings). The composition root plugs them in as `Arc<dyn Port>`.

use std::ffi::OsString;
use std::future::Future;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use pdo_kernel::sent_files::SentFile;

use crate::domain::attempt::UpdateAttempt;
use crate::domain::audit::{AuditEntry, AuditFilter, NewAuditEntry};
use crate::domain::install::{InstallMethod, Supervision};
use crate::domain::page_mount::{MountError, PageMount};
use crate::domain::release::Release;
use crate::domain::service_unit::PortState;
use crate::domain::update_check::UpdateCache;
use crate::domain::update_plan::UpdatePlan;
use crate::domain::update_snapshot::{ReadyMarker, UpdateSnapshot};

/// The future a port returns: boxed, so the port stays object-safe.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A storage failure, with the message the log shows.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct StorageError(pub String);

/// Why a mount could not be stored.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InsertError {
    /// The name is taken.
    #[error("duplicate page mount")]
    Duplicate,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// Where page mounts are kept.
pub trait PageMountRepository: Send + Sync {
    /// Create the storage if it does not exist yet.
    fn init(&self) -> BoxFuture<'_, Result<(), StorageError>>;
    /// Store a new mount; [`InsertError::Duplicate`] when its name is taken.
    fn insert<'a>(&'a self, mount: &'a PageMount) -> BoxFuture<'a, Result<(), InsertError>>;
    /// Store `mount` in place of the mount of its name, at once (a reader
    /// finds one or the other, never none), or as a new one.
    fn replace<'a>(&'a self, mount: &'a PageMount) -> BoxFuture<'a, Result<(), StorageError>>;
    fn get<'a>(&'a self, name: &'a str) -> BoxFuture<'a, Result<Option<PageMount>, StorageError>>;
    /// Every mount, by name.
    fn list(&self) -> BoxFuture<'_, Result<Vec<PageMount>, StorageError>>;
    /// Remove a mount, returning what was removed.
    fn remove<'a>(
        &'a self,
        name: &'a str,
    ) -> BoxFuture<'a, Result<Option<PageMount>, StorageError>>;
    /// Remove every mount a Run made; how many went.
    fn remove_for_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Result<u64, StorageError>>;
    /// Set the owner and the Projet of the mount `name`: what a mount older
    /// than them takes from its Run.
    fn place<'a>(
        &'a self,
        name: &'a str,
        owner: Option<&'a pdo_kernel::Actor>,
        project_id: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), StorageError>>;
}

/// A file read beneath a mount.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFile {
    pub contents: Vec<u8>,
    /// The name the content type is guessed from (`index.html` for a directory).
    pub mime_path: PathBuf,
}

/// The files behind the mounts.
pub trait PageFiles: Send + Sync {
    /// The canonical form of a directory to mount, refused when it is not one.
    fn canonical_directory(&self, directory: &Path) -> Result<PathBuf, MountError>;
    /// Read the file `components` names beneath the mount root, never leaving
    /// it and never following a symlink. `Ok(None)` when there is no such file.
    fn read<'a>(
        &'a self,
        root: &'a Path,
        components: &'a [OsString],
    ) -> BoxFuture<'a, Result<Option<PageFile>, StorageError>>;
    /// Whether [`Self::read`] would find a file there, without reading it.
    fn exists<'a>(&'a self, root: &'a Path, components: &'a [OsString]) -> BoxFuture<'a, bool>;
    /// Keep the files of a page sent with its mount (by a node on a Runner
    /// whose disk the daemon does not share) in a folder of the daemon's own:
    /// the directory to mount.
    fn store_sent(&self, name: &str, files: &[SentFile]) -> Result<PathBuf, MountError>;
    /// Remove the folder [`Self::store_sent`] made for a page no longer
    /// mounted; any other directory is left alone.
    fn discard_sent(&self, directory: &Path);
}

/// The Runs, as the platform sees them. Implemented by the `run` context.
pub trait Runs: Send + Sync {
    /// Accept the claim of an agent to speak from the live session of
    /// `node_id` in `run_id`, or refuse it with the reason.
    fn verify<'a>(&'a self, run_id: &'a str, node_id: &'a str)
        -> BoxFuture<'a, Result<(), String>>;
    /// Journal, in the Run's event log, a command the agent of that session
    /// issued about a page mount.
    fn record_command<'a>(
        &'a self,
        run_id: &'a str,
        node_id: &'a str,
        command: &'a str,
        page_mount: serde_json::Value,
    ) -> BoxFuture<'a, Result<(), String>>;
    /// How many Runs are live (running, awaiting the user, paused).
    fn count_live(&self) -> BoxFuture<'_, usize>;
    /// The ids of the nodes of `run_id`; `None` when there is no such Run.
    fn node_ids<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Option<Vec<String>>>;
    /// The Projets `run_id` was launched in; none for an unknown Run or a Run
    /// launched in no Projet.
    fn projects_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Vec<String>>;
    /// Who created `run_id`; `None` for an unknown Run or one that names
    /// nobody.
    fn creator_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Option<pdo_kernel::Actor>>;
    /// The provided Runner `run_id` runs on; `None` for the embedded one,
    /// on the daemon's machine.
    fn provided_runner_of(&self, run_id: &str) -> Option<String>;
}

/// The out-of-Run audit journal.
pub trait AuditLog: Send + Sync {
    /// Create the storage if it does not exist yet.
    fn init(&self) -> BoxFuture<'_, Result<(), StorageError>>;
    /// Write one row, stamped now.
    fn record(&self, entry: NewAuditEntry) -> BoxFuture<'_, Result<(), StorageError>>;
    /// The rows the filter selects, newest first.
    fn list<'a>(
        &'a self,
        filter: &'a AuditFilter,
    ) -> BoxFuture<'a, Result<Vec<AuditEntry>, StorageError>>;
}

/// The `update_check` instance setting. Implemented by the `settings` context.
pub trait UpdateCheckSetting: Send + Sync {
    /// Whether the version check may run, resolved fresh (`stored → env →
    /// default`) so a toggle takes effect without a restart.
    fn enabled(&self) -> BoxFuture<'_, bool>;
}

/// The `public_url` instance setting. Implemented by the `settings` context.
pub trait PublicUrlSetting: Send + Sync {
    /// The address humans open PDO at, resolved fresh (`stored → env →
    /// default`) so a change takes effect without a restart.
    fn resolve(&self) -> BoxFuture<'_, String>;

    /// The Pages domain, the domain of the mounts de port, resolved fresh
    /// (`stored → env → default`, the default derived from the Public URL).
    /// `None` when the stored tier cannot be read: no value is guessed.
    fn pages_domain(&self) -> BoxFuture<'_, Option<String>>;
}

/// A byte stream to the app of a mount de port.
pub trait PortStream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}

impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> PortStream for T {}

/// Why the app of a mount de port cannot be reached: what its 502 says.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("cannot reach port {port} on {machine}: {reason}")]
pub struct DialError {
    pub cause: crate::domain::port_proxy::DialCause,
    pub port: u16,
    /// The machine the app should run on, as a human names it; a name
    /// between backticks reads as code on the 502.
    pub machine: String,
    pub reason: String,
}

/// Opens one connection to the port of a mount de port, on the machine of the
/// session that mounted it: the daemon's loopback, or the loopback of the
/// Runner its Run is on now, through the link that Runner opened.
pub trait PortDialer: Send + Sync {
    fn dial<'a>(
        &'a self,
        mount: &'a PageMount,
        port: u16,
    ) -> BoxFuture<'a, Result<Box<dyn PortStream>, DialError>>;
}

/// The release source. `token`: the release channel's identifier, presented
/// as a `Bearer`; `None`: no authentication.
pub trait ReleaseSource: Send + Sync {
    /// The latest published version at `url`.
    fn latest<'a>(
        &'a self,
        url: &'a str,
        token: Option<&'a str>,
    ) -> BoxFuture<'a, Result<String, String>>;
    /// The published releases listed at `url`.
    fn releases<'a>(
        &'a self,
        url: &'a str,
        token: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Vec<Release>, String>>;
}

/// The update journal: the check cache, the last attempt, the scripts and logs.
pub trait UpdateJournal: Send + Sync {
    /// `false` when there is nowhere to write it (no home directory).
    fn is_available(&self) -> bool;
    fn read_cache(&self) -> Option<UpdateCache>;
    fn write_cache(&self, cache: &UpdateCache) -> Result<(), String>;
    fn read_attempt(&self) -> Option<UpdateAttempt>;
    fn write_attempt(&self, attempt: &UpdateAttempt) -> Result<(), String>;
    /// Where the attempt record lives.
    fn attempt_path(&self) -> PathBuf;
    /// Where the log of an attempt lives.
    fn log_path(&self, attempt_id: &str) -> PathBuf;
    /// Write the script of an attempt; where it was written.
    fn write_script(&self, attempt_id: &str, script: &str) -> Result<PathBuf, String>;
    /// Append a line to an attempt's log, best-effort.
    fn append_log(&self, attempt_id: &str, line: &str);
    /// An attempt's log; `Ok(None)` when there is none.
    fn read_log(&self, attempt_id: &str) -> Result<Option<String>, String>;
    /// Where the snapshot of the Retour automatique is kept (one at a time).
    fn snapshot_dir(&self) -> PathBuf;
    /// Where the daemon listening on `port` writes its readiness marker.
    fn ready_marker_path(&self, port: u16) -> PathBuf;
    /// Write the readiness marker of the daemon listening on `port`.
    fn write_ready_marker(&self, port: u16, marker: &ReadyMarker) -> Result<(), String>;
}

/// What keeps the databases and the binary before an Update, for the Retour
/// automatique.
pub trait UpdateSnapshotter: Send + Sync {
    /// Replace the snapshot in `dir` with a consistent copy of every database
    /// and a copy of the binary at `exe`.
    fn take<'a>(
        &'a self,
        dir: &'a Path,
        exe: &'a Path,
    ) -> BoxFuture<'a, Result<UpdateSnapshot, String>>;
}

/// An executor that was spawned and runs on its own.
pub trait RunningExecutor: Send {
    fn pid(&self) -> u32;
    /// Block until it exits; its exit code (`-1` when killed by a signal),
    /// `None` when it cannot be waited on.
    fn wait(self: Box<Self>) -> Option<i32>;
}

/// What runs an update plan, detached from the daemon.
pub trait UpdateExecutor: Send + Sync {
    /// `release_token`: the release channel's identifier, handed to the
    /// executor's environment under `PDO_GITHUB_TOKEN` (`None`: removed from
    /// it). It never travels in the plan, so never in the script nor its log.
    fn spawn(
        &self,
        plan: &UpdatePlan,
        script: &Path,
        release_token: Option<&str>,
    ) -> Result<Box<dyn RunningExecutor>, String>;
}

/// How this binary was installed and is supervised.
pub trait Installation: Send + Sync {
    fn method(&self) -> InstallMethod;
    fn supervision(&self) -> Supervision;
    /// The path the binary was invoked by (never the resolved Cellar target).
    fn invoked_exe(&self) -> Option<PathBuf>;
}

/// Outcome of a spawned side-effect command (`systemctl` / `loginctl` / `launchctl`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmdOutcome {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// The host `pdo service` installs the unit on.
///
/// Everything non-hermetic (exe/cwd/home/user lookup, port probe, file read and write,
/// command spawn) goes through this port, so the suite never runs a real
/// `systemctl`/`launchctl` or touches `~/.config`.
pub trait ServiceHost {
    /// Path of the running `pdo` binary — the unit's `ExecStart`.
    fn current_exe(&self) -> anyhow::Result<PathBuf>;
    /// Current working directory — the unit's `WorkingDirectory` (→ repo_root).
    fn current_dir(&self) -> anyhow::Result<PathBuf>;
    /// Directory holding `node`, or `None` when it isn't on `$PATH`.
    fn node_dir(&self) -> Option<PathBuf>;
    /// `$XDG_CONFIG_HOME`-resolved config home (systemd unit lives under it).
    fn config_home(&self) -> anyhow::Result<PathBuf>;
    /// `$HOME` — launchd plist location + the plist's `HOME` env var.
    fn home(&self) -> anyhow::Result<PathBuf>;
    /// `$USER` — for `loginctl enable-linger $USER`.
    fn user(&self) -> anyhow::Result<String>;
    /// Classify the address the service daemon would occupy.
    fn probe_port(&self, addr: SocketAddr) -> PortState;
    /// Read a unit/plist file; `None` when it is absent.
    fn read_file(&self, path: &Path) -> anyhow::Result<Option<String>>;
    /// Write a unit/plist file, creating parent dirs.
    fn write_file(&self, path: &Path, contents: &str) -> anyhow::Result<()>;
    /// Remove a unit/plist file (uninstall); Ok if already absent.
    fn remove_file(&self, path: &Path) -> anyhow::Result<()>;
    /// Run a side-effect command, capturing its outcome.
    fn run_cmd(&self, program: &str, args: &[&str]) -> anyhow::Result<CmdOutcome>;
}

/// The last Destination de bug report each Actor sent to: « Send to »
/// starts on it.
pub trait BugReportChoices: Send + Sync {
    /// Create the storage if it does not exist yet.
    fn init(&self) -> BoxFuture<'_, Result<(), StorageError>>;
    /// The destination `actor` chose last; `None` while it never chose.
    fn last<'a>(
        &'a self,
        actor: &'a pdo_kernel::Actor,
    ) -> BoxFuture<'a, Result<Option<String>, StorageError>>;
    /// Remember `destination` as `actor`'s last choice.
    fn remember<'a>(
        &'a self,
        actor: &'a pdo_kernel::Actor,
        destination: &'a str,
    ) -> BoxFuture<'a, Result<(), StorageError>>;
}
