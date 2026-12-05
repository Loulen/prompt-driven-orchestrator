//! `serve(config, extensions)`: start a daemon with its extensions.

use pdo_platform::adapters::extension_public_url::ExtensionPublicUrl;
use pdo_session::adapters::extension_hosted::ExtensionHostedSessions;
use pdo_session::adapters::extension_node_write::ExtensionNodeWrites;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;

use crate::daemon::env::{daemon_bind_addr, daemon_cli_config};
use crate::daemon::router_layer::RouterLayer;
use crate::daemon::{serve_with_config, DaemonConfig, DaemonHandle, ExtensionHostHandle};
use anyhow::{Context, Result};
use axum::Router;
use pdo_extension_api::Extension;
use pdo_kernel::extension_host::{ExtensionHost, Extensions, HostServices};
use pdo_platform::domain::release_channel::{ReleaseCredential, UpdateChannel};
use pdo_run::adapters::extension_runs::ExtensionRuns;
use pdo_stats::adapters::extension_history::ExtensionHistory;

use crate::attributes::SqliteAttributes;
use crate::brand::Brand;
use crate::contexts::{self, ContextResources};
use crate::extensions;
use crate::identify::with_identify;
use crate::installed::{self, ExtensionSupervisor};
use crate::marketplace::{self, GithubClient, Marketplace};

/// How to start a daemon.
pub struct Config {
    addr: SocketAddr,
    repo_root: PathBuf,
    daemon: DaemonConfig,
    inner_layer: Option<RouterLayer>,
    release_channel: Option<ReleaseChannel>,
    release_credential: Option<ReleaseCredential>,
    brand: Option<Brand>,
}

/// Where a binary checks for its updates, which version it declares installed,
/// and how it updates itself: its release channel.
///
/// A distribution (a binary that calls [`serve`] with its own extensions) is
/// not the vanilla `pdo`: its version is its own, its releases are published
/// elsewhere, and the vanilla upgrade command would replace it with a `pdo`
/// that has none of its extensions. It declares its channel with
/// [`Config::with_release_channel`]; the daemon then never tries to detect how
/// the binary was installed (Homebrew path, cargo-dist receipt).
///
/// ```no_run
/// # async fn start() -> anyhow::Result<()> {
/// let config = pdo::Config::from_cli(None, 5172)?.with_release_channel(pdo::ReleaseChannel {
///     name: "acme-pdo".into(),
///     installed_version: "0.3.0".into(),
///     source_url: Some("https://api.github.com/repos/acme/acme-pdo/releases/latest".into()),
///     upgrade_command: Some("brew update && brew upgrade acme/tap/acme-pdo".into()),
/// });
/// pdo::serve(config, vec![]).await?.wait().await
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChannel {
    /// Shown in the UI (`acme-pdo`…), next to the version of the core the
    /// binary is built on. `PDO` is the vanilla binary's name.
    pub name: String,
    /// The version compared with the releases of `source_url`: the
    /// distribution's, not the core's.
    pub installed_version: String,
    /// An endpoint in the format of GitHub's `releases/latest` (a JSON object
    /// with a `tag_name`); the release notes are read from the same URL without
    /// its `/latest`. `None`: no version check. The operator's
    /// `PDO_UPDATE_SOURCE_URL` still wins over it.
    pub source_url: Option<String>,
    /// The command the Update button shows and runs, detached from the daemon,
    /// before the service is reinstalled and restarted. `None`: no Update
    /// button, only the reason.
    pub upgrade_command: Option<String>,
}

impl ReleaseChannel {
    /// The platform's view of the channel. Not a `From` impl: that would put a
    /// type of an uncovered crate into the semver-covered surface.
    fn into_update_channel(self) -> UpdateChannel {
        UpdateChannel::declared(
            self.name,
            self.installed_version,
            self.source_url,
            self.upgrade_command,
        )
    }
}

