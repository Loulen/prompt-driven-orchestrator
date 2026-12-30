//! Shared test harness for Cargo integration tests (testing pyramid layer 3a).
//!
//! Boots a real daemon on an ephemeral port over a `tempfile::TempDir`. No mocking
//! of notify, sqlite, or axum — that's the whole point of layer 3a per ADR 0004.

#![allow(dead_code)]

pub mod flow;
pub mod host_env;
pub mod slow_tmux;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use anyhow::Result;
use pdo::{serve_with_config, DaemonConfig, DaemonHandle};
use tempfile::TempDir;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::protocol::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub struct TestDaemon {
    pub addr: SocketAddr,
    tempdir: TempDir,
    handle: Option<DaemonHandle>,
}

impl TestDaemon {
    pub async fn spawn_at(repo_root: &Path) -> Result<Self> {
        std::fs::create_dir_all(repo_root)?;
        scrub_host_env();
        let tempdir = tempfile::tempdir()?;
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            repo_root.to_path_buf(),
            DaemonConfig {
                tmux_cmd_override: Some("exec sleep 600".to_string()),
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                // Its home is its own: the extensions installed on the
                // real `$HOME` (`~/.pdo/extension-bin`) never start here.
                sandbox_home_override: Some(tempdir.path().join("home")),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                run_trigger_scheduler_loop: false,
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;
        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a fresh daemon backed by a tempdir. The `setup` callback receives the
    /// tempdir path and may seed it (write yaml, init a git repo, etc.) before the
    /// daemon starts.
    ///
    /// The daemon is seeded with a **harmless tmux command override** (a long
    /// `sleep`) so any node session it spawns runs that instead of launching a
    /// real `claude` process. This is per-daemon config — no process-global
    /// `std::env::set_var` — so parallel tests can't race on it (#181). Tests
    /// that need a different tail (e.g. an immediately-exiting command) use
    /// [`TestDaemon::spawn_with_override`].
    pub async fn spawn<F>(setup: F) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        Self::spawn_with_override(setup, Some("exec sleep 600".to_string())).await
    }

    /// Like [`TestDaemon::spawn`] but with an explicit tmux command override.
    ///
    /// - `Some(cmd)` → spawned node/manager sessions run `cmd` instead of claude.
    /// - `None` → real `claude` (no test should pass this; it exists only for
    ///   completeness / parity with production config).
    pub async fn spawn_with_override<F>(setup: F, tmux_cmd_override: Option<String>) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        Self::spawn_inner(setup, tmux_cmd_override, false).await
    }

