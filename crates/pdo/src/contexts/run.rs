//! The `run` context: the event log over SQLite, the kernel's bus, what a
//! Run's detail reads from disk, the embedded Runner (tmux, git, Docker behind
//! the runner contract, over the in-memory transport), the declared wait of the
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
use pdo_run::adapters::contexts::{ContextSkills, SessionWaits, WorkspaceProjects};
use pdo_run::adapters::disk_live_facts::DiskLiveFacts;
use pdo_run::adapters::manager_sessions::RunnerManagerSessions;
use pdo_run::adapters::sqlite_event_store::SqliteEventStore;
use pdo_run::application::runner_events::consume_runner_events;
use pdo_run::{Runs, RunsOptions, RunsPorts};
use pdo_runner::adapters::embedded::{EmbeddedOptions, EmbeddedRunner};
use pdo_runner::adapters::in_memory_transport::in_memory_transport;
use pdo_runner::{Runner, RunnerLink};
use pdo_sandbox::adapters::sqlite_profiles::SqliteProfiles;
use pdo_session::Session;
use pdo_settings::adapters::contexts::RunInstanceSettings;
use pdo_skill::Skills;
use pdo_trigger::adapters::contexts::TriggersOfRuns;
use pdo_trigger::adapters::sqlite::SqliteTriggers;
use pdo_workspace::application::Workspace;

use super::{ContextResources, StoredSettings};
use crate::ports::run_pages::PlatformPages;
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
}

pub(super) fn run(w: RunWiring<'_>) -> Arc<Runs> {
    let r = w.r;
    // The embedded Runner (CORE-387): the execution inside the daemon, over the
    // in-memory transport. The link opens on the protocol both sides speak.
    let (sink, runner_events) = in_memory_transport();
    let runner: Arc<dyn Runner> = EmbeddedRunner::new(
        w.session.tmux().clone(),
        Arc::new(SqliteProfiles::new(r.db.clone())),
        Arc::new(sink),
        EmbeddedOptions {
            daemon_port: r.port,
            tmux_cmd_override: r.tmux_cmd_override.clone(),
            docker_cmd_override: r.docker_cmd_override.clone(),
            sandbox_home_override: r.sandbox_home_override.clone(),
        },
    );
    let link = Arc::new(
        RunnerLink::open(runner.clone()).expect("the embedded Runner speaks this build's protocol"),
    );
    let runs = Runs::new(
        RunsPorts {
            store: Arc::new(SqliteEventStore::new(r.db.clone())),
            bus: r.bus.clone(),
            live_facts: Arc::new(DiskLiveFacts::new(r.repo_root.clone(), runner.clone())),
            managers: Arc::new(RunnerManagerSessions(runner)),
            runner: link,
            sessions: w.session.ledger().clone(),
            waits: Arc::new(SessionWaits(w.session.clone())),
            projects: Arc::new(WorkspaceProjects(w.workspace.clone())),
            skills: Arc::new(ContextSkills(w.skills.clone())),
            sandbox_profiles: Arc::new(SqliteProfiles::new(r.db.clone())),
            settings: Arc::new(RunInstanceSettings {
                config: w.stored.config.clone(),
                profiles: w.stored.profiles.clone(),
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
        },
        RunsOptions {
            daemon_port: r.port,
            public_url_default: Some(r.public_url_default.clone()),
            allowed_ws_origins: r.allowed_ws_origins.clone(),
            repo_root: r.repo_root.clone(),
            panic_on_stale_sweep: r.panic_on_stale_sweep,
            panic_on_spawn: r.panic_on_spawn,
        },
    );
    // What the Runner sends without being asked, ruled then acknowledged. Outside
    // a runtime (a synchronous test of the wiring) nothing is sent yet.
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(consume_runner_events(runs.clone(), runner_events));
    }
    runs
}