impl Config {
    /// The configuration of `pdo daemon`: listen on `bind:port` (every
    /// interface by default), keep the state under the current directory, read
    /// the environment once.
    pub fn from_cli(bind: Option<IpAddr>, port: u16) -> Result<Self> {
        let repo_root = std::env::current_dir().context("failed to determine current directory")?;
        Ok(Self {
            addr: daemon_bind_addr(bind, port),
            repo_root,
            daemon: daemon_cli_config(bind, port),
            inner_layer: None,
            release_channel: None,
            release_credential: None,
            brand: None,
        })
    }

    /// Listen on `addr` (port `0` picks a free one), keep the state under
    /// `repo_root`, read the environment once.
    pub fn new(addr: SocketAddr, repo_root: impl Into<PathBuf>) -> Self {
        Self {
            addr,
            repo_root: repo_root.into(),
            daemon: DaemonConfig::from_env(),
            inner_layer: None,
            release_channel: None,
            release_credential: None,
            brand: None,
        }
    }

    /// Declare the release channel of this binary. Without this call the daemon
    /// is the vanilla `pdo`: named `PDO`, at the core's version, with no release
    /// source, updated through the install method it detects.
    pub fn with_release_channel(mut self, channel: ReleaseChannel) -> Self {
        self.release_channel = Some(channel);
        self
    }

    /// Declare how this binary's release channel identifies itself to its
    /// release source: `provide` answers the identifier, or `None` for none.
    ///
    /// It is asked at every version check, whose requests (`latest` and the
    /// release notes) present its answer as `Authorization: Bearer <answer>`,
    /// so a new identifier is used from the next check on, without a restart;
    /// and at every Update, whose command receives it in its environment under
    /// `PDO_GITHUB_TOKEN`, for a command that downloads from a private source.
    /// The identifier never appears in the attempt's log, its record or an API
    /// response; the command must not print it either. The daemon the Update
    /// restarts (or the Retour automatique puts back) does not inherit it.
    ///
    /// Without this call, the operator's `PDO_GITHUB_TOKEN`, if set, plays that
    /// role. With it, that variable is no longer read; an answer of `None` (or
    /// blank) means no `Authorization` header, and no identifier for the
    /// command. `provide` runs on the daemon's async runtime and must never
    /// block: answer what is already in memory, kept current elsewhere.
    ///
    /// It belongs to the declared channel: without
    /// [`Config::with_release_channel`], it is ignored (the vanilla source is
    /// public, and must never receive a binary's identifier).
    ///
    /// ```no_run
    /// # async fn start() -> anyhow::Result<()> {
    /// use std::sync::{Arc, RwLock};
    /// // Kept current by whatever renews the identifier.
    /// let identifier: Arc<RwLock<Option<String>>> = Arc::new(RwLock::new(None));
    /// let current = identifier.clone();
    /// let config = pdo::Config::from_cli(None, 5172)?
    ///     .with_release_channel(pdo::ReleaseChannel {
    ///         name: "acme-pdo".into(),
    ///         installed_version: "0.3.0".into(),
    ///         source_url: Some("https://releases.acme.test/acme-pdo/releases/latest".into()),
    ///         upgrade_command: Some("acme-installer --update".into()),
    ///     })
    ///     .with_release_credential(move || current.read().unwrap().clone());
    /// pdo::serve(config, vec![]).await?.wait().await
    /// # }
    /// ```
    pub fn with_release_credential(
        mut self,
        provide: impl Fn() -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.release_credential = Some(ReleaseCredential::declared(provide));
        self
    }

    /// Declare the Marque of this binary: the name and the logo its interface
    /// shows (window title, favicon, top bar, welcome, tours, Version & update).
    /// Without this call the daemon is the vanilla `pdo`, [`Brand::Pdo`]. A
    /// distribution declares it here, at compile time, next to its release
    /// channel: no environment variable, setting or extension changes it.
    ///
    /// ```no_run
    /// # async fn start() -> anyhow::Result<()> {
    /// let config = pdo::Config::from_cli(None, 5172)?.with_brand(pdo::Brand::AcogniDriver);
    /// pdo::serve(config, vec![]).await?.wait().await
    /// # }
    /// ```
    pub fn with_brand(mut self, brand: Brand) -> Self {
        self.brand = Some(brand);
        self
    }

