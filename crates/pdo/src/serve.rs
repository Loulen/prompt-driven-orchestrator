//! `serve(config, extensions)`: start a daemon with its extensions.

use pdo_platform::adapters::extension_public_url::ExtensionPublicUrl;
use pdo_session::adapters::extension_hosted::ExtensionHostedSessions;
use pdo_session::adapters::extension_node_write::ExtensionNodeWrites;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use crate::daemon::router_layer::RouterLayer;
use crate::daemon::{serve_with_config, DaemonConfig, DaemonHandle, ExtensionHostHandle};
use anyhow::{Context, Result};
use pdo_extension_api::Extension;
use pdo_kernel::extension_host::{ExtensionHost, Extensions, HostServices};
use pdo_run::adapters::extension_runs::ExtensionRuns;
use pdo_stats::adapters::extension_history::ExtensionHistory;

use crate::attributes::SqliteAttributes;
pub use crate::config::Config;
use crate::contexts::{self, ContextResources};
use crate::extensions;
use crate::identify::with_identify;
use crate::installed::{self, ExtensionSupervisor};
use crate::marketplace::{self, Marketplace};
pub use crate::release_channel::ReleaseChannel;

/// A running daemon.
pub struct Daemon {
    handle: DaemonHandle,
}

impl Daemon {
    /// The address the daemon actually listens on.
    pub fn addr(&self) -> SocketAddr {
        self.handle.addr
    }

    /// Wait until the daemon stops serving.
    pub async fn wait(self) -> Result<()> {
        self.handle.task.await.context("daemon task join error")?
    }
}

/// Start a daemon with its extensions, in registration order. Returns once the
/// daemon listens.
///
/// With no extension, the caller of every request is the local operator (or the
/// agent of the node session a CLI call comes from), every Operation is
/// allowed, and PDO behaves exactly as without the extension API.
///
/// Refuses to start, before opening anything, when an extension's manifest does
/// not pass registration (an invalid or shared id, or a version of the extension
/// API this build does not implement), or when a Source par défaut is not a
/// Source. The error says which and why.
pub async fn serve(config: Config, extensions: Vec<Box<dyn Extension>>) -> Result<Daemon> {
    let Config {
        addr,
        repo_root,
        mut daemon,
        inner_layer,
        release_channel,
        release_credential,
        brand,
        default_sources,
    } = config;
    daemon.default_sources = daemon
        .default_sources_override
        .take()
        .or(default_sources)
        .unwrap_or_else(|| {
            marketplace::DEFAULT_SOURCES
                .iter()
                .map(|s| s.to_string())
                .collect()
        });
    if let Some(brand) = brand {
        daemon.brand = brand;
    }
    if let Some(channel) = release_channel {
        daemon.release_channel = Some(channel.into_update_channel());
    }
    match (release_credential, daemon.release_channel.as_mut()) {
        (Some(credential), Some(channel)) => channel.credential = Some(credential),
        (Some(_), None) => tracing::warn!(
            "a release identifier provider is declared without a release channel: ignored"
        ),
        (None, _) => {}
    }
    compose(&mut daemon, extensions, inner_layer)?;
    let handle = serve_with_config(addr, repo_root, daemon).await?;
    Ok(Daemon { handle })
}

/// Not covered by semver: register `extensions` and plug into the daemon's
/// knobs what `serve` plugs — the extension host every context asks, the
/// wiring of the contexts (which starts the host: the attribute
/// store, the data folders, the events), the extensions' routes under
/// `/ext/<id>/`, the Marketplace with `daemon.default_sources` (refused when
/// one is not a Source), `inner` (if any) around the assembled router, then
/// `identify` in front of everything. The test suite's daemons use it so they go through
/// the same head as `pdo daemon`.
#[doc(hidden)]
pub fn compose(
    daemon: &mut DaemonConfig,
    extensions: Vec<Box<dyn Extension>>,
    inner: Option<RouterLayer>,
) -> Result<()> {
    let extensions = Extensions::register(extensions).context("the daemon refused an extension")?;
    let defaults =
        marketplace::check_default_sources(&daemon.default_sources).map_err(anyhow::Error::msg)?;
    daemon.extension_host = ExtensionHostHandle(Arc::new(extensions.clone()));
    daemon.router_layer = Some(identify_layer(extensions, inner, defaults, daemon.brand));
    Ok(())
}

/// Not covered by semver: [`compose`]'s router head for a daemon with no
/// extension, for the tests that assemble their [`DaemonConfig`] by hand.
#[doc(hidden)]
pub fn composed_router_layer(inner: Option<RouterLayer>) -> RouterLayer {
    identify_layer(
        Extensions::default(),
        inner,
        Vec::new(),
        crate::Brand::default(),
    )
}

