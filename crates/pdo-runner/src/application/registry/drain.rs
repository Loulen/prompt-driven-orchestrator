//! The Runners that drain (ADR-0133): no Run is placed on them, and their
//! provider hears of the Drain. A Drain its provider asked lasts until it
//! ends; a Drain on the Runner's stop signal, until a new process of it (a
//! new **Instance**) links, or until it is lost.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pdo_extension_api::{DrainCause, DrainReport, RunnerDrain, RunnerId};
use tracing::{debug, info, warn};

use super::RunnerRegistry;

/// How long the walks of the waiting Runs pause after an Affectation was
/// overruled because its Runner drains: a provider that names that Runner
/// again at each walk (and signals a place at each `forget`) is asked about
/// once a second, not in a tight loop.
pub const DRAIN_WALK_PAUSE: Duration = Duration::from_secs(1);

/// One Runner that drains.
#[derive(Debug, Default)]
pub(super) struct Draining {
    /// A Drain its provider asked is under way: no link lifts it.
    asked: bool,
    /// A Drain on its stop signal, with the Instance that drained (`None`:
    /// a Runner that says none, until it is lost).
    signal: Option<Option<String>>,
    /// The Runs whose Affectation to it was overruled: warned once each.
    warned: HashSet<String>,
    /// When an Affectation to it was last overruled.
    overruled_at: Option<Instant>,
}

impl Draining {
    fn over(&self) -> bool {
        !self.asked && self.signal.is_none()
    }
}

/// What is called once a Drain is lifted: the daemon asks the waiting Runs
/// again.
pub type DrainLifted = Arc<dyn Fn() + Send + Sync>;

impl RunnerRegistry {
    /// `runner` starts to drain: no Run is placed there any more, until
    /// [`Self::end_drain`] for a Drain its provider asked; on its stop
    /// signal, until a new Instance of it links, or it is lost. Marked
    /// before its Runs are listed, so none lands there in between.
    pub fn start_drain(&self, runner: &RunnerId, cause: DrainCause) {
        let instance = match cause {
            DrainCause::Signal => Some(
                self.provided_map()
                    .get(runner)
                    .cloned()
                    .and_then(|p| p.linked_instance()),
            ),
            _ => None,
        };
        let mut draining = self.draining_map();
        let entry = draining.entry(runner.clone()).or_default();
        match instance {
            Some(instance) => entry.signal = Some(instance),
            None => entry.asked = true,
        }
    }

