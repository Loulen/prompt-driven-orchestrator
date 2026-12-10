//! The sandbox operations of a Runner: a sandboxed Run's container, its
//! staged home, and where the Run's harness transcripts are.

use std::path::{Path, PathBuf};

use pdo_sandbox::domain::frozen::FrozenSandbox;
use pdo_sandbox::domain::mode::SandboxMode;

use super::BoxFuture;

/// Where a harness's own stores sit for a Run, as the Runner reports them.
pub use pdo_sandbox::adapters::staging::stores::HarnessStores;

/// What a Run's container is prepared from: the Run's frozen choice and
/// paths. The host facts (uid, gid, the binary, the image env tiers, the
/// home) are the Runner's own.
#[derive(Debug, Clone)]
pub struct SandboxRequest {
    pub run_id: String,
    pub mode: SandboxMode,
    pub frozen: FrozenSandbox,
    pub repo_root: PathBuf,
    pub run_worktree: PathBuf,
    /// The `.git` of every writable secondary repository, mounted too.
    pub writable_secondary_gitdirs: Vec<PathBuf>,
}

/// Where a Run's transcripts are: the projects root of `claude`, the stores
/// of the other harnesses.
#[derive(Debug, Clone)]
pub struct TranscriptLocations {
    pub projects_root: PathBuf,
    pub stores: HarnessStores,
}

impl TranscriptLocations {
    /// The **mirror** of a Run that ran on a provided Runner: what the
    /// Runner relayed and its Fins de nœud carried, kept by the daemon in
    /// the Run's folder of its repository. `None` when the Run has none (it
    /// ran on the embedded Runner): it outlives the Runner's knowledge of the
    /// Run, so a Run's cost, Stats and Transcript read the same once it is
    /// done or the daemon restarted.
    pub fn mirrored(repo_root: &Path, run_id: &str) -> Option<Self> {
        let root = mirror_transcripts_root(repo_root, run_id);
        root.is_dir().then(|| Self {
            stores: HarnessStores::from_home(&root),
            projects_root: root,
        })
    }
}

/// Where the daemon keeps the transcripts of a Run on a provided Runner
/// (the projects root of `claude`, the home of the other harnesses' stores):
/// `<repository>/.pdo/runs/<run>/transcripts`.
pub fn mirror_transcripts_root(repo_root: &Path, run_id: &str) -> PathBuf {
    pdo_workspace::domain::worktree_layout::default_run_dir(repo_root, run_id).join("transcripts")
}

/// The files of the conversation `query` names (its paths the daemon's) in
/// the mirror of the daemon's repository `daemon_root`, the transcript first,
/// each with its path relative to its folder: none without a session id.
pub fn mirrored_conversation(
    query: &crate::domain::contract::ConversationQuery,
    daemon_root: &Path,
) -> Vec<(PathBuf, String)> {
    let Some(session_id) = query.session_id.as_deref() else {
        return Vec::new();
    };
    let mirror = mirror_transcripts_root(daemon_root, &query.run_id);
    let stores = pdo_sandbox::adapters::staging::stores::HarnessStores::from_home(&mirror);
    pdo_harness::adapters::transcripts::conversation_files(
        &query.harness,
        stores.root_for(&query.harness, &mirror),
        &query.working_dir,
        session_id,
    )
}

/// Why a Run's container is not up, in two categories the decision side
/// treats apart (ADR-0031 §7).
#[derive(Debug)]
pub enum SandboxPrepError {
    /// The Run's frozen choice cannot be resolved (no home, no binary, an
    /// unresolvable staging selection): it never touches Docker, so it fails
    /// identically on every try.
    Unresolvable(anyhow::Error),
    /// Docker could not bring the container up (or it cannot reach the
    /// daemon): it may be transient.
    NotReady(anyhow::Error),
}

impl std::fmt::Display for SandboxPrepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SandboxPrepError::Unresolvable(e) | SandboxPrepError::NotReady(e) => {
                write!(f, "{e:#}")
            }
        }
    }
}

impl std::error::Error for SandboxPrepError {}

/// What the decision side asks of a Runner's sandboxes.
pub trait Sandboxes: Send + Sync {
    /// `(home_root, sandbox_root)` of the Runner's host.
    fn home_roots(&self) -> anyhow::Result<(PathBuf, PathBuf)>;

    /// The host home the harness descriptors are read under; empty when
    /// unknown (the embedded floor then).
    fn host_home(&self) -> PathBuf;

    /// Bring a Run's container up (build or pull, start); with `for_nodes`,
    /// also check the container reaches the daemon.
    fn prepare_sandbox(
        &self,
        request: SandboxRequest,
        for_nodes: bool,
    ) -> BoxFuture<'_, Result<(), SandboxPrepError>>;

    /// Fill a harness's staging set into the Run's staged home, once per Run,
    /// and answer the env a session's exec carries.
    fn stage_harness_set(
        &self,
        run_id: &str,
        harness: &str,
        trusted_root: &Path,
    ) -> anyhow::Result<Vec<(String, String)>>;

    /// Whether `binary` exists in the Run's container: `Err` when the probe
    /// itself could not answer.
    fn binary_in_sandbox(&self, run_id: &str, binary: &str) -> BoxFuture<'_, anyhow::Result<bool>>;

    /// Merge a Run's staged transcripts back to the host, detached and
    /// best-effort.
    fn merge_back_transcripts(&self, run_id: &str);

    /// Merge back, destroy the container, purge the staging. Best-effort.
    fn cleanup_sandbox(&self, run_id: &str);

    /// Remove a Run's container, detached and best-effort.
    fn remove_container(&self, run_id: &str);

    /// Where a Run's transcripts are.
    fn transcript_locations(&self, run_id: &str, sandboxed: bool) -> TranscriptLocations;
}