    /// Spawn a daemon in **nested (no-cleanup) mode**: no boot orphan sweep, no
    /// periodic reaper, no boot recovery, no stale detector — completely passive on
    /// tmux state, exactly as when a sub-claude accidentally runs `pdo daemon`.
    ///
    /// Two kinds of test need it: one that asserts the passivity itself, and one
    /// that creates a tmux session **out of band** (no run in the event log), which
    /// an armed reaper kills on sight as an unrecognised `pdo-*` name — with no TTL
    /// grace on that arm.
    ///
    /// It is a `DaemonConfig` field and not `set_var("PDO_DAEMON_NO_CLEANUP")`
    /// because the env var is process-global while a test binary holds several
    /// daemons: the sibling `remove_var` used to land inside another test's
    /// in-flight `serve_with_config` and boot *that* daemon with cleanup armed.
    /// See `DaemonConfig::nested_daemon`.
    pub async fn spawn_nested<F>(setup: F) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        Self::spawn_inner(setup, Some("exec sleep 600".to_string()), true).await
    }

    async fn spawn_inner<F>(
        setup: F,
        tmux_cmd_override: Option<String>,
        nested_daemon: bool,
    ) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override,
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                // Its home is its own: the extensions installed on the
                // real `$HOME` (`~/.pdo/extension-bin`) never start here.
                sandbox_home_override: Some(tempdir.path().join("home")),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                // #450: tests drive firing via the `run_trigger_tick` seam; the
                // heartbeat's boot tick would race it.
                run_trigger_scheduler_loop: false,
                // A TestDaemon is a TOP-LEVEL daemon (sweeps armed) whatever env
                // the suite was launched with; `spawn_nested` is the only opt-out.
                nested_daemon,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon from the default [`DaemonConfig`] (harmless `exec sleep 600`
    /// tail, no Trigger heartbeat, sweeps armed), handing `configure` the tempdir
    /// and the config to adjust before boot. For the combinations the dedicated
    /// constructors above don't cover — e.g. a nested (sweep-free) daemon whose
    /// home is the tempdir, which the temporary snapshot suite needs to stay
    /// deterministic.
    pub async fn spawn_configured<F, C>(setup: F, configure: C) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
        C: FnOnce(&Path, &mut DaemonConfig),
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;
        let mut config = DaemonConfig {
            tmux_cmd_override: Some("exec sleep 600".to_string()),
            router_layer: Some(pdo::composed_router_layer(None)),
            // Its home is its own unless `configure` says otherwise: an
            // archived Run is kept there, never in the real `~/.pdo/runs`.
            sandbox_home_override: Some(tempdir.path().join("home")),
            ..DaemonConfig::default()
        };
        configure(tempdir.path(), &mut config);

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            config,
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon from the default [`DaemonConfig`] with `extensions`
    /// registered the way `pdo::serve` registers them: every context asks them
    /// for the Autorisation d'opération, and `identify` asks them who calls.
    pub async fn spawn_with_extensions<F>(
        setup: F,
        extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
    ) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        Self::spawn_with_extensions_in(setup, extensions, false).await
    }

    /// [`TestDaemon::spawn_with_extensions`] in **nested (no-cleanup) mode**,
    /// as a daemon launched with `PDO_DAEMON_NO_CLEANUP=1` (see
    /// [`TestDaemon::spawn_nested`]).
    pub async fn spawn_nested_with_extensions<F>(
        setup: F,
        extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
    ) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        Self::spawn_with_extensions_in(setup, extensions, true).await
    }

    async fn spawn_with_extensions_in<F>(
        setup: F,
        extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
        nested_daemon: bool,
    ) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;
        let mut config = DaemonConfig {
            tmux_cmd_override: Some("exec sleep 600".to_string()),
            // The extensions' data folders (`~/.pdo/extensions/<id>/`) stay in
            // the tempdir, never the real `$HOME`.
            sandbox_home_override: Some(tempdir.path().join("home")),
            nested_daemon,
            ..DaemonConfig::default()
        };
        pdo::compose(&mut config, extensions, None)?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            config,
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// [`TestDaemon::spawn_with_extensions`] over an existing `repo_root`
    /// (and its `.pdo/pdo.db`): what a daemon restarted with extensions finds.
    pub async fn spawn_at_with_extensions(
        repo_root: &Path,
        extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
    ) -> Result<Self> {
        let tempdir = tempfile::tempdir()?;
        let mut config = DaemonConfig {
            tmux_cmd_override: Some("exec sleep 600".to_string()),
            sandbox_home_override: Some(tempdir.path().join("home")),
            ..DaemonConfig::default()
        };
        pdo::compose(&mut config, extensions, None)?;
        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            repo_root.to_path_buf(),
            config,
        )
        .await?;
        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// [`TestDaemon::spawn_at_with_extensions`] whose sandbox wiring runs
    /// `docker_cmd` instead of the real `docker` (see
    /// [`TestDaemon::spawn_with_docker_override`]).
    pub async fn spawn_at_with_extensions_and_docker(
        repo_root: &Path,
        extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
        docker_cmd: String,
    ) -> Result<Self> {
        let tempdir = tempfile::tempdir()?;
        let mut config = DaemonConfig {
            tmux_cmd_override: Some("exec sleep 600".to_string()),
            sandbox_home_override: Some(tempdir.path().join("home")),
            docker_cmd_override: Some(docker_cmd),
            ..DaemonConfig::default()
        };
        pdo::compose(&mut config, extensions, None)?;
        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            repo_root.to_path_buf(),
            config,
        )
        .await?;
        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// [`TestDaemon::spawn_at_with_extensions`] with the home the daemon
    /// keeps the extensions' data and the installed executables under chosen:
    /// what a daemon restarted over the same instance finds (CORE-452).
    pub async fn spawn_at_in_home(
        repo_root: &Path,
        home: &Path,
        extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
    ) -> Result<Self> {
        Self::spawn_at_in_home_offering(repo_root, home, extensions, Vec::new()).await
    }

    /// [`TestDaemon::spawn_at_in_home`] composed with `default_sources`, the
    /// Sources par défaut a Distribution declares (CORE-476).
    pub async fn spawn_at_in_home_offering(
        repo_root: &Path,
        home: &Path,
        extensions: Vec<Box<dyn pdo::extension_api::Extension>>,
        default_sources: Vec<String>,
    ) -> Result<Self> {
        let mut config = DaemonConfig {
            tmux_cmd_override: Some("exec sleep 600".to_string()),
            sandbox_home_override: Some(home.to_path_buf()),
            default_sources,
            ..DaemonConfig::default()
        };
        pdo::compose(&mut config, extensions, None)?;
        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            repo_root.to_path_buf(),
            config,
        )
        .await?;
        Ok(Self {
            addr: handle.addr,
            tempdir: tempfile::tempdir()?,
            handle: Some(handle),
        })
    }

    /// The home the daemon keeps the extensions' data and the installed
    /// executables under (`<tempdir>/home`, for the constructors that give
    /// extensions).
    pub fn home(&self) -> std::path::PathBuf {
        self.tempdir.path().join("home")
    }

    /// Spawn a daemon whose sandbox wiring shells out to a **fake `docker`** (#407).
    ///
    /// `docker_cmd` is the command every sandbox docker call runs instead of the
    /// real binary (e.g. a script that logs its argv and canned-responds to
    /// `inspect`/`create`/`start`/`exec`/`rm`). The tmux tail stays the harmless
    /// `exec true` so a sandboxed node's *host-side* wrapper collapses instantly —
    /// no real claude, no lingering session. Per-daemon config, no `std::env`
    /// race (#181). No docker teardown in `Drop`: the fake creates no real
    /// container.
    pub async fn spawn_with_docker_override<F>(setup: F, docker_cmd: String) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override: Some("exec true".to_string()),
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: Some(docker_cmd),
                // #407: stage the sandbox home UNDER the tempdir so the test never
                // touches the real `$HOME` (`~/.pdo/sandbox`, `~/.claude`).
                sandbox_home_override: Some(tempdir.path().to_path_buf()),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                // #450: tests drive firing via the `run_trigger_tick` seam; the
                // heartbeat's boot tick would race it.
                run_trigger_scheduler_loop: false,
                // See the sibling constructors: armed sweeps, per-daemon opt-out.
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon whose `$HOME` for transcript reads is the tempdir (#469).
    ///
    /// `sandbox_home_override` is the seam `sandbox_run::transcripts_root` resolves
    /// against, and for an `off` Run it *is* the host home — so a test can plant a
    /// Claude Code transcript at `<repo_root>/.claude/projects/<encoded cwd>/` and
    /// the sweep will read it, without touching the real `~/.claude` and without a
    /// process-global `std::env::set_var("HOME", …)` (which would confine the whole
    /// binary to a single test, #181).
    ///
    /// No fake docker: these tests exercise the `off` path.
    pub async fn spawn_with_home_override<F>(
        setup: F,
        tmux_cmd_override: Option<String>,
    ) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override,
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                sandbox_home_override: Some(tempdir.path().to_path_buf()),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                // #450: tests drive firing via the `run_trigger_tick` seam; the
                // heartbeat's boot tick would race it.
                run_trigger_scheduler_loop: false,
                // See the sibling constructors: armed sweeps, per-daemon opt-out.
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon with a **fake `docker`** AND an explicit tmux tail override
    /// (#408). Like [`TestDaemon::spawn_with_docker_override`] but the caller
    /// chooses the tail: pass `Some("exec sleep 600")` so a sandboxed node's
    /// session stays **alive** long enough to exercise the live-run observability
    /// paths (cost + stale-detection reading the staged home). The default
    /// docker-override harness pins the tail to `exec true`, which collapses the
    /// session instantly — too short to prove "stale reads the staging".
    ///
    /// `sandbox_home_override` is the tempdir, so the staging
    /// (`<tempdir>/.pdo/sandbox/<run>/…`) and the host `~/.claude`
    /// (`<tempdir>/.claude/…`) both live under the test's own dir — hermetic, no
    /// real `$HOME` touched.
    pub async fn spawn_with_docker_and_tmux_override<F>(
        setup: F,
        docker_cmd: String,
        tmux_cmd_override: Option<String>,
    ) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override,
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: Some(docker_cmd),
                sandbox_home_override: Some(tempdir.path().to_path_buf()),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                // #450: tests drive firing via the `run_trigger_tick` seam; the
                // heartbeat's boot tick would race it.
                run_trigger_scheduler_loop: false,
                // See the sibling constructors: armed sweeps, per-daemon opt-out.
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon that **panics** the scheduler tick when a due Trigger named
    /// `panic_name` is processed (#222 fault injection). Lets a test prove the
    /// panic is isolated and the scheduler keeps firing. Per-daemon config, so no
    /// process-global env race (#181). Uses the same harmless `sleep` tmux tail as
    /// [`TestDaemon::spawn`].
    pub async fn spawn_with_panic_trigger<F>(setup: F, panic_name: &str) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override: Some("exec sleep 600".to_string()),
                panic_on_trigger_name: Some(panic_name.to_string()),
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                // Its home is its own: the extensions installed on the
                // real `$HOME` (`~/.pdo/extension-bin`) never start here.
                sandbox_home_override: Some(tempdir.path().join("home")),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                // #450: tests drive firing via the `run_trigger_tick` seam; the
                // heartbeat's boot tick would race it.
                run_trigger_scheduler_loop: false,
                // See the sibling constructors: armed sweeps, per-daemon opt-out.
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon whose price source is `price_source_url` and whose boot
    /// refresh is ARMED (#427).
    ///
    /// `sandbox_home_override` is the tempdir, so `~/.pdo/prices/` resolves under
    /// the test's own dir — the price files are read from the HOST home root, so
    /// without this the test would read (and the sync would WRITE) the real
    /// `~/.pdo/prices/`.
    ///
    /// `price_refresh_at_boot: true` is deliberate and safe: the boot pass only
    /// refreshes an EXISTING `fetched.json`, and a fresh tempdir has none — so a
    /// test that plants no cache proves "zero request" against production's own
    /// gate, and one that plants a stale cache drives the refresh through
    /// [`pdo::DaemonHandle::run_price_refresh_tick`] rather than racing the
    /// detached boot task.
    pub async fn spawn_with_price_source<F>(setup: F, price_source_url: String) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override: Some("exec true".to_string()),
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                sandbox_home_override: Some(tempdir.path().to_path_buf()),
                sandbox_pdo_bin: None,
                price_source_url: Some(price_source_url),
                price_refresh_at_boot: true,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                // #450: deterministic tick seam — no background heartbeat.
                run_trigger_scheduler_loop: false,
                // See the sibling literals: armed sweeps, per-daemon opt-out.
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon whose `POST /update/apply` runs the **fixture executor**
    /// `executor` instead of `sh <script>` (#699), with the installation method and
    /// the supervision forced: a test binary is neither brewed nor supervised, and the
    /// AC is about what the executor RECEIVES for each method. Home override → the
    /// journal (`~/.pdo/update/`) lands under the tempdir.
    pub async fn spawn_with_update_executor<F>(
        setup: F,
        executor: String,
        install_method: pdo_platform::domain::install::InstallMethod,
        supervision: pdo_platform::domain::install::Supervision,
    ) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override: Some("exec sleep 600".to_string()),
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                sandbox_home_override: Some(tempdir.path().to_path_buf()),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: Some(executor),
                install_method_override: Some(install_method),
                supervision_override: Some(supervision),
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                run_trigger_scheduler_loop: false,
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon whose release source is `update_source_url` (#697): the home
    /// override puts `~/.pdo/update/check.json` under the tempdir and the periodic
    /// loop stays off, so a test drives [`Self::run_update_check_tick`] itself.
    pub async fn spawn_with_update_source<F>(setup: F, update_source_url: String) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        // The `env` tier of the update check wins over every other: a daemon that
        // runs the suite from its own node session exports `PDO_UPDATE_CHECK=0`,
        // which would silence every check under test. Nothing in this binary sets
        // it (nextest runs one process per test).
        std::env::remove_var("PDO_UPDATE_CHECK");
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override: Some("exec true".to_string()),
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                sandbox_home_override: Some(tempdir.path().to_path_buf()),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: Some(update_source_url),
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                allowed_ws_origins: Vec::new(),
                default_sources: Vec::new(),
                default_sources_override: None,
                // #450: deterministic tick seam — no background heartbeat.
                run_trigger_scheduler_loop: false,
                // See the sibling literals: armed sweeps, per-daemon opt-out.
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    /// Spawn a daemon whose WebSocket Origin allowlist is EXTENDED with `origins`
    /// (#564), as if `PDO_ALLOWED_WS_ORIGINS` were set. Additive: the four
    /// localhost/127.0.0.1 defaults still pass, so a test can assert both that a
    /// configured public origin is accepted and that loopback keeps working.
    ///
    /// Per-daemon config, never a process-global `std::env::set_var` (#181): the
    /// env is read exactly once in `DaemonConfig::from_env`, and the seam a test
    /// drives is this `DaemonConfig` field. The daemon binds an ephemeral port,
    /// so an allowlist entry must be PORT-INDEPENDENT (a public domain, not
    /// `127.0.0.1:<port>` — the defaults already cover loopback).
    pub async fn spawn_with_allowed_ws_origins<F>(setup: F, origins: Vec<String>) -> Result<Self>
    where
        F: FnOnce(&Path) -> Result<()>,
    {
        let tempdir = tempfile::tempdir()?;
        setup(tempdir.path())?;

        scrub_host_env();
        let handle = serve_with_config(
            SocketAddr::from(([127, 0, 0, 1], 0)),
            tempdir.path().to_path_buf(),
            DaemonConfig {
                tmux_cmd_override: Some("exec true".to_string()),
                panic_on_trigger_name: None,
                panic_on_stale_sweep: false,
                panic_on_spawn: false,
                service_health_override: None,
                docker_cmd_override: None,
                // Its home is its own: the extensions installed on the
                // real `$HOME` (`~/.pdo/extension-bin`) never start here.
                sandbox_home_override: Some(tempdir.path().join("home")),
                sandbox_pdo_bin: None,
                price_source_url: None,
                price_refresh_at_boot: false,
                update_source_url: None,
                core_source_url: None,
                release_channel: None,
                brand: pdo::Brand::Pdo,
                run_update_check_loop: false,
                update_executor_override: None,
                install_method_override: None,
                supervision_override: None,
                relaunch_command: None,
                update_seams: Default::default(),
                // #450: deterministic tick seam — no background heartbeat.
                run_trigger_scheduler_loop: false,
                // See the sibling literals: armed sweeps, per-daemon opt-out.
                nested_daemon: false,
                router_layer: Some(pdo::composed_router_layer(None)),
                extension_host: Default::default(),
                allowed_ws_origins: origins,
                default_sources: Vec::new(),
                default_sources_override: None,
            },
        )
        .await?;

        Ok(Self {
            addr: handle.addr,
            tempdir,
            handle: Some(handle),
        })
    }

    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// `GET {path}` decoded as JSON, retried for a few seconds on a transient
    /// transport failure (connection reset, truncated body, non-2xx while the
    /// daemon is saturated by the parallel suite). Tests that poll the run
    /// record are about sequencing, not about one HTTP round trip: a single
    /// hiccup under load must not fail them. Panics once the window is over.
    pub async fn get_json(&self, path: &str) -> serde_json::Value {
        let url = format!("{}{}", self.url(), path);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let attempt = async {
                reqwest::get(&url)
                    .await?
                    .error_for_status()?
                    .json::<serde_json::Value>()
                    .await
            }
            .await;
            match attempt {
                Ok(v) => return v,
                Err(e) if std::time::Instant::now() >= deadline => {
                    panic!("GET {url} kept failing: {e}")
                }
                Err(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
            }
        }
    }

    /// Manager on demand: flip the instance auto-start flag ON for this daemon.
    ///
    /// The default is now OFF — a Run starts managerless — so any test asserting
    /// the auto-spawned manager (its session, its preamble, or the `claude`
    /// staging set it fills as the Run's first claude session) must opt back in
    /// explicitly, the same way a user would. Per-daemon through `PUT /settings`
    /// (the stored tier), never a process-global `std::env::set_var` (#181).
    /// Call it after [`TestDaemon::spawn`] and BEFORE creating the Run.
    pub async fn enable_manager(&self) {
        let resp = reqwest::Client::new()
            .put(format!("{}/settings", self.url()))
            .json(&serde_json::json!({ "manager_enabled": true }))
            .send()
            .await
            .expect("PUT /settings (manager_enabled)");
        assert!(
            resp.status().is_success(),
            "enabling the manager failed: {}",
            resp.status()
        );
    }

    pub fn repo_root(&self) -> &Path {
        self.tempdir.path()
    }

    /// The durable store of `run_id` (ADR-0020), under the daemon's own home
    /// root, never the process `$HOME`.
    pub fn durable_run_dir(&self, run_id: &str) -> std::path::PathBuf {
        self.handle
            .as_ref()
            .and_then(|handle| handle.durable_run_dir(run_id))
            .expect("a test daemon has a home root")
    }

    /// The `target_repo` a test Run or Trigger should name (#470, ADR-0033).
    ///
    /// `target_repo` is **required** at every write boundary — the daemon's own
    /// working directory is no longer an implicit Run target. Every test in this
    /// directory was written against that old implicit default, so naming the
    /// daemon root here keeps the exact same semantics, now stated explicitly.
    /// Put this in every `POST /runs` and `POST /triggers` body.
    pub fn target_repo(&self) -> String {
        self.repo_root().to_string_lossy().into_owned()
    }

    /// The Claude Code session id this daemon pinned for `node_id`'s latest
    /// iteration, read back from its `node_started` payload (#473).
    ///
    /// Mandatory for any test that **plants** a transcript. Since #473 the liveness
    /// sweep resolves a node's transcript by exact filename — `<session_id>.jsonl`
    /// under the encoded-cwd project dir — instead of picking the newest `.jsonl`
    /// in that dir, so a fixture written under any other name resolves to nothing
    /// and the sweep sees "no signal" rather than the planted turn state. The id is
    /// a fresh uuid per spawn, so reading it back is the only way to know it.
    ///
    /// Panics if the node has no `node_started` yet, or none carrying an id (a
    /// `script` node legitimately has none — it launches no agent and nothing would
    /// resolve its transcript anyway).
    pub async fn pinned_session_id(&self, run_id: &str, node_id: &str) -> String {
        let events: Vec<serde_json::Value> = reqwest::Client::new()
            .get(format!("{}/runs/{run_id}/events", self.url()))
            .send()
            .await
            .expect("GET /runs/<id>/events")
            .json()
            .await
            .expect("events decode as JSON");

        // The LAST `node_started` for this node: a `restart_node` of the same
        // iteration pins a fresh id, and the sweep reads back the latest one.
        events
            .iter()
            .filter(|e| e["kind"] == "node_started" && e["node_id"] == node_id)
            .filter_map(|e| e["payload"]["session_id"].as_str())
            .next_back()
            .unwrap_or_else(|| {
                panic!(
                    "no node_started with a pinned session_id for {node_id} in run {run_id} \
                     — plant the transcript AFTER the node has started"
                )
            })
            .to_string()
    }

    /// Tmux socket scoped to this daemon (`tmux -L <name>`). Tests that
    /// spawn or inspect tmux sessions out-of-band must use this socket so
    /// they hit the same tmux server the daemon talks to.
    pub fn tmux_socket(&self) -> String {
        pdo_session::domain::names::tmux_socket_name(self.addr.port())
    }

    /// Drive a single Trigger scheduler tick synchronously (test seam).
    pub async fn run_trigger_tick(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.run_trigger_tick().await;
        }
    }

    /// Drive a single stale-detection sweep synchronously (test seam, #213).
    pub async fn run_stale_detection_tick(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.run_stale_detection_tick().await;
        }
    }

    /// Measure the Runs' footprints on the disk synchronously (the Santé du
    /// disque's 5 min loop, CORE-396).
    pub async fn measure_disk_tick(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.measure_disk_tick().await;
        }
    }

    /// Run the boot-recovery reconciliation pass synchronously (test seam, #213).
    pub async fn run_boot_recovery_tick(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.run_boot_recovery_tick().await;
        }
    }

    /// Run the boot price-table refresh synchronously (test seam, #427). Production
    /// spawns this DETACHED at startup; a test must drive it rather than race it.
    /// Run one periodic version-check pass (#697) — the boot check and the 6 h loop
    /// share this exact code — instead of racing the detached task (disabled in the
    /// test literals via `run_update_check_loop: false`).
    pub async fn run_update_check_tick(&self) {
        self.handle.as_ref().unwrap().run_update_check_tick().await;
    }

    pub async fn run_price_refresh_tick(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.run_price_refresh_tick().await;
        }
    }

    /// Run a single orphan-sweep (reaper) pass synchronously (test seam, #316).
    pub async fn run_orphan_sweep_tick(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.run_orphan_sweep_tick().await;
        }
    }

    /// Shorten `/ws`'s liveness for the connections opened from now: a Ping
    /// every `ping_every`, mute after `mute_after` of silence.
    pub fn set_stream_liveness(
        &self,
        ping_every: std::time::Duration,
        mute_after: std::time::Duration,
    ) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .set_stream_liveness(ping_every, mute_after);
    }

    /// Open a WebSocket connection to `/ws` from the tab `tab`, as the caller
    /// the test extension identifies by `actor`.
    pub async fn connect_ws_from_tab(
        &self,
        actor: &str,
        tab: &str,
    ) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut request = format!("ws://{}/ws?tab={tab}", self.addr).into_client_request()?;
        request
            .headers_mut()
            .insert("x-pdo-test-actor", actor.parse()?);
        let (ws, _) = tokio_tungstenite::connect_async(request).await?;
        Ok(ws)
    }

    /// Arm the one-shot stale-sweep poison so the next stale-detection sweep
    /// panics, then disarms itself (#251 fault injection, test seam). Arm *after*
    /// boot so the immediate startup sweep doesn't consume it.
    pub fn arm_stale_panic(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.arm_stale_panic();
        }
    }

    /// Arm the one-shot spawn poison so the next `spawn_node` panics inside its
    /// post-worktree span, then disarms itself (#279 fault injection, test seam).
    /// Arm *after* boot and *before* the spawn under test (e.g. before `POST
    /// /runs` so the entry-node spawn consumes it).
    pub fn arm_spawn_panic(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.arm_spawn_panic();
        }
    }

    /// Arm the terminal-tail gate (#304 fault injection, test seam): the
    /// detached tail of the next `node_done`/`node_fail`/`node_skip` parks at
    /// its head until [`Self::release_node_done_gate`], holding the run-advance
    /// window open so the test can drop the client connection inside it.
    pub fn arm_node_done_gate(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.arm_node_done_gate();
        }
    }

    /// Release the terminal-tail gate (#304): disarm and wake parked tails.
    pub fn release_node_done_gate(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.release_node_done_gate();
        }
    }

    /// Wait until the detached tail of every terminal event is over (test
    /// seam), the launch of the successors included.
    pub async fn terminal_tails_settled(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.terminal_tails_settled().await;
        }
    }

    /// Hold the teardowns queued from now before they start (test seam), until
    /// [`Self::release_teardown_gate`].
    pub fn arm_teardown_gate(&self) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .arm_teardown_gate();
    }

    /// Let the held teardowns start.
    pub fn release_teardown_gate(&self) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .release_teardown_gate();
    }

    /// Wait until every teardown queued is done: an archive answers before
    /// its Runs leave the disk.
    pub async fn teardowns_settled(&self) {
        if let Some(handle) = self.handle.as_ref() {
            handle.teardowns_settled().await;
        }
    }

    /// Resume the teardowns left on the disk, as the boot does (test seam).
    pub async fn resume_teardowns_tick(&self) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .resume_teardowns_tick()
            .await;
    }

    /// Shorten the beat of the terminal sockets opened next (test seam).
    pub fn set_terminal_beat_interval(&self, interval: std::time::Duration) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .set_terminal_beat_interval(interval);
    }

    /// Publish `count` throwaway messages on the bus at once, so a `/ws`
    /// client lags (test seam).
    pub fn flood_bus(&self, count: usize) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .flood_bus(count);
    }

    /// Force a Trigger's next fire into the past so the next tick treats it as
    /// due (test seam).
    pub async fn force_trigger_due(&self, trigger_id: &str) {
        if let Some(handle) = self.handle.as_ref() {
            handle.force_trigger_due(trigger_id).await;
        }
    }

    /// Seed a Trigger row with a NULL `target_repo` — a **pre-#470 record**
    /// (ADR-0033). `POST /triggers` refuses that shape now, so a test that needs
    /// one has to go under the API. Returns the new trigger id.
    pub async fn seed_legacy_trigger_without_target_repo(
        &self,
        name: &str,
        pipeline_id: &str,
        cron: &str,
        guard_command: Option<&str>,
    ) -> String {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .seed_legacy_trigger_without_target_repo(name, pipeline_id, cron, guard_command)
            .await
    }

    /// Seed a `run_started` event with no `target_repo` — a pre-#470 Run record
    /// (ADR-0033). Same reason as the Trigger seam above.
    pub async fn seed_legacy_run_without_target_repo(&self, run_id: &str, pipeline_name: &str) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .seed_legacy_run_without_target_repo(run_id, pipeline_name)
            .await;
    }

    /// Seed a started Run working in `target_repo`, nothing on disk (CORE-5).
    pub async fn seed_run_in(&self, run_id: &str, pipeline_name: &str, target_repo: &str) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .seed_run_in(run_id, pipeline_name, target_repo)
            .await;
    }

    /// Seed a started child Run of `parent_run_id`, created from its
    /// `parent_node_id` session, working in `target_repo`, nothing on disk.
    pub async fn seed_child_run_in(
        &self,
        run_id: &str,
        pipeline_name: &str,
        target_repo: &str,
        parent_run_id: &str,
        parent_node_id: &str,
    ) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .seed_child_run_in(
                run_id,
                pipeline_name,
                target_repo,
                parent_run_id,
                parent_node_id,
            )
            .await;
    }

    /// Append `event` to the log as given, its `ts` included; nothing on disk.
    pub async fn seed_event(&self, event: pdo_run::domain::event::Event) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .seed_event(event)
            .await;
    }

    /// Seed the archival of `run_id`, nothing on disk.
    pub async fn seed_run_archived(&self, run_id: &str) {
        self.handle
            .as_ref()
            .expect("daemon handle")
            .seed_run_archived(run_id)
            .await;
    }

    /// Open a WebSocket connection to `/ws`, as the caller the test extension
    /// identifies by `actor` (its `x-pdo-test-actor` header).
    pub async fn connect_ws_as(
        &self,
        actor: &str,
    ) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>> {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut request = format!("ws://{}/ws", self.addr).into_client_request()?;
        request
            .headers_mut()
            .insert("x-pdo-test-actor", actor.parse()?);
        let (ws, _) = tokio_tungstenite::connect_async(request).await?;
        Ok(ws)
    }

    /// Open a WebSocket connection to `/ws`. Returns the connected stream so the
    /// test can read the initial `{"type":"ready"}` and any subsequent events.
    pub async fn connect_ws(&self) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>> {
        let url = format!("ws://{}/ws", self.addr);
        let (ws, _) = tokio_tungstenite::connect_async(&url).await?;
        Ok(ws)
    }
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.task.abort();
        }

        // Tear down the daemon's private tmux socket (#181). `task.abort()` only
        // stops the in-process axum task — the tmux *server* and the
        // `claude`/`sleep` children the daemon spawned via `tmux new-session`
        // are separate processes that would otherwise outlive the test, leaking
        // sessions and (without the command override) real claude. The socket is
        // scoped per daemon-port (`pdo-<port>`), so killing its server can
        // only reap *this* daemon's sessions — never another test's or a live
        // daemon's. Best-effort throughout: a missing socket / absent tmux is
        // fine.
        let socket = self.tmux_socket();
        let _ = std::process::Command::new("tmux")
            .args(["-L", &socket, "kill-server"])
            .output();

        // `kill-server` terminates the server but leaves the stale socket *file*
        // behind, and a test body that already killed the server itself leaves
        // one too. Unlink it so no `pdo-<port>` socket survives the test.
        // The socket name embeds this daemon's unique ephemeral port, so it is
        // ours alone — never the live daemon (`pdo-6172`) or a sibling test.
        // tmux stores sockets under `${TMUX_TMPDIR:-/tmp}/tmux-<uid>/`; we don't
        // know our uid without libc, so unlink the file from every readable
        // `tmux-*` dir there (only the matching name is touched).
        let tmux_tmp = std::env::var("TMUX_TMPDIR").unwrap_or_else(|_| "/tmp".to_string());
        if let Ok(entries) = std::fs::read_dir(&tmux_tmp) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().starts_with("tmux-") {
                    let _ = std::fs::remove_file(entry.path().join(&socket));
                }
            }
        }
    }
}

