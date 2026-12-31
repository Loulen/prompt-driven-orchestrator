//! The run context, assembled: its ports, its knobs, and the state its
//! lifecycle shares across requests (the locks, the sweep's gauges, the test
//! seams).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64};
use std::sync::Arc;

use pdo_kernel::event_bus::EventBus;
use pdo_kernel::extension_host::ExtensionHost;
use pdo_runner::application::{Runner, RunnerLink, RunnerRegistry};
use pdo_sandbox::application::ports::SandboxProfileRepository;
use pdo_session::application::session_ledger::SessionLedger;

use super::append_event::AppendEvent;
use pdo_pipeline::adapters::self_writes::SelfWrites;
use pdo_pipeline::application::ports::SkillBank;

use super::ports::{
    BuildCaches, DeclaredWaits, EventStore, InstanceSettings, LiveFacts, ManagerSessions,
    NodeSkills, PipelineTriggers, Projects, RunDirWatch, RunPages, SessionRecords, SourcePipelines,
};
use super::read_run::ReadRun;
use super::session_run::book::SessionBook;
use crate::domain::presence::ConnectionId;
use crate::domain::run_names::RunNameBook;
use crate::domain::run_projects::RunProjects;
use crate::domain::run_worktrees::RunWorktreeBook;
use crate::domain::session_run::scope::Sessions;
use crate::domain::stream_liveness::StreamLiveness;

/// Every port the context needs, as the composition root plugs them in.
pub struct RunsPorts {
    pub store: Arc<dyn EventStore>,
    /// The kernel's bus: every appended event is published there, as `/ws`
    /// relays it.
    pub bus: Arc<dyn EventBus>,
    /// What a Run's detail reads from disk (`adapters::disk_live_facts`).
    pub live_facts: Arc<dyn LiveFacts>,
    pub managers: Arc<dyn ManagerSessions>,
    /// The Runners that execute the Runs (CORE-387, CORE-388): the embedded
    /// one and those an extension provides, each Run on one of them. The run
    /// context reaches tmux, git and Docker only through them, over one link.
    pub runners: Arc<RunnerRegistry>,
    /// The live sessions as the extensions are told about them (the session
    /// context's ledger, CORE-61): a Run announces each session it starts.
    pub sessions: Arc<SessionLedger>,
    /// The sessions of the extensions a Run executes (the session context).
    pub session_records: Arc<dyn SessionRecords>,
    /// The declared wait (the session context).
    pub waits: Arc<dyn DeclaredWaits>,
    /// The Projets a Run's repositories belong to (the workspace context).
    pub projects: Arc<dyn Projects>,
    /// The bank and the delivery of a node's skills (the skill context).
    pub skills: Arc<dyn NodeSkills>,
    /// The staging profiles a sandboxed Run freezes.
    pub sandbox_profiles: Arc<dyn SandboxProfileRepository>,
    /// The instance settings a spawn reads (implemented by the legacy side).
    pub settings: Arc<dyn InstanceSettings>,
    /// The skill bank as the pipeline context reads it: the skills sidecar of
    /// a Run's pipeline.
    pub bank: Arc<dyn SkillBank>,
    /// The page mounts a Run published (the platform context), released at
    /// archive.
    pub pages: Arc<dyn RunPages>,
    /// The pipeline watcher a new Run's directory is registered with.
    pub run_dirs: Arc<dyn RunDirWatch>,
    /// The daemon's own writes, which the pipeline watcher does not announce:
    /// an edit of the run-scoped pipeline marks what it writes.
    pub self_writes: SelfWrites,
    /// The shared pipelines a Run's snapshot may overwrite (the pipeline
    /// context's registry, ADR-0085).
    pub source_pipelines: Arc<dyn SourcePipelines>,
    /// The Triggers that fire a pipeline (the trigger context).
    pub pipeline_triggers: Arc<dyn PipelineTriggers>,
    /// Asked before every gesture of an actor, never before a transition.
    pub extensions: Arc<dyn ExtensionHost>,
    /// The Runner's Purge des caches (the embedded one: `adapters::fs_build_caches`).
    pub build_caches: Arc<dyn BuildCaches>,
}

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

