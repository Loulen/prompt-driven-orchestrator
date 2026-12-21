//! The `platform` bounded context (ADR-0079): the daemon as an installed piece
//! of software.
//!
//! - **Page mounts**: a directory served live under `/pages/<name>/`, or the
//!   port of an app served at its own origin, `<name>.<Pages domain>`.
//! - **Update**: the version check, « What's new », the detached self-update.
//! - **Audit**: the journal of the configuration mutations made outside a Run.
//! - **Bug report**: the Destinations de bug report the extensions offer, and
//!   the reports sent there.
//! - **Service**: the OS unit that keeps the daemon up (`pdo service`).
//!
//! Hexagonal inside: `domain/` holds the pure rules, `application/` the ports
//! and one use case per file, `adapters/` the HTTP routes, the CLI and the
//! implementations of the ports. The composition root builds a [`Platform`]
//! from the adapters and serves [`router`].

pub mod adapters;
pub mod application;
pub mod domain;

use std::sync::Arc;

use pdo_kernel::extension_host::ExtensionHost;

use application::apply_update::ApplyUpdate;
use application::bug_report::BugReports;
use application::check_for_update::CheckForUpdate;
use application::enter_port_mount::{EnterPortMount, MountSessions};
use application::get_changelog::GetChangelog;
use application::get_update_status::GetUpdateStatus;
use application::list_audit::ListAudit;
use application::mount_page::MountPage;
use application::page_journal::PageMountLock;
use application::place_older_pages::PlaceOlderPages;
use application::place_page_mount::PlacePageMount;
use application::ports::{
    AuditLog, BugReportChoices, Installation, PageFiles, PageMountRepository, PortDialer,
    PublicUrlSetting, ReleaseSource, Runs, StorageError, UpdateCheckSetting, UpdateExecutor,
    UpdateJournal, UpdateSnapshotter,
};
use application::read_attempt_log::ReadAttemptLog;
use application::read_pages::ReadPages;
use application::record_audit::RecordAudit;
use application::release_run_pages::ReleaseRunPages;
use application::route_port_mount::RoutePortMount;
use application::unmount_page::UnmountPage;
use application::update_context::{UpdateContext, UpdateOptions, UpdatePorts};
use domain::page_mount::PageMount;
use domain::service_health::ServiceHealth;

pub use adapters::http::router;

/// Every port the context needs, as the composition root plugs them in.
pub struct PlatformPorts {
    pub page_mounts: Arc<dyn PageMountRepository>,
    pub page_files: Arc<dyn PageFiles>,
    /// The connections to the apps of the mounts de port.
    pub port_dialer: Arc<dyn PortDialer>,
    pub audit: Arc<dyn AuditLog>,
    /// The Runs (implemented by the `run` context).
    pub runs: Arc<dyn Runs>,
    /// The `update_check` setting (implemented by the `settings` context).
    pub update_setting: Arc<dyn UpdateCheckSetting>,
    /// The `public_url` setting (implemented by the `settings` context).
    pub public_url: Arc<dyn PublicUrlSetting>,
    pub release_source: Arc<dyn ReleaseSource>,
    pub update_journal: Arc<dyn UpdateJournal>,
    pub installation: Arc<dyn Installation>,
    pub update_executor: Arc<dyn UpdateExecutor>,
    /// The snapshot of the Retour automatique (databases + binary).
    pub update_snapshot: Arc<dyn UpdateSnapshotter>,
    /// The last Destination de bug report of each Actor.
    pub bug_report_choices: Arc<dyn BugReportChoices>,
    pub extensions: Arc<dyn ExtensionHost>,
    /// The origins the operator trusts besides PDO's own
    /// (`PDO_ALLOWED_WS_ORIGINS`): the same-site guard lets them through.
    pub trusted_origins: Vec<String>,
}

/// The context, assembled: its use cases over its ports.
pub struct Platform {
    pub(crate) mount_page: MountPage,
    pub(crate) unmount_page: UnmountPage,
    pub(crate) read_pages: ReadPages,
    pub(crate) route_port_mount: RoutePortMount,
    pub(crate) enter_port_mount: EnterPortMount,
    pub(crate) release_run_pages: ReleaseRunPages,
    pub(crate) record_audit: RecordAudit,
    pub(crate) list_audit: ListAudit,
    pub(crate) check_for_update: CheckForUpdate,
    pub(crate) get_update_status: GetUpdateStatus,
    pub(crate) get_changelog: GetChangelog,
    pub(crate) apply_update: ApplyUpdate,
    pub(crate) read_attempt_log: ReadAttemptLog,
    pub(crate) bug_reports: BugReports,
    update: Arc<UpdateContext>,
    place_page_mount: Arc<PlacePageMount>,
    place_older_pages: PlaceOlderPages,
    page_mounts: Arc<dyn PageMountRepository>,
    audit: Arc<dyn AuditLog>,
    public_url: Arc<dyn PublicUrlSetting>,
    runs: Arc<dyn Runs>,
    pub(crate) trusted_origins: Vec<String>,
    service_health: ServiceHealth,
}