/// A suite run from a node session inherits that instance's settings through
/// the environment; the daemon under test must start from none of them. No
/// test sets these variables (nextest runs one process per test). Already gone
/// since the process-start strip (`host_env`, CORE-596): kept as a no-op guard.
fn scrub_host_env() {
    std::env::remove_var(pdo_kernel::public_url::PUBLIC_URL_ENV);
    std::env::remove_var(pdo_kernel::pages_domain::PAGES_DOMAIN_ENV);
}

#[allow(dead_code)]
pub fn ws_text(msg: &Message) -> Option<&str> {
    match msg {
        Message::Text(s) => Some(s.as_str()),
        _ => None,
    }
}

// Process-global env vars: shared serial guards.
//
// The whole `tests/` tree now compiles into ONE binary (`tests/it.rs`), so
// `cargo test` runs every test as a thread in a single process. Env vars that
// used to be safe because "this file is the only one that touches it, and each
// file is its own process" are no longer safe: two files setting the same var
// now overlap, and the first to finish unsets it under the other.
//
// The locks live here, not in a test file, so tests in *any* file contend on the
// same mutex.
//
// `EnvVarGuard` restores on `Drop`, so a panicking test still puts the previous
// value back and still releases the lock — a manual `remove_var` at the end of
// the test body does neither.