/// The context, assembled: its use cases over its ports.
pub struct Runs {
    pub(crate) store: Arc<dyn EventStore>,
    pub(crate) bus: Arc<dyn EventBus>,
    pub(crate) options: RunsOptions,
    append_event: AppendEvent,
    read_run: ReadRun,
    /// The Projet of each Run, in memory (API 0.36), shared with
    /// [`AppendEvent`], which records it.
    pub(crate) run_projects: Arc<RunProjects>,
    pub(crate) runner: Arc<RunnerLink>,
    pub(crate) runners: Arc<RunnerRegistry>,
    /// The completions a provided Runner relayed that are being applied: a
    /// copy resent meanwhile waits for the first to settle (CORE-388).
    pub(crate) completions_in_flight:
        std::sync::Mutex<std::collections::HashSet<pdo_runner::AttemptKey>>,
    pub(crate) rebinding: crate::application::affectation::Rebinding,
    sessions: Arc<SessionLedger>,
    /// The sessions of the extensions, which follow the log of their Run.
    pub(crate) session_runs: Arc<SessionBook>,
    /// The Ménages de fin de Run under way, by Run.
    pub(crate) tidying: crate::application::run_reset::RunLocks,
    pub(crate) waits: Arc<dyn DeclaredWaits>,
    pub(crate) projects: Arc<dyn Projects>,
    pub(crate) skills: Arc<dyn NodeSkills>,
    pub(crate) sandbox_profiles: Arc<dyn SandboxProfileRepository>,
    pub(crate) settings: Arc<dyn InstanceSettings>,
    pub(crate) bank: Arc<dyn SkillBank>,
    pub(crate) live_facts: Arc<dyn LiveFacts>,
    pub(crate) pages: Arc<dyn RunPages>,
    pub(crate) run_dirs: Arc<dyn RunDirWatch>,
    pub(crate) self_writes: SelfWrites,
    pub(crate) source_pipelines: Arc<dyn SourcePipelines>,
    pub(crate) pipeline_triggers: Arc<dyn PipelineTriggers>,
    extensions: Arc<dyn ExtensionHost>,
    pub(crate) build_caches: Arc<dyn BuildCaches>,
    pub(crate) repo_root: PathBuf,
    pub(crate) port: u16,
    /// Serializes admission so the slot check is atomic check-and-reserve. A
    /// spawn holds this from the moment it counts live sessions until it has
    /// appended the reservation event (`NodeStarted` / `NodeWaiting`). Without
    /// it, concurrent spawns all observe the same free slot and overshoot the cap.
    pub(crate) admission_lock: Arc<tokio::sync::Mutex<()>>,
    /// Orders the pause of a Run and its end (`hold_pause`, `hold_end`).
    pub(crate) pause_lock: tokio::sync::Mutex<()>,
    pub(crate) resets: crate::application::run_reset::RunLocks,
    pub(crate) secret_locks: crate::application::run_reset::RunLocks,
    /// One start of a Run's Pipeline Manager at a time.
    pub(crate) manager_starts: crate::application::run_reset::RunLocks,
    pub(crate) rearming: crate::application::rearm_sandbox::Rearming,
    /// One walk of the waiting Runs at a time (`walk_waiting_runs`).
    pub(crate) queue_walk: tokio::sync::Mutex<()>,
    /// Epoch-millis of the **start** of the most recent stale-detection sweep, or
    /// `0` if it has never swept. Written at sweep start so a wedged sweep
    /// freezes the value; an isolated panic still advances it. Surfaced by
    /// `GET /stale/health`.
    pub(crate) last_stale_tick_ms: Arc<AtomicI64>,
    /// Count of live nodes blocked on Claude Code's usage-limit menu as of the
    /// most recent sweep. A *level*: recomputed each sweep, so a node leaving the
    /// live set is simply not recounted. Observability-only — the sweep never
    /// changes a flagged node's status.
    pub(crate) blocked_on_limit: Arc<AtomicI64>,
    /// Debug-only one-shot poison pill: the next stale sweep `panic!`s, then
    /// disarms itself, proving the *next* sweep recovers.
    pub(crate) panic_on_stale_sweep: Arc<AtomicBool>,
    /// Debug-only one-shot poison pill: the next `spawn_node` panics inside its
    /// post-worktree span, then disarms itself, exercising the spawn window's
    /// `catch_unwind` (orphaned sub-worktree reaped, run failed loud instead of
    /// wedging `Running`).
    pub(crate) panic_on_spawn: Arc<AtomicBool>,
    /// Test-only gate: when armed, the detached terminal tail (reap + run-advance
    /// spawned by `done`/`fail`/`skip`, what follows the pause of a cancel) parks
    /// until [`Runs::release_node_done_gate`] fires. Don't move it off the FIRST
    /// instruction of the detached future: its position is what encodes the
    /// detach-vs-inline divergence the regression test discriminates on (inline, a
    /// client disconnect cancels the wait and the advance is lost).
    pub(crate) node_done_tail_gate: Arc<tokio::sync::Notify>,
    /// Whether the tail gate is currently armed.
    pub(crate) node_done_tail_gate_armed: Arc<AtomicBool>,
    /// Who has which Run open (API 0.12), by connection of the event stream.
    pub(crate) presences: std::sync::Mutex<crate::domain::presence::PresenceBook>,
    /// How people name each Run of the log and its Nodes, archived ones
    /// included (API 0.37, 0.48), kept by [`AppendEvent`] from the Résumés.
    pub(crate) run_names: Arc<RunNameBook>,
    /// The repository of each Run and whether it is archived (API 0.38),
    /// kept by [`AppendEvent`] from the Résumés.
    pub(crate) run_worktrees: Arc<RunWorktreeBook>,
    /// The id of the next connection of the event stream.
    pub(crate) next_connection: AtomicU64,
    /// What ends each open connection of the event stream when a newer
    /// connection of its tab replaces it.
    pub(crate) stream_ends:
        std::sync::Mutex<std::collections::HashMap<ConnectionId, Arc<tokio::sync::Notify>>>,
    /// How the event stream pings its connections (a test shortens it).
    pub(crate) stream_liveness: std::sync::RwLock<StreamLiveness>,
    /// The Tentatives watched for their harness's dialog (CORE-400).
    pub(crate) dialog_watch: crate::application::harness_dialog::DialogWatch,
    /// The last measurement of the Runs' footprints on the disk, and the
    /// loop's early wake (the *Santé du disque*).
    pub(crate) disk: super::disk_health::measure::DiskMeasures,
    /// The teardowns of the Runs archived (the *Démontage d'un Run*).
    pub(crate) teardowns: super::archive::queue::Teardowns,
}

