//! [`Config`]: how a binary starts its daemon, and what a Distribution declares
//! where it composes its `pdo` (release channel, Marque, Sources par défaut).

use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

use anyhow::{Context, Result};
use axum::Router;
use pdo_platform::domain::release_channel::ReleaseCredential;

use crate::brand::Brand;
use crate::daemon::env::{daemon_bind_addr, daemon_cli_config};
use crate::daemon::router_layer::RouterLayer;
use crate::daemon::DaemonConfig;
use crate::release_channel::ReleaseChannel;

/// How to start a daemon.
pub struct Config {
    pub(crate) addr: SocketAddr,
    pub(crate) repo_root: PathBuf,
    pub(crate) daemon: DaemonConfig,
    pub(crate) inner_layer: Option<RouterLayer>,
    pub(crate) release_channel: Option<ReleaseChannel>,
    pub(crate) release_credential: Option<ReleaseCredential>,
    pub(crate) brand: Option<Brand>,
    pub(crate) default_sources: Option<Vec<String>>,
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
            default_sources: None,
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
            default_sources: None,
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

    /// Declare the Sources par défaut of this binary: the Sources
    /// d'extensions its instances list from their first start, next to the
    /// extensions it compiles. Each is `owner/name` (a GitHub repository) or
    /// the https address of an index. Without this call the binary lists PDO's,
    /// [`DEFAULT_EXTENSION_SOURCES`](crate::DEFAULT_EXTENSION_SOURCES); an
    /// empty list lists none.
    ///
    /// Nothing is installed by itself. An instance lists a default once: the
    /// one its Administrator removes stays removed across restarts and
    /// updates, and a default a later version adds arrives at the next start.
    /// The instance reads a default like any Source, when it is asked for: an
    /// unreachable one shows its error and blocks nothing. `serve` refuses to
    /// start when one is not a Source.
    ///
    /// ```no_run
    /// # async fn start() -> anyhow::Result<()> {
    /// // PDO's Sources par défaut, plus the Distribution's own.
    /// let config = pdo::Config::from_cli(None, 5172)?.with_default_sources(
    ///     pdo::DEFAULT_EXTENSION_SOURCES
    ///         .iter()
    ///         .copied()
    ///         .chain(["acme/pdo-tools"]),
    /// );
    /// pdo::serve(config, vec![]).await?.wait().await
    /// # }
    /// ```
    pub fn with_default_sources<S: Into<String>>(
        mut self,
        sources: impl IntoIterator<Item = S>,
    ) -> Self {
        self.default_sources = Some(sources.into_iter().map(Into::into).collect());
        self
    }

    /// Not covered by semver: replace the daemon's knobs. The test suite
    /// uses it to start a daemon that spawns no real agent, and that lists no
    /// Source par défaut unless [`Config::with_default_sources`] comes after.
    #[doc(hidden)]
    pub fn with_daemon_config(mut self, daemon: DaemonConfig) -> Self {
        self.daemon = daemon;
        self.default_sources = Some(Vec::new());
        self
    }

    /// Not covered by semver: the `pdo` the sandbox containers get, for a daemon
    /// whose own binary is not one. The demo daemon of the test extension uses it.
    #[doc(hidden)]
    pub fn with_sandbox_pdo_bin(mut self, pdo: impl Into<PathBuf>) -> Self {
        self.daemon.sandbox_pdo_bin = Some(pdo.into());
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