/// Serialises `PDO_SESSION_CAP` between `session_cap_admission.rs` and
/// `admission_concurrency.rs` — both set it, to different values, and both
/// assert on the cap they set.
static SESSION_CAP_LOCK: Mutex<()> = Mutex::new(());

/// Serialises `PDO_GUARD_TIMEOUT_MS` between `guard_dry_run_timeout.rs` and
/// `trigger_scheduler.rs`.
static GUARD_TIMEOUT_LOCK: Mutex<()> = Mutex::new(());

/// Holds a contended env var at a chosen value, and holds the lock that makes
/// that exclusive, for as long as the guard is alive.
///
/// `Drop` restores the previous value (or unsets it if there was none) *before*
/// releasing the lock — the `_lock` field is declared last, so it is dropped
/// last. Bind it to a named local (`let _cap = …`), never to `_`: `let _ = …`
/// drops it immediately and the protection evaporates.
pub struct EnvVarGuard {
    key: &'static str,
    previous: Option<String>,
    // Dropped after the `Drop` impl below has restored `key`.
    _lock: MutexGuard<'static, ()>,
}

impl EnvVarGuard {
    /// Take `lock`, then snapshot and overwrite `key`.
    ///
    /// The snapshot is taken *after* the lock is held. Reading it earlier is the
    /// bug this replaces: a test that snapshotted first could observe a value a
    /// concurrent test had just set, and then "restore" that foreign value
    /// permanently once the other test had already removed it.
    fn acquire(lock: &'static Mutex<()>, key: &'static str, value: &str) -> Self {
        Self::acquire_value(lock, key, Some(value))
    }