impl Runs {
    pub fn new(ports: RunsPorts, mut options: RunsOptions) -> Arc<Self> {
        options.home_root = options
            .home_root
            .or_else(crate::application::durable_store::dirs_next_home)
            .filter(|home| !home.as_os_str().is_empty());
        let RunsPorts {
            store,
            bus,
            live_facts,
            managers,
            runners,
            sessions,
            session_records,
            waits,
            projects,
            skills,
            sandbox_profiles,
            settings,
            bank,
            pages,
            run_dirs,
            self_writes,
            source_pipelines,
            pipeline_triggers,
            extensions,
            build_caches,
        } = ports;
        let session_runs = Arc::new(SessionBook::new(
            store.clone(),
            session_records,
            runners.clone(),
            settings.clone(),
            options.clone(),
        ));
        let run_names = Arc::new(RunNameBook::default());
        let run_projects = Arc::new(RunProjects::default());
        let run_worktrees = Arc::new(RunWorktreeBook::default());
        Arc::new(Self {
            append_event: AppendEvent::new(
                store.clone(),
                bus.clone(),
                run_names.clone(),
                run_projects.clone(),
                run_worktrees.clone(),
                session_runs.clone(),
            ),
            session_runs,
            tidying: Default::default(),
            run_names,
            run_worktrees,
            run_projects,
            read_run: ReadRun::new(store.clone(), live_facts.clone(), managers),
            live_facts,
            store,
            bus,
            runner: Arc::new(
                RunnerLink::open(runners.clone())
                    .expect("the embedded Runner speaks this build's protocol"),
            ),
            runners,
            completions_in_flight: Default::default(),
            rebinding: Default::default(),
            sessions,
            waits,
            projects,
            skills,
            sandbox_profiles,
            settings,
            bank,
            pages,
            run_dirs,
            self_writes,
            source_pipelines,
            pipeline_triggers,
            extensions,
            build_caches,
            repo_root: options.repo_root.clone(),
            port: options.daemon_port,
            admission_lock: Arc::new(tokio::sync::Mutex::new(())),
            pause_lock: tokio::sync::Mutex::new(()),
            resets: Default::default(),
            secret_locks: Default::default(),
            manager_starts: Default::default(),
            rearming: Default::default(),
            queue_walk: tokio::sync::Mutex::new(()),
            last_stale_tick_ms: Arc::new(AtomicI64::new(0)),
            blocked_on_limit: Arc::new(AtomicI64::new(0)),
            panic_on_stale_sweep: Arc::new(AtomicBool::new(options.panic_on_stale_sweep)),
            panic_on_spawn: Arc::new(AtomicBool::new(options.panic_on_spawn)),
            node_done_tail_gate: Arc::new(tokio::sync::Notify::new()),
            node_done_tail_gate_armed: Arc::new(AtomicBool::new(false)),
            presences: std::sync::Mutex::new(Default::default()),
            next_connection: AtomicU64::new(1),
            stream_ends: Default::default(),
            stream_liveness: Default::default(),
            dialog_watch: Default::default(),
            disk: Default::default(),
            teardowns: Default::default(),
            options,
        })
    }

