//! The Drain of `pdo runner` on its stop signal (ADR-0133): it announces it
//! to the daemon, takes no new launch, and stops once the daemon says it is
//! drained, or past its bound; and the sessions a previous process left,
//! stopped at its start.

use std::time::Duration;

use tracing::info;

use super::{inherited, RunnerModeOptions, RunnerSide};
use crate::domain::contract::{FromRunner, DRAIN_REVISION};

/// The Drain of a Runner on its stop signal (ADR-0133): from the signal on,
/// it takes no new launch; the daemon's [`ToRunner::Drained`] ends it.
#[derive(Default)]
pub(crate) struct Drain {
    draining: std::sync::atomic::AtomicBool,
    drained: tokio::sync::Notify,
}

impl Drain {
    /// Whether the Runner drains: it refuses every new launch.
    pub(crate) fn draining(&self) -> bool {
        self.draining.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(super) fn start(&self) {
        self.draining
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The daemon said it is drained: a Runner draining stops.
    pub(crate) fn drained(&self) {
        if self.draining() {
            self.drained.notify_one();
        }
    }
}

impl Drain {
    /// Until the daemon said it is drained.
    pub(super) async fn notified(&self) {
        self.drained.notified().await
    }
}

/// What the main loop is told next.
pub(super) enum Next {
    Frame(Option<Option<pdo_extension_api::RunnerFrame>>),
    Stop,
    Drained,
    Deadline,
}

/// `SIGTERM`, as a future; never on a platform without it.
pub(super) async fn stop_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            term.recv().await;
            return;
        }
    }
    std::future::pending::<()>().await
}

/// Until `deadline`, never without one.
pub(super) async fn sleep_until(deadline: Option<tokio::time::Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

/// The Instance of this process (ADR-0133): its pid and the instant it
/// started, so that no two starts of `pdo runner` on a machine say the same.
pub(super) fn new_instance() -> String {
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("{}-{started:x}", std::process::id())
}

/// Stop the sessions a previous process left on the root: how many, `None`
/// when one could not be (no proof of its loss then).
pub(super) async fn stop_inherited(options: &RunnerModeOptions) -> Option<u32> {
    let root = options.root.clone();
    let stopped = tokio::task::spawn_blocking(move || inherited::stop_inherited_sessions(&root))
        .await
        .ok()
        .flatten();
    match stopped {
        Some(n) => info!(
            "pdo runner `{}`: {n} session(s) a previous process left on its root stopped",
            options.name
        ),
        None => info!(
            "pdo runner `{}`: a session a previous process left could not be stopped: \
             it declares nothing",
            options.name
        ),
    }
    stopped
}

impl RunnerSide {
    /// Its stop signal came (ADR-0133): announce the Drain to the daemon and
    /// take no new launch. How long to wait for the daemon to drain it;
    /// `None` to stop at once (no link, or a daemon that drains nothing).
    pub(super) fn start_drain(&self) -> Option<Duration> {
        let linked = self.link.revision() >= DRAIN_REVISION;
        if !linked {
            info!(
                "pdo runner `{}`: stop signal, no daemon to drain it: stopping",
                self.options.name
            );
            return None;
        }
        self.drain.start();
        let turn_delay_ms = self.options.drain_turn_delay.as_millis() as u64;
        if !self.send(&FromRunner::Draining { turn_delay_ms }) {
            info!(
                "pdo runner `{}`: stop signal, the link is down: stopping",
                self.options.name
            );
            return None;
        }
        info!(
            "pdo runner `{}`: stop signal, draining (a node at work has {}s to end its turn)",
            self.options.name,
            self.options.drain_turn_delay.as_secs()
        );
        Some(self.options.drain_turn_delay + self.options.drain_grace)
    }
}

/// Whether `request` launches something new: what a Runner that drains
/// refuses (ADR-0133).
pub(super) fn refuses_while_draining(request: &crate::domain::contract::RunnerRequest) -> bool {
    matches!(
        request,
        crate::domain::contract::RunnerRequest::PrepareRun(_)
            | crate::domain::contract::RunnerRequest::LaunchNode(_)
            | crate::domain::contract::RunnerRequest::LaunchInfra(_)
            | crate::domain::contract::RunnerRequest::ResumeNode(_)
    )
}