    /// [`EnvVarGuard::acquire`], `None` unsetting `key`.
    fn acquire_value(lock: &'static Mutex<()>, key: &'static str, value: Option<&str>) -> Self {
        // Poisoning is tolerated on purpose: one panicking test must not cascade
        // into false failures in every other test that wants this var.
        let _lock = lock.lock().unwrap_or_else(|e| e.into_inner());
        let previous = std::env::var(key).ok();
        match value {
            Some(value) => std::env::set_var(key, value),
            None => std::env::remove_var(key),
        }
        Self {
            key,
            previous,
            _lock,
        }
    }
}

impl Drop for EnvVarGuard {
    fn drop(&mut self) {
        match self.previous.take() {
            Some(v) => std::env::set_var(self.key, v),
            None => std::env::remove_var(self.key),
        }
    }
}

/// Serialises `PDO_TERMINAL`, the terminal the two `…/attach` routes pop out.
/// Tests point it at a recording stub so no real terminal ever opens.
static TERMINAL_LOCK: Mutex<()> = Mutex::new(());

/// Set `PDO_TERMINAL` for the lifetime of the returned guard, excluding any other
/// test that also wants it.
#[must_use = "the terminal override is restored as soon as the guard is dropped"]
pub fn lock_terminal(value: impl AsRef<str>) -> EnvVarGuard {
    EnvVarGuard::acquire(&TERMINAL_LOCK, "PDO_TERMINAL", value.as_ref())
}

