//! The daemon's background work: the periodic loops (the reaper, the stale
//! detection, the watch of the harness dialogs, the Triggers' heartbeat, the relay of a Run's pipeline edits,
//! the end of the sessions announced to the extensions, the telemetry's
//! recording of the Runs, the measure of the Runs' footprints on the disk),
//! each panic-isolated, and the detached boot tasks (the price refresh, the
//! version check, the harness catalogues' warm-up).

use std::sync::Arc;
use std::time::Duration;

use pdo_pipeline::adapters::watcher::RunPipelineModified;
use pdo_run::application::disk_health::measure::DISK_MEASURE_INTERVAL;
use pdo_run::application::harness_dialog::{watch_dialogs, DIALOG_TICK};
use pdo_run::application::pipeline_modified::relay_pipeline_modifications;
use pdo_run::application::stale::detector::STALE_TICK_INTERVAL_SECS;
use pdo_run::application::stale::sweep::run_stale_detection_supervised;
use pdo_run::application::supervision::run_isolated;
use pdo_run::Runs;
use pdo_session::Session;
use tokio::task::JoinHandle;
use tokio::time;
use tracing::warn;

use super::config::DaemonConfig;

/// How often the live sessions are counted for the telemetry.
const TELEMETRY_SESSIONS_PERIOD: Duration = Duration::from_secs(10);

/// The loops of one daemon, kept alive as long as it serves.
pub(super) struct Loops {
    _reaper: Option<JoinHandle<()>>,
    _stale: Option<JoinHandle<()>>,
    _dialogs: JoinHandle<()>,
    _disk: Option<JoinHandle<()>>,
    _trigger: Option<JoinHandle<()>>,
    _run_modified: Option<JoinHandle<()>>,
    _sessions: JoinHandle<()>,
    _hosted: JoinHandle<()>,
    _support: JoinHandle<()>,
    _telemetry: Vec<JoinHandle<()>>,
}

impl Loops {
    /// A nested daemon runs none of the cleanup loops (the reaper, the stale
    /// detection), nor the disk measure, nor the Triggers' heartbeat; it runs
    /// the observations (the harness dialogs, the end of the sessions, the
    /// Sessions hébergées, the Agents de support's idle watch).
    pub(super) fn start(
        run: &Arc<Runs>,
        session: &Arc<Session>,
        triggers: &Arc<pdo_trigger::Triggers>,
        config: &DaemonConfig,
    ) -> Self {
        let nested = config.nested_daemon;
        Self {
            _reaper: (!nested).then(|| reaper(session.clone())),
            _stale: (!nested).then(|| stale_detection(run.clone())),
            // CORE-400: the harness dialogs of the starting nodes. An
            // observation, not a cleanup: it only reads the Attempts this
            // daemon launched, so a nested daemon runs it too (CORE-406).
            _dialogs: dialog_watch(run.clone()),
            _disk: (!nested).then(|| disk_measure(run.clone())),
            // The Triggers' heartbeat (#927): fires due Triggers on a ~30s tick.
            _trigger: (!nested && config.run_trigger_scheduler_loop)
                .then(|| pdo_trigger::adapters::heartbeat::spawn(triggers.clone())),
            _run_modified: None,
            // CORE-61: no cleanup, only the end of the sessions observed and
            // announced, so a nested daemon runs it too.
            _sessions: tokio::spawn(
                session
                    .ledger()
                    .clone()
                    .watch(pdo_session::application::session_ledger::RECONCILE_INTERVAL),
            ),
            // ADR-0092: a Session hébergée whose process exited ends. An
            // observation, not a cleanup: a nested daemon runs it too.
            _hosted: tokio::spawn(
                session
                    .hosted()
                    .clone()
                    .watch(pdo_session::application::session_ledger::RECONCILE_INTERVAL),
            ),
            // The Agents de support's idle watch: « Still there? », then the
            // close, or set aside on a Runner. A nested daemon holds its own agents: it runs it too.
            _support: {
                let session = session.clone();
                tokio::spawn(async move {
                    let former = session.clone();
                    let closed =
                        tokio::task::spawn_blocking(move || former.support().close_former());
                    if let Err(e) = closed.await {
                        tracing::warn!("the support agents of an earlier version: {e}");
                    }
                    session
                        .support()
                        .watch_idle(pdo_session::application::support::IDLE_WATCH_INTERVAL)
                        .await
                })
            },
            _telemetry: Vec::new(),
        }
    }