/// The wiring of the contexts (then the start of the extension
/// host), the extensions' routes, `inner` (if any), then `identify` asking the
/// host, in front of everything.
fn identify_layer(
    extensions: Extensions,
    inner: Option<RouterLayer>,
    default_sources: Vec<String>,
    brand: crate::Brand,
) -> RouterLayer {
    let host: Arc<dyn ExtensionHost> = Arc::new(extensions.clone());
    let contexts_host = host.clone();
    let started = extensions.clone();
    // The extensions installed while the daemon runs (CORE-452): one
    // supervisor, shared by the relay of their routes, the gestures on them and
    // the boot that starts the ones of the previous run again.
    let supervisor = Arc::new(ExtensionSupervisor::new(extensions.clone()).named(brand.name()));
    let booted = supervisor.clone();
    let market =
        Arc::new(Marketplace::from_env(supervisor.clone()).with_default_sources(default_sources));
    let market_booted = market.clone();
    RouterLayer::new(move |router| {
        let router = extensions::mount(router, &extensions, &supervisor);
        let router = router.merge(installed::http::router(host.clone(), supervisor.clone()));
        let router = router.merge(marketplace::http::router(host.clone(), market.clone()));
        let router = match &inner {
            Some(inner) => inner.apply(router),
            None => router,
        };
        with_identify(router, host.clone())
    })
    .with_contexts(move |resources| {
        started.start(HostServices {
            attributes: Arc::new(SqliteAttributes::new(resources.db.clone())),
            bus: resources.bus.clone(),
            data_root: extensions_data_root(&resources),
        });
        // The extensions the previous run installed start again, in the
        // background.
        booted.serve_skills(installed::SqliteSkillBank::new(
            resources.db.clone(),
            resources.repo_root.clone(),
        ));
        booted.boot(
            extensions_data_root(&resources),
            extension_bin_root_of(resources.home_root.as_deref(), &resources.repo_root),
        );
        market_booted.boot(resources.home_root.as_deref(), &resources.repo_root);
        // API 0.11: an extension's `Host::project_name` reads the names the
        // workspace context keeps current.
        started.serve_project_names(resources.project_names.clone());
        let contexts = contexts::wire(resources, contexts_host.clone());
        // API 0.9: an extension's `Host::create_run` creates through the Runs;
        // API 0.12 / 0.36: its `Host::presences`, `Host::run_cost` and
        // `Host::run_project` read them.
        started.serve_runs(Arc::new(ExtensionRuns::of(&contexts.run)));
        started.serve_run_views(Arc::new(ExtensionRuns::of(&contexts.run)));
        // The extensions' `Host::runs`, `Host::run_events` and `Host::run_steering`
        // read the history of the Runs as Stats reads them.
        started.serve_run_history(Arc::new(ExtensionHistory::of(&contexts.stats)));
        // API 0.19: its `Host::open_session` and the other gestures of the
        // Sessions hébergées go to the session context.
        started.serve_hosted_sessions(Arc::new(ExtensionHostedSessions(
            contexts.session.hosted().clone(),
        )));
        // API 0.23: its `Host::write_to_node` answers a Node that waits.
        started.serve_node_writes(Arc::new(ExtensionNodeWrites(
            contexts.session.write_to_node().clone(),
        )));
        // API 0.40: its `Host::public_url` reads the instance's Public URL.
        started.serve_public_url(Arc::new(ExtensionPublicUrl::of(&contexts.platform)));
        // API 0.41: its `Host::runner_lost` interrupts the nodes of the Runs on
        // that Runner; API 0.46: its `Host::runner_place_freed` asks again for
        // the Affectation of the waiting Runs.
        let runs = crate::ports::Late::new();
        runs.set(&contexts.run);
        // Its `Host::session_cap` reads the cap the admission applies.
        started.serve_session_cap(Arc::new(crate::ports::session_cap::RunsSessionCap {
            runs: runs.clone(),
            runtime: tokio::runtime::Handle::try_current().ok(),
        }));
        // Its `Host::harness_versions` reads the daemon's machine's and its
        // Runners'.
        let settings = crate::ports::Late::new();
        settings.set(&contexts.settings);
        started.serve_harness_versions(Arc::new(
            crate::ports::harness_versions::DaemonHarnessVersions {
                settings,
                runs: runs.clone(),
                runtime: tokio::runtime::Handle::try_current().ok(),
            },
        ));
        started.serve_runner_signals(Arc::new(crate::ports::runners::RunsRunnerSignals {
            runs,
            runtime: tokio::runtime::Handle::try_current().ok(),
        }));
        contexts
    })
}

/// Where the extensions keep their data: `~/.pdo/extensions/` (the daemon's
/// home override in the tests), or under the daemon's own `.pdo/` without a
/// home.
fn extensions_data_root(resources: &ContextResources) -> PathBuf {
    extensions_data_root_of(resources.home_root.as_deref(), &resources.repo_root)
}

/// Where the installed extensions' executables are kept: `.pdo/extension-bin`
/// under the home, else under the repo root, apart from their data.
pub(crate) fn extension_bin_root_of(
    home_root: Option<&std::path::Path>,
    repo_root: &std::path::Path,
) -> PathBuf {
    home_root
        .unwrap_or(repo_root)
        .join(".pdo")
        .join("extension-bin")
}

/// The extensions' data folder: `.pdo/extensions` under the home, else under
/// the repo root.
pub(crate) fn extensions_data_root_of(
    home_root: Option<&std::path::Path>,
    repo_root: &std::path::Path,
) -> PathBuf {
    home_root
        .unwrap_or(repo_root)
        .join(".pdo")
        .join("extensions")
}