/// Set `PDO_SESSION_CAP` for the lifetime of the returned guard, excluding any
/// other test that also wants it.
#[must_use = "the cap is restored as soon as the guard is dropped"]
pub fn lock_session_cap(value: impl AsRef<str>) -> EnvVarGuard {
    EnvVarGuard::acquire(
        &SESSION_CAP_LOCK,
        pdo_run::domain::admission::SESSION_CAP_ENV,
        value.as_ref(),
    )
}

/// Unset `PDO_SESSION_CAP` for the lifetime of the returned guard, excluding
/// any other test that also wants it: the default tier answers.
#[must_use = "the cap is restored as soon as the guard is dropped"]
pub fn lock_session_cap_unset() -> EnvVarGuard {
    EnvVarGuard::acquire_value(
        &SESSION_CAP_LOCK,
        pdo_run::domain::admission::SESSION_CAP_ENV,
        None,
    )
}

/// Serialises `PDO_UPDATE_CHECK`, the `env` tier of the update check.
static UPDATE_CHECK_LOCK: Mutex<()> = Mutex::new(());

/// Unset `PDO_UPDATE_CHECK` for the lifetime of the returned guard, excluding
/// any other test that also wants it. A test that expects the check on by
/// default holds it: the test process may inherit `PDO_UPDATE_CHECK=0` (a PDO
/// node session sets it), which would turn the check off.
#[must_use = "PDO_UPDATE_CHECK is restored as soon as the guard is dropped"]
pub fn lock_update_check_unset() -> EnvVarGuard {
    EnvVarGuard::acquire_value(
        &UPDATE_CHECK_LOCK,
        pdo_platform::domain::update_check::UPDATE_CHECK_ENV,
        None,
    )
}

