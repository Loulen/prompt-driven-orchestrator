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
    /// Every conversation of the Run is under these roots, whatever
    /// `CLAUDE_CONFIG_DIR` its session was given (a mirror, a Transcript
    /// gardé): a read ignores the launch's own `projects/` root.
    pub ignores_config_dirs: bool,
}

impl TranscriptLocations {
    /// The live stores a Runner reports, where each session writes: a launch
    /// given a `CLAUDE_CONFIG_DIR` writes under it.
    pub fn live(projects_root: PathBuf, stores: HarnessStores) -> Self {
        Self {
            projects_root,
            stores,
            ignores_config_dirs: false,
        }
    }

    /// A copy of a Run's conversations laid out under `root` as a home
    /// (`claude`'s projects at its root, the other stores in it): its
    /// mirror, its Transcript gardé.
    pub fn copied_under(root: PathBuf) -> Self {
        Self {
            stores: HarnessStores::from_home(&root),
            projects_root: root,
            ignores_config_dirs: true,
        }
    }

    /// The **mirror** of a Run, kept by the daemon in the Run's folder of
    /// its repository: on a provided Runner, what the Runner relayed and its
    /// Fins de nœud carried; on the embedded Runner, the conversation of each
    /// Tentative copied once it ended. `None` when the Run has none: it
    /// outlives the Runner's knowledge of the Run and the harness's own
    /// retention, so a Run's cost, Stats and Transcript read the same once it
    /// is done or the daemon restarted.
    pub fn mirrored(repo_root: &Path, run_id: &str) -> Option<Self> {
        let root = mirror_transcripts_root(repo_root, run_id);
        root.is_dir().then(|| Self::copied_under(root))
    }
}

/// Where the daemon keeps the transcripts of a Run, its mirror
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

/// The conversations of a Run to copy into its mirror (every path the
/// daemon's), on a Runner whose sessions write on the daemon's disk.
#[derive(Debug, Clone)]
pub struct MirrorRequest {
    pub run_id: String,
    pub sandboxed: bool,
    /// Its run dir: every `claude` project folder of the Run is named after
    /// it, its Pipeline Manager's included.
    pub run_dir: PathBuf,
    /// Its repository, whose default folder of the Run holds the mirror.
    pub repo_root: PathBuf,
    /// The `projects/` roots of the `CLAUDE_CONFIG_DIR` its launches were
    /// given, beside the store's own.
    pub claude_roots: Vec<PathBuf>,
    /// The conversations its launches pinned, for the harnesses whose store
    /// is not kept by run dir (`pi`, `copilot`).
    pub sessions: Vec<crate::domain::contract::ConversationQuery>,
}

/// Why a Run's container is not up, in two categories the decision side
/// treats apart (ADR-0031 §7).
#[derive(Debug)]
pub enum SandboxPrepError {
    /// The Run's frozen choice cannot be resolved (no home, no binary, an
    /// unresolvable staging selection): it never touches Docker, so it fails
    /// identically on every try.
    Unresolvable(anyhow::Error),
    /// Docker could not bring the container up, or the container cannot
    /// receive nodes (the mounted `pdo` does not start in it, it does not
    /// reach the daemon): it may be transient.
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
    /// also check that a node could report back from it: the mounted `pdo`
    /// starts in the container, and the container reaches the daemon.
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

    /// Stop a Run's container and keep it for its next preparation: done once
    /// this answers. Best-effort.
    fn stop_container(&self, run_id: &str) -> BoxFuture<'_, ()>;

    /// Where a Run's transcripts are.
    fn transcript_locations(&self, run_id: &str, sandboxed: bool) -> TranscriptLocations;

    /// Copy what `request` names from where its harnesses wrote it into the
    /// Run's mirror, what the mirror already holds left as it is: the files
    /// written. A Runner whose sessions write elsewhere fills the mirror
    /// itself (relay, Fin de nœud): nothing.
    fn mirror_conversations(&self, _request: &MirrorRequest) -> anyhow::Result<usize> {
        Ok(0)
    }

    /// The Run `run_id` is being archived: its mirror is kept then removed,
    /// no copy writes it again.
    fn seal_mirror(&self, _run_id: &str) {}
}