    /// Tell `runner`'s provider it drains, with the Runs on it
    /// ([`pdo_extension_api::RunnerProvider::runner_draining`]).
    pub fn tell_draining(&self, runner: &RunnerId, drain: &RunnerDrain) {
        if let Some(provider) = &self.provider {
            let told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                provider.runner_draining(runner, drain)
            }));
            if told.is_err() {
                warn!("the Runner provider panicked hearing that `{runner}` drains");
            }
        }
    }

    /// The Drain of `runner` for `cause` is over: its provider told, the
    /// Runner too (one that drains on its stop signal stops). A Runner
    /// drained on its stop signal still takes nothing until a new Instance
    /// of it links.
    pub fn end_drain(&self, runner: &RunnerId, cause: DrainCause, report: &DrainReport) {
        {
            let mut draining = self.draining_map();
            if let Some(entry) = draining.get_mut(runner) {
                if cause != DrainCause::Signal {
                    entry.asked = false;
                }
                if entry.over() {
                    draining.remove(runner);
                }
            }
        }
        if let Some(provider) = &self.provider {
            let told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                provider.runner_drained(runner, report)
            }));
            if told.is_err() {
                warn!("the Runner provider panicked hearing that `{runner}` is drained");
            }
        }
        if let Some(provided) = self.provided_map().get(runner).cloned() {
            provided.tell_drained();
        }
    }

    /// Whether `runner` drains: no Run is placed there.
    pub fn is_draining(&self, runner: &RunnerId) -> bool {
        self.draining_map().contains_key(runner)
    }

    /// Whether `runner`, which its provider just named, still drains: a
    /// Drain on its stop signal is lifted when another Instance answers.
    pub(super) fn still_draining(&self, runner: &RunnerId) -> bool {
        self.is_draining(runner) && !self.lift_if_new_instance(runner)
    }

    /// Lift the Drain of `runner` on its stop signal if another process of
    /// it answers its link now (the link opened when none is: only for a
    /// Runner its provider names): its provider told, the waiting Runs asked
    /// again. Never while a Drain its provider asked is under way, nor for a
    /// Runner that says no Instance.
    pub fn lift_if_new_instance(&self, runner: &RunnerId) -> bool {
        let drained = match self.draining_map().get(runner) {
            Some(d) if !d.asked => match &d.signal {
                Some(Some(drained)) => drained.clone(),
                _ => return false,
            },
            _ => return false,
        };
        let Some(provided) = self.provided_map().get(runner).cloned() else {
            return false;
        };
        let Some(now) = provided.instance() else {
            return false;
        };
        if now == drained || !self.unmark_signal(runner, &drained) {
            return false;
        }
        info!(
            "Runner `{}` is back as a new process (Instance {now}, drained as {drained}): \
             its Drain on its stop signal is lifted, it takes Runs again",
            self.name_of(runner)
        );
        if let Some(provider) = &self.provider {
            let told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                provider.runner_drain_lifted(runner)
            }));
            if told.is_err() {
                warn!("the Runner provider panicked hearing its Drain of `{runner}` lifted");
            }
        }
        if let Some(hook) = self.drain_lifted_hook() {
            hook();
        }
        true
    }

    /// The Drain on the stop signal of the Instance `drained` is over, if it
    /// still is the one under way and no asked Drain came meanwhile.
    fn unmark_signal(&self, runner: &RunnerId, drained: &str) -> bool {
        let mut draining = self.draining_map();
        let Some(entry) = draining.get_mut(runner) else {
            return false;
        };
        if entry.asked || entry.signal.as_ref().and_then(|i| i.as_deref()) != Some(drained) {
            return false;
        }
        entry.signal = None;
        if entry.over() {
            draining.remove(runner);
        }
        true
    }

    fn drain_lifted_hook(&self) -> Option<DrainLifted> {
        self.drain_lifted
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Call `hook` each time a Drain is lifted (the daemon walks the waiting
    /// Runs again).
    pub fn on_drain_lifted(&self, hook: DrainLifted) {
        *self.drain_lifted.lock().unwrap_or_else(|e| e.into_inner()) = Some(hook);
    }

    /// The Affectation of `run_id` to `runner`, which drains, is overruled:
    /// the walks pause ([`DRAIN_WALK_PAUSE`]), and it is said once per Run
    /// and per Drain. Whether it was the first time.
    pub fn overrule_for_drain(&self, run_id: &str, runner: &RunnerId) -> bool {
        let first = match self.draining_map().get_mut(runner) {
            Some(entry) => {
                entry.overruled_at = Some(Instant::now());
                entry.warned.insert(run_id.to_string())
            }
            None => false,
        };
        if first {
            warn!("run {run_id}: Runner `{runner}` drains: the Run waits for another one");
        } else {
            debug!("run {run_id}: Runner `{runner}` still drains: the Run still waits");
        }
        first
    }

    /// How long the walks of the waiting Runs still pause after an
    /// Affectation overruled for a Drain; `None` once they may go.
    pub fn drain_walk_pause(&self) -> Option<Duration> {
        self.draining_map()
            .values()
            .filter_map(|d| d.overruled_at)
            .filter_map(|at| DRAIN_WALK_PAUSE.checked_sub(at.elapsed()))
            .filter(|left| !left.is_zero())
            .max()
    }

    /// A walk of the waiting Runs is put off to the end of a Drain's pause:
    /// `true` for the caller that schedules it, `false` when one already is.
    pub fn put_off_walk(&self) -> bool {
        !self.walk_put_off.swap(true, Ordering::SeqCst)
    }

    /// The walk put off goes now: the next pause puts off another one.
    pub fn walk_goes(&self) {
        self.walk_put_off.store(false, Ordering::SeqCst);
    }

    pub(super) fn draining_map(&self) -> std::sync::MutexGuard<'_, HashMap<RunnerId, Draining>> {
        self.draining.lock().unwrap_or_else(|e| e.into_inner())
    }
}