impl Platform {
    /// Assemble the context. `service_health` is observed once, at boot.
    pub fn new(
        ports: PlatformPorts,
        update: UpdateOptions,
        service_health: ServiceHealth,
    ) -> Arc<Self> {
        let PlatformPorts {
            page_mounts,
            page_files,
            port_dialer,
            audit,
            runs,
            update_setting,
            public_url,
            release_source,
            update_journal,
            installation,
            update_executor,
            update_snapshot,
            bug_report_choices,
            extensions,
            trusted_origins,
        } = ports;
        let lock = PageMountLock::default();
        let sessions = Arc::new(MountSessions::default());
        let place_page_mount = Arc::new(PlacePageMount::new(page_mounts.clone(), runs.clone()));
        let record_audit = RecordAudit::new(audit.clone());
        let context = UpdateContext::new(
            UpdatePorts {
                setting: update_setting,
                source: release_source,
                journal: update_journal,
                installation,
                executor: update_executor,
                snapshot: update_snapshot,
                runs: runs.clone(),
            },
            update,
        );
        Arc::new(Self {
            mount_page: MountPage::new(
                page_mounts.clone(),
                page_files.clone(),
                runs.clone(),
                record_audit.clone(),
                extensions.clone(),
                lock.clone(),
                place_page_mount.clone(),
                sessions.clone(),
            ),
            place_older_pages: PlaceOlderPages::new(page_mounts.clone(), runs.clone()),
            unmount_page: UnmountPage::new(
                page_mounts.clone(),
                page_files.clone(),
                runs.clone(),
                record_audit.clone(),
                extensions.clone(),
                lock.clone(),
                place_page_mount.clone(),
                sessions.clone(),
            ),
            place_page_mount,
            read_pages: ReadPages::new(page_mounts.clone(), page_files.clone(), extensions.clone()),
            route_port_mount: RoutePortMount::new(
                page_mounts.clone(),
                public_url.clone(),
                port_dialer,
            ),
            enter_port_mount: EnterPortMount::new(
                page_mounts.clone(),
                public_url.clone(),
                extensions.clone(),
                sessions.clone(),
            ),
            release_run_pages: ReleaseRunPages::new(
                page_mounts.clone(),
                page_files,
                lock,
                sessions,
            ),
            record_audit,
            list_audit: ListAudit::new(audit.clone(), extensions.clone()),
            check_for_update: CheckForUpdate::new(context.clone(), extensions.clone()),
            bug_reports: BugReports::new(bug_report_choices, extensions.clone()),
            get_update_status: GetUpdateStatus::new(context.clone()),
            get_changelog: GetChangelog::new(context.clone()),
            apply_update: ApplyUpdate::new(context.clone(), extensions),
            read_attempt_log: ReadAttemptLog::new(context.clone()),
            update: context,
            page_mounts,
            audit,
            public_url,
            runs,
            trusted_origins,
            service_health,
        })
    }

    /// Create the context's storage if it does not exist yet, and place the
    /// mounts older than their owner and their Projet (best-effort).
    pub async fn init(&self) -> Result<(), StorageError> {
        self.audit.init().await?;
        self.page_mounts.init().await?;
        self.bug_reports
            .init()
            .await
            .map_err(|e| StorageError(e.to_string()))?;
        // Best-effort: a mount left unplaced is tried again at the next start.
        match self.place_older_pages.execute().await {
            Ok(0) => {}
            Ok(placed) => {
                tracing::info!("{placed} page mount(s) placed in the Projet of their Run")
            }
            Err(e) => tracing::warn!("older page mounts could not be placed: {e}"),
        }
        Ok(())
    }

    /// Journal an out-of-Run configuration mutation, best-effort (ADR-0044).
    pub fn record_audit(&self) -> &RecordAudit {
        &self.record_audit
    }

    /// The page mounts of a Run being archived.
    pub fn release_run_pages(&self) -> &ReleaseRunPages {
        &self.release_run_pages
    }

    /// Where a page-mount Operation is judged: what the question of
    /// authorization asks about a mount or an unmount.
    pub fn place_page_mount(&self) -> &PlacePageMount {
        &self.place_page_mount
    }

    /// The version check, on demand, periodic, or right after it was turned on.
    pub fn check_for_update(&self) -> &CheckForUpdate {
        &self.check_for_update
    }

    /// Say this daemon serves: its readiness marker, which the executor of an
    /// Update waits for after the restart (Retour automatique). Called once the
    /// daemon listens and serves.
    pub fn announce_ready(&self) {
        self.update.announce_ready();
    }

    /// The instance's Public URL, read fresh (`stored → env → default`).
    pub async fn public_url(&self) -> String {
        self.public_url.resolve().await
    }

    /// The instance's Pages domain, read fresh (`stored → env → default`);
    /// the default derived from the Public URL when the stored tier cannot
    /// be read.
    pub async fn pages_domain(&self) -> String {
        match self.public_url.pages_domain().await {
            Some(domain) => domain,
            None => pdo_kernel::pages_domain::default_pages_domain(&self.public_url().await),
        }
    }

    /// The provided Runner the Run of `mount` runs on; `None` for the
    /// daemon's machine (a mount outside any Run, or a Run kept here).
    pub(crate) fn runner_of(&self, mount: &PageMount) -> Option<String> {
        mount
            .run_id
            .as_deref()
            .and_then(|run_id| self.runs.provided_runner_of(run_id))
    }

    /// The persistent-service health observed at boot.
    pub fn service_health(&self) -> &ServiceHealth {
        &self.service_health
    }

    /// Check once now, detached and panic-isolated — what turning the
    /// `update_check` setting back on triggers.
    pub fn check_for_update_in_background(self: &Arc<Self>) {
        let platform = self.clone();
        adapters::update_schedule::spawn_isolated("update check (re-enabled)", async move {
            platform.check_for_update.now().await;
        });
    }

    /// Start the version check: load the journal's cache so `GET /update`
    /// answers from it at once, then — when `periodic` — the boot check and the
    /// 6 h loop. Detached: a slow release source never delays the daemon.
    pub fn start_update_checks(self: &Arc<Self>, periodic: bool) {
        adapters::update_schedule::start(self.clone(), periodic);
    }
}