    /// Measure the Runs off the bus and count the live sessions, for the
    /// telemetry export (ADR-0090). Both are idle while the export is off.
    pub(super) fn record_telemetry(
        mut self,
        telemetry: &Arc<pdo_telemetry::Telemetry>,
        runs: pdo_telemetry::application::runs::RunRecorder,
        events: tokio::sync::broadcast::Receiver<serde_json::Value>,
    ) -> Self {
        self._telemetry = vec![
            tokio::spawn(runs.consume(events)),
            tokio::spawn(telemetry.clone().count_sessions(TELEMETRY_SESSIONS_PERIOD)),
        ];
        self
    }

    /// Process the run-scoped pipeline modifications the watcher reports.
    pub(super) fn relay_pipeline_modifications(
        mut self,
        run: &Arc<Runs>,
        modified: tokio::sync::mpsc::UnboundedReceiver<RunPipelineModified>,
    ) -> Self {
        let run = run.clone();
        self._run_modified = Some(tokio::spawn(async move {
            relay_pipeline_modifications(run, modified).await;
        }));
        self
    }
}

/// The orphan sweep, every reaper interval.
fn reaper(session: Arc<Session>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let interval = pdo_session::adapters::env::reaper_interval();
        let mut tick = time::interval(interval);
        loop {
            tick.tick().await;
            // The sweep resolves its TTLs at every pass, not once at boot: a
            // `PUT /settings` must take effect on the next sweep without a
            // restart (ADR-0015, `stored → env → default`).
            // Panic-isolated: a panic in one tick must not silently kill the
            // loop and leave sessions un-reaped for the daemon's life.
            let session = session.clone();
            run_isolated("reaper", async move {
                if let Err(e) = session.sweep().run().await {
                    warn!("Reaper sweep failed: {e}");
                }
            })
            .await;
        }
    })
}

/// The stale detection (dead sessions + idle agents).
fn stale_detection(run: Arc<Runs>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = time::interval(Duration::from_secs(STALE_TICK_INTERVAL_SECS));
        loop {
            tick.tick().await;
            run_stale_detection_supervised(&run).await;
        }
    })
}

/// The watch of the harness dialogs (CORE-400), every few seconds: a node
/// blocked on one shows « Awaiting you » within seconds.
fn dialog_watch(run: Arc<Runs>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = time::interval(DIALOG_TICK);
        // A slow pass (a provided Runner's relay) is not followed by a burst.
        tick.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let run = run.clone();
            run_isolated("harness dialog watch", async move {
                watch_dialogs(&run).await;
            })
            .await;
        }
    })
}

/// The measure of the Runs' footprints on the disk (the Santé du disque):
/// at boot, every [`DISK_MEASURE_INTERVAL`], and when asked (after a purge).
/// The walk is blocking and long on a big tree: it runs off the async
/// workers, never overlaps itself, and a panic is isolated.
fn disk_measure(run: Arc<Runs>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = time::interval(DISK_MEASURE_INTERVAL);
        tick.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = run.disk_measure_requested() => {}
            }
            let run = run.clone();
            run_isolated("disk measure", async move {
                run.measure_disk_footprints().await;
            })
            .await;
        }
    })
}

/// The boot tasks that must stay DETACHED and be posted AFTER
/// `tokio::spawn(axum::serve(...))`, never `.await`ed before the router: a
/// `.await` here delays the first `accept()` behind a DNS timeout, and
/// `tests/smoke.sh` polls `/runs` for 30 s so it would go green while masking
/// exactly that.
pub(super) fn start_detached(
    stats: &Arc<pdo_stats::Stats>,
    platform: &Arc<pdo_platform::Platform>,
    settings: &Arc<pdo_settings::Settings>,
    run_update_check_loop: bool,
) {
    let stats = stats.clone();
    tokio::spawn(async move {
        run_isolated("price refresh", async move {
            stats.refresh_prices().execute().await;
        })
        .await;
    });

    // Version check (#697): load the on-disk cache so `GET /update` answers from
    // it immediately, then boot check + 6 h loop — detached, like the price
    // refresh, so a slow GitHub never delays the first `accept()`.
    platform.start_update_checks(run_update_check_loop);

    // Warm the harness-catalogue cache at boot, detached for the same reason as
    // the price refresh: probing every harness's `--help`/`--version` must not
    // delay the first `accept()`.
    let settings = settings.clone();
    tokio::spawn(async move {
        run_isolated("harness catalogue probe", async move {
            settings.warm_harness_catalogues().await;
        })
        .await;
    });
}