    /// Not covered by semver: replace the daemon's knobs. The test suite
    /// uses it to start a daemon that spawns no real agent.
    #[doc(hidden)]
    pub fn with_daemon_config(mut self, daemon: DaemonConfig) -> Self {
        self.daemon = daemon;
        self
    }

    /// Not covered by semver: wrap the router *inside* `identify`, so the
    /// wrapper sees every request after the actor is set. The test suite uses it
    /// to observe the actor of each request.
    #[doc(hidden)]
    pub fn with_inner_layer(
        mut self,
        layer: impl Fn(Router) -> Router + Send + Sync + 'static,
    ) -> Self {
        self.inner_layer = Some(RouterLayer::new(layer));
        self
    }
}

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
/// not pass registration: an invalid or shared id, or a version of the extension
/// API this build does not implement. The error says which and why.
pub async fn serve(config: Config, extensions: Vec<Box<dyn Extension>>) -> Result<Daemon> {
    let Config {
        addr,
        repo_root,
        mut daemon,
        inner_layer,
        release_channel,
        release_credential,
        brand,
    } = config;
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
/// `/ext/<id>/`, `inner` (if any) around the assembled router, then `identify`
/// in front of everything. The test suite's daemons use it so they go through
/// the same head as `pdo daemon`.
#[doc(hidden)]
pub fn compose(
    daemon: &mut DaemonConfig,
    extensions: Vec<Box<dyn Extension>>,
    inner: Option<RouterLayer>,
) -> Result<()> {
    let extensions = Extensions::register(extensions).context("the daemon refused an extension")?;
    daemon.extension_host = ExtensionHostHandle(Arc::new(extensions.clone()));
    daemon.router_layer = Some(identify_layer(extensions, inner));
    Ok(())
}

/// Not covered by semver: [`compose`]'s router head for a daemon with no
/// extension, for the tests that assemble their [`DaemonConfig`] by hand.
#[doc(hidden)]
pub fn composed_router_layer(inner: Option<RouterLayer>) -> RouterLayer {
    identify_layer(Extensions::default(), inner)
}

/// The wiring of the contexts (then the start of the extension
/// host), the extensions' routes, `inner` (if any), then `identify` asking the
/// host, in front of everything.
fn identify_layer(extensions: Extensions, inner: Option<RouterLayer>) -> RouterLayer {
    let host: Arc<dyn ExtensionHost> = Arc::new(extensions.clone());
    let contexts_host = host.clone();
    let started = extensions.clone();
    // The extensions installed while the daemon runs (CORE-452): one
    // supervisor, shared by the relay of their routes, the gestures on them and
    // the boot that starts the ones of the previous run again.
    let supervisor = Arc::new(ExtensionSupervisor::new(extensions.clone()));
    let booted = supervisor.clone();
    // The Sources the Marketplace reads, and the install of what they publish
    // (CORE-456).
    let market = Arc::new(Marketplace::new(
        supervisor.clone(),
        GithubClient::from_env(),
    ));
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
        booted.boot(
            extensions_data_root(&resources),
            extension_bin_root_of(resources.home_root.as_deref(), &resources.repo_root),
        );
        market_booted.boot(extension_sources_root_of(
            resources.home_root.as_deref(),
            &resources.repo_root,
        ));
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

/// Where the Sources d'extensions and the tokens of the private ones are
/// kept: `.pdo/extension-sources`, apart from the executables and the data.
pub(crate) fn extension_sources_root_of(
    home_root: Option<&std::path::Path>,
    repo_root: &std::path::Path,
) -> PathBuf {
    home_root
        .unwrap_or(repo_root)
        .join(".pdo")
        .join("extension-sources")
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
