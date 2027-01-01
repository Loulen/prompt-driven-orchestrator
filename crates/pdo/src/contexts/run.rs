//! The `run` context: the event log over SQLite, the kernel's bus, what a
//! Run's detail reads from disk, the Runners (the embedded one — tmux, git,
//! Docker behind the runner contract, over the in-memory transport — and
//! those an extension provides, over the frames it carries), the declared wait of the
//! session context, the Projets of the workspace, the skills and their bank, the
//! staging profiles over SQLite, the pipeline watcher and the daemon's own
//! writes, the instance settings and the agentic profiles of the settings
//! context, the page mounts an archive releases (the platform's), the shared
//! pipelines a Run overwrites (the pipeline context's registry) and the
//! Triggers that fire them (the trigger context's store).

use std::sync::Arc;

use pdo_kernel::extension_host::ExtensionHost;
use pdo_pipeline::adapters::skill_bank::BankOfSkills;
use pdo_pipeline::Pipelines;
use pdo_platform::Platform;
use pdo_run::adapters::contexts::{ContextSkills, SessionSupport, SessionWaits, WorkspaceProjects};
use pdo_run::adapters::disk_live_facts::DiskLiveFacts;
use pdo_run::adapters::manager_sessions::RunnerManagerSessions;
use pdo_run::adapters::sqlite_event_store::SqliteEventStore;
use pdo_run::application::affectation::consume_declarations;
use pdo_run::application::runner_events::consume_runner_events;
use pdo_run::{Runs, RunsOptions, RunsPorts};
use pdo_runner::adapters::embedded::{EmbeddedOptions, EmbeddedRunner};
use pdo_runner::adapters::in_memory_transport::in_memory_transport;
use pdo_runner::adapters::remote::{RemoteTimeouts, RemoteWiring};
use pdo_runner::adapters::routed_tmux::RoutedTmux;
use pdo_runner::application::{RunnerConnector, RunnerRegistry};
use pdo_runner::Runner;
use pdo_sandbox::adapters::sqlite_profiles::SqliteProfiles;
use pdo_session::Session;
use pdo_settings::adapters::contexts::RunInstanceSettings;
use pdo_skill::Skills;
use pdo_trigger::adapters::contexts::TriggersOfRuns;
use pdo_trigger::adapters::sqlite::SqliteTriggers;
use pdo_workspace::application::Workspace;

use super::{ContextResources, StoredSettings};
use crate::ports::run_pages::PlatformPages;
use crate::ports::runners::{ExtensionGit, LoopbackApi};
use crate::ports::session::RecordsOfRuns;
use crate::ports::source_pipelines::RegistryPipelines;
use crate::ports::Late;

/// What the run context is wired over.
pub(super) struct RunWiring<'a> {
    pub r: &'a ContextResources,
    pub session: &'a Arc<Session>,
    pub workspace: &'a Arc<Workspace>,
    pub skills: &'a Arc<Skills>,
    pub stored: &'a StoredSettings,
    pub platform: &'a Late<Platform>,
    pub pipelines: &'a Late<Pipelines>,
    pub host: Arc<dyn ExtensionHost>,
    /// The session context's tmux, routed by session once the Runners are
    /// known; its own socket is the embedded Runner's.
    pub tmux: &'a Arc<RoutedTmux>,
}