static GITHUB_TOKEN_LOCK: Mutex<()> = Mutex::new(());

/// Set (`None`: unset) the operator's `PDO_GITHUB_TOKEN` for the lifetime of
/// the returned guard, excluding any other test that also wants it.
#[must_use = "the identifier is restored as soon as the guard is dropped"]
pub fn lock_github_token(value: Option<&str>) -> EnvVarGuard {
    EnvVarGuard::acquire_value(
        &GITHUB_TOKEN_LOCK,
        pdo_platform::adapters::github_releases::GITHUB_TOKEN_ENV,
        value,
    )
}

/// Set `PDO_GUARD_TIMEOUT_MS` for the lifetime of the returned guard, excluding
/// any other test that also wants it.
#[must_use = "the timeout override is restored as soon as the guard is dropped"]
pub fn lock_guard_timeout_ms(value: impl AsRef<str>) -> EnvVarGuard {
    EnvVarGuard::acquire(
        &GUARD_TIMEOUT_LOCK,
        pdo_trigger::adapters::env::GUARD_TIMEOUT_MS_OVERRIDE_ENV,
        value.as_ref(),
    )
}

/// The process-wide directory the catalogue tests install their **fake harness
/// binaries** in, with the harness probe `PATH` fixed to `<this dir>:<process PATH>`
/// — once per process, on first call.
///
/// Why one dir and why the process PATH appended: `PDO_HARNESS_PROBE_PATH` is read
/// by *every* session spawn in this test binary (the live session inherits the very
/// PATH the preflight resolved the harness on, ADR-0055), and `cargo test` runs all
/// the integration modules as threads of ONE process. A test that pointed the
/// variable at a bare tempdir of fakes — then dropped that tempdir — left every
/// later-spawned session (agents, script nodes, shells…) with a PATH holding
/// neither `bash`, `tmux` nor `pdo`: they died at once, and dozens of unrelated
/// tests failed whenever the catalogue tests ran in the same process. The fakes
/// still win (their dir comes first), the sessions still boot (the real tools come
/// after), and the dir outlives every test.
///
/// Also collapses the catalogue version TTL to a millisecond, so the
/// re-probe-on-version-change contract is provable without waiting a minute.
///
/// The real harnesses on the appended process `PATH` are still probed at daemon
/// boot. That is harmless since CORE-140: every probe child runs with a private
/// `TMPDIR` that the probe deletes, so Bun's `opencode` no longer leaves a ~4 MB
/// `.<hex>-00000000.so` in `/tmp` per test daemon.
pub fn fake_harness_bindir() -> std::path::PathBuf {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        ensure_pdo_on_path();
        let dir = std::env::temp_dir().join(format!("pdo-fake-harness-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("fake harness bindir is creatable");
        let process_path = std::env::var("PATH").unwrap_or_default();
        std::env::set_var(
            "PDO_HARNESS_PROBE_PATH",
            format!("{}:{process_path}", dir.display()),
        );
        std::env::set_var(
            pdo_harness::adapters::binary_probe::CATALOGUE_VERSION_TTL_MS_ENV,
            "1",
        );
        dir
    })
    .clone()
}

/// Prepend the directory holding the freshly built `pdo` binary to `PATH`, once
/// per process. Shared so per-file `Once`s can't read-modify-write `PATH`
/// concurrently.
pub fn ensure_pdo_on_path() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let bin = Path::new(env!("CARGO_BIN_EXE_pdo"));
        let dir = bin.parent().expect("pdo binary has a parent dir");
        let existing = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{}:{}", dir.display(), existing));
    });
}

/// The tmux adapter on `socket` — how a test inspects or drives the daemon's
/// sessions out of band, through the session context's own port.
pub fn tmux(socket: &str) -> Box<dyn pdo_session::application::ports::Tmux> {
    Box::new(pdo_session::adapters::tmux::TmuxCli::on_socket(socket))
}
