//! What keeps the *Ménage de fin de Run* (ADR-0136) off a Run launched again:
//! a tidy decided on what a Run was at one [`Moment`] stops nothing of it once
//! it launched something since, and a launch that comes while the tidy stops
//! the Run waits until it did. Each side of the link has its own gate: the
//! daemon decides on the log of the Run, `pdo runner` on the list it was told.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

/// When a tidy was decided, against the launches of its Run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(u64);

/// The launches and the tidies of the Runs, kept apart.
#[derive(Default)]
pub struct LaunchGate(Arc<Gate>);

#[derive(Default)]
struct Gate {
    runs: Mutex<Runs>,
    stopped: Condvar,
}

#[derive(Default)]
struct Runs {
    /// How many moments were given.
    moments: u64,
    /// For each Run, the last moment given before its last launch.
    launched: HashMap<String, u64>,
    /// How many tidies are stopping each Run.
    stopping: HashMap<String, usize>,
}

impl Gate {
    fn runs(&self) -> MutexGuard<'_, Runs> {
        self.runs.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// A Run being stopped: its launches wait until this is dropped.
#[must_use = "the launches of the Run wait only while it is held"]
pub struct Stopping {
    gate: Arc<Gate>,
    run_id: String,
}

impl LaunchGate {
    /// Now: to take before reading what a tidy is decided on.
    pub fn moment(&self) -> Moment {
        let mut runs = self.0.runs();
        runs.moments += 1;
        Moment(runs.moments)
    }

    /// `run_id` launches something: no tidy decided before stops it. To call
    /// as the launch arrives, then [`Self::wait`] before it creates anything.
    pub fn launching(&self, run_id: &str) {
        let mut runs = self.0.runs();
        let moment = runs.moments;
        runs.launched.insert(run_id.to_string(), moment);
    }

    /// Block until no tidy is stopping `run_id`.
    pub fn wait(&self, run_id: &str) {
        let mut runs = self.0.runs();
        while runs.stopping.contains_key(run_id) {
            runs = self.0.stopped.wait(runs).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Whether `run_id` launched something since `moment`.
    pub fn launched_since(&self, run_id: &str, moment: Moment) -> bool {
        self.0.runs().launched_since(run_id, moment)
    }

    /// Stop `run_id`, as decided at `since`: `None` when it launched something
    /// since. Never blocks.
    pub fn stop_unless_launched(&self, run_id: &str, since: Moment) -> Option<Stopping> {
        let mut runs = self.0.runs();
        if runs.launched_since(run_id, since) {
            return None;
        }
        Some(self.stopping(&mut runs, run_id))
    }

    /// Stop `run_id` whatever it launched: it is archived or forgotten.
    pub fn stop(&self, run_id: &str) -> Stopping {
        self.stopping(&mut self.0.runs(), run_id)
    }

    fn stopping(&self, runs: &mut Runs, run_id: &str) -> Stopping {
        // Older than this tidy: nothing left to protect.
        runs.launched.remove(run_id);
        *runs.stopping.entry(run_id.to_string()).or_default() += 1;
        Stopping {
            gate: self.0.clone(),
            run_id: run_id.to_string(),
        }
    }
}

impl Runs {
    fn launched_since(&self, run_id: &str, moment: Moment) -> bool {
        self.launched.get(run_id).is_some_and(|&at| at >= moment.0)
    }
}

impl Drop for Stopping {
    fn drop(&mut self) {
        let mut runs = self.gate.runs();
        if let Some(tidies) = runs.stopping.get_mut(&self.run_id) {
            *tidies -= 1;
            if *tidies == 0 {
                runs.stopping.remove(&self.run_id);
            }
        }
        drop(runs);
        self.gate.stopped.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_tidy_stops_a_run_launched_before_it_was_decided_never_one_launched_since() {
        let gate = LaunchGate::default();
        gate.launching("before");
        let decided = gate.moment();
        gate.launching("since");
        assert!(gate.stop_unless_launched("before", decided).is_some());
        assert!(gate.stop_unless_launched("never", decided).is_some());
        assert!(gate.stop_unless_launched("since", decided).is_none());

        let later = gate.moment();
        assert!(gate.stop_unless_launched("since", later).is_some());
        gate.launching("since");
        drop(gate.stop("since"));
    }

    #[test]
    fn a_launch_waits_until_every_tidy_of_its_run_stopped_it_and_for_no_other_run() {
        let gate = Arc::new(LaunchGate::default());
        let (first, second) = (gate.stop("r"), gate.stop("r"));
        gate.wait("another");
        let (launched, launch) = mpsc::channel();
        let waiting = gate.clone();
        std::thread::spawn(move || {
            waiting.launching("r");
            waiting.wait("r");
            launched.send(()).unwrap();
        });
        drop(first);
        let early = launch.recv_timeout(Duration::from_millis(200));
        assert!(early.is_err(), "one tidy still stops the Run");
        drop(second);
        launch.recv_timeout(Duration::from_secs(10)).unwrap();
    }
}