    /// The event log.
    pub fn store(&self) -> &Arc<dyn EventStore> {
        &self.store
    }

    /// The bus `/ws` relays.
    pub fn bus(&self) -> &Arc<dyn EventBus> {
        &self.bus
    }

    pub fn options(&self) -> &RunsOptions {
        &self.options
    }

    /// The one way an event enters a Run's log.
    pub fn append_event(&self) -> &AppendEvent {
        &self.append_event
    }

    /// How people name the Run `run_id` and its Nodes (API 0.37), from
    /// memory, an archived Run included (0.48); `None` for a Run unknown or
    /// forgotten.
    pub fn run_names(&self, run_id: &str) -> Option<pdo_extension_api::RunNames> {
        self.run_names.get(run_id)
    }

    /// Fill the names (API 0.37), the worktrees (API 0.38) and the sessions of the Runs from
    /// their Résumés, read once: at boot, once the Résumés are current and before any append.
    pub async fn load_run_books(&self) -> anyhow::Result<()> {
        let summaries = self.store.summaries(Sessions::Shown).await?;
        self.run_names.replace(&summaries);
        self.run_worktrees.replace(&summaries);
        self.session_runs.load(&summaries).await;
        Ok(())
    }

    pub fn read_run(&self) -> &ReadRun {
        &self.read_run
    }

    /// The Runner that executes the Runs: every session, worktree and
    /// container of a Run goes through it (CORE-387).
    pub fn runner(&self) -> &dyn Runner {
        self.runner.runner().as_ref()
    }

    /// The link with the Runner: the ruling on what it reports.
    pub fn runner_link(&self) -> &RunnerLink {
        &self.runner
    }

    /// The Runners and the Affectation of every Run (CORE-388).
    pub fn runners(&self) -> &Arc<RunnerRegistry> {
        &self.runners
    }

    /// The live sessions, as the extensions are told about them: every session
    /// a Run starts is announced there (CORE-61).
    pub fn sessions(&self) -> &SessionLedger {
        &self.sessions
    }

    /// Epoch-millis of the start of the last stale sweep, `0` before the first.
    pub fn last_stale_tick_ms(&self) -> i64 {
        self.last_stale_tick_ms
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Live nodes blocked on a usage-limit menu at the last sweep.
    pub fn blocked_on_limit(&self) -> i64 {
        self.blocked_on_limit
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Debug seam: the next stale sweep panics, once.
    pub fn arm_stale_panic(&self) {
        self.panic_on_stale_sweep
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// Debug seam: the next spawn panics in its post-worktree span, once.
    pub fn arm_spawn_panic(&self) {
        self.panic_on_spawn
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }

    /// The extension host: the attributes of the Runs.
    pub fn extensions(&self) -> &dyn ExtensionHost {
        self.extensions.as_ref()
    }
}