pub(super) fn run(w: RunWiring<'_>) -> Arc<Runs> {
    let r = w.r;
    // The embedded Runner (CORE-387): the execution inside the daemon, over the
    // in-memory transport. The link opens on the protocol both sides speak.
    let (sink, runner_events) = in_memory_transport();
    let runner: Arc<dyn Runner> = EmbeddedRunner::new(
        w.tmux.local().clone(),
        Arc::new(SqliteProfiles::new(r.db.clone())),
        Arc::new(sink),
        EmbeddedOptions {
            daemon_port: r.port,
            tmux_cmd_override: r.tmux_cmd_override.clone(),
            docker_cmd_override: r.docker_cmd_override.clone(),
            sandbox_home_override: r.sandbox_home_override.clone(),
            pdo_bin_override: r.sandbox_pdo_bin.clone(),
            private_dirs: None,
        },
    );
    // CORE-388: the Runners an extension provides, reached over the frames it
    // carries. Outside a runtime (a synchronous test of the wiring) none is.
    let (remote_tx, remote_events) = tokio::sync::mpsc::unbounded_channel();
    // ADR-0133: a provided Runner's Drain on its own stop signal.
    let (drains_tx, mut drains) = tokio::sync::mpsc::unbounded_channel();
    // CORE-502: what a provided Runner declares alive when its link opens.
    let (declared_tx, declarations) = tokio::sync::mpsc::unbounded_channel();
    let provider = w.host.runner_provider();
    let runtime = tokio::runtime::Handle::try_current().ok();
    let connector: Option<Arc<dyn RunnerConnector>> = match (&provider, &runtime) {
        (Some(provider), Some(runtime)) => Some(Arc::new(RemoteWiring {
            local: runner.clone(),
            provider: provider.clone(),
            api: Arc::new(LoopbackApi::on_port(r.port)),
            git: Arc::new(ExtensionGit(w.host.clone())),
            events: remote_tx,
            declared: declared_tx,
            runtime: runtime.clone(),
            timeouts: RemoteTimeouts::default(),
            daemon_port: r.port,
            drains: drains_tx,
        })),
        _ => None,
    };
    let runners = RunnerRegistry::new(runner, provider, connector);
    w.tmux.route(&runners);
    w.session.terminals().route_remote(runners.clone());
    let runs = Runs::new(
        RunsPorts {
            store: Arc::new(SqliteEventStore::new(r.db.clone())),
            bus: r.bus.clone(),
            live_facts: Arc::new(DiskLiveFacts::new(r.repo_root.clone(), runners.clone())),
            managers: Arc::new(RunnerManagerSessions(runners.clone())),
            runners,
            sessions: w.session.ledger().clone(),
            session_records: Arc::new(RecordsOfRuns(w.session.hosted().registry().clone())),
            waits: Arc::new(SessionWaits(w.session.clone())),
            projects: Arc::new(WorkspaceProjects(w.workspace.clone())),
            skills: Arc::new(ContextSkills(w.skills.clone())),
            support: Arc::new(SessionSupport(w.session.clone())),
            sandbox_profiles: Arc::new(SqliteProfiles::new(r.db.clone())),
            settings: Arc::new(RunInstanceSettings {
                config: w.stored.config.clone(),
                profiles: w.stored.profiles.clone(),
                actor_defaults: w.stored.actor_defaults.clone(),
            }),
            bank: Arc::new(BankOfSkills(w.skills.clone())),
            pages: Arc::new(PlatformPages(w.platform.clone())),
            run_dirs: r.run_dirs.clone(),
            self_writes: r.self_writes.clone(),
            source_pipelines: Arc::new(RegistryPipelines(w.pipelines.clone())),
            pipeline_triggers: Arc::new(TriggersOfRuns(Arc::new(SqliteTriggers::new(
                r.db.clone(),
            )))),
            extensions: w.host,
            build_caches: Arc::new(pdo_run::adapters::fs_build_caches::FsBuildCaches),
        },
        RunsOptions {
            daemon_port: r.port,
            public_url_default: Some(r.public_url_default.clone()),
            allowed_ws_origins: r.allowed_ws_origins.clone(),
            repo_root: r.repo_root.clone(),
            home_root: r.home_root.clone(),
            panic_on_stale_sweep: r.panic_on_stale_sweep,
            panic_on_spawn: r.panic_on_spawn,
        },
    );
    // What the Runner sends without being asked, ruled then acknowledged. Outside
    // a runtime (a synchronous test of the wiring) nothing is sent yet.
    if let Some(handle) = runtime {
        handle.spawn(consume_runner_events(runs.clone(), runner_events));
        handle.spawn(consume_runner_events(runs.clone(), remote_events));
        // A Drain lifted (a Runner drained on its stop signal is back as a
        // new process): the waiting Runs are asked again.
        let lifted = Arc::downgrade(&runs);
        let on = handle.clone();
        runs.runners().on_drain_lifted(Arc::new(move || {
            if let Some(runs) = lifted.upgrade() {
                on.spawn(async move { runs.walk_waiting_runs().await });
            }
        }));
        let draining = runs.clone();
        handle.spawn(async move {
            while let Some((runner, turn_delay)) = drains.recv().await {
                let runs = draining.clone();
                tokio::spawn(async move {
                    runs.drain_runner(&runner, turn_delay, pdo_extension_api::DrainCause::Signal)
                        .await
                });
            }
        });
        handle.spawn(consume_declarations(runs.clone(), declarations));
    }
    runs
}
