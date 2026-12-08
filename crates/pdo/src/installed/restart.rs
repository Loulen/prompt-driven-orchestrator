//! Keeping an installed extension alive: the task that owns its process from
//! the start, brings it back when it crashes, with a delay that grows while it
//! keeps crashing, and gives up after too many crashes in a row.
//!
//! The entry shows each step (`restarting (2 of 5)`, then `failed`), the
//! extension's hooks answer their neutral answer meanwhile (`link.rs`), and its
//! routes answer « unavailable » (`Lookup::Down`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use super::channel::Process;
use super::supervisor::{ExtensionSupervisor, Launched, Target};
use super::view::ExtensionState;

/// How a crashing extension is brought back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartPolicy {
    /// The crash after which the daemon stops trying (the extension is then
    /// `failed` until someone restarts it).
    pub max_crashes: u32,
    /// The delay before the first restart; it doubles with each crash.
    pub base: Duration,
    /// The longest delay.
    pub cap: Duration,
    /// A process that ran this long before it crashed starts the count over:
    /// the crashes that count are the ones in a row.
    pub stable: Duration,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            max_crashes: 5,
            base: Duration::from_secs(1),
            cap: Duration::from_secs(30),
            stable: Duration::from_secs(60),
        }
    }
}

impl RestartPolicy {
    /// The default, with the base delay from `PDO_EXTENSION_RESTART_BASE_MS`
    /// when it is set (the knob of the test suite, which cannot wait seconds;
    /// the stable time follows it).
    pub fn from_env() -> Self {
        let mut policy = Self::default();
        if let Some(ms) = std::env::var("PDO_EXTENSION_RESTART_BASE_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
        {
            policy.base = Duration::from_millis(ms);
            policy.cap = Duration::from_millis(ms.saturating_mul(30));
            policy.stable = Duration::from_millis(ms.saturating_mul(60));
        }
        policy
    }

    /// The wait before the restart that follows crash number `crash` (1 for
    /// the first): the base delay doubled for each crash before it, up to the
    /// cap.
    pub fn delay(&self, crash: u32) -> Duration {
        let doublings = crash.saturating_sub(1).min(16);
        self.base.saturating_mul(1u32 << doublings).min(self.cap)
    }
}

/// A process the daemon started and watches.
pub(super) struct Running {
    pub(super) process: Process,
    pub(super) target: Target,
    pub(super) stop_rx: oneshot::Receiver<oneshot::Sender<()>>,
}

impl ExtensionSupervisor {
    /// The task that owns the process of extension `id` (generation
    /// `generation`): it waits for `running` to end and brings it back if it
    /// crashed. With `running` `None`, the extension did not start (`why`) and
    /// the first step is already a restart. It ends when the extension is
    /// stopped (a gesture), removed, replaced by a restart, or given up on.
    pub(super) async fn supervise(
        self: Arc<Self>,
        id: String,
        mut running: Option<Running>,
        mut why: String,
        generation: u64,
    ) {
        let policy = self.policy;
        let mut crashes = 0u32;
        let mut started = Instant::now();
        loop {
            if let Some(mut alive) = running.take() {
                why = tokio::select! {
                    status = alive.process.wait() => match status {
                        Ok(status) => format!("the process exited ({status})"),
                        Err(e) => format!("the process cannot be watched: {e}"),
                    },
                    done = &mut alive.stop_rx => {
                        alive.process.stop().await;
                        self.host.forget(&alive.target.secret);
                        let _ = std::fs::remove_file(&alive.target.socket);
                        if let Ok(done) = done {
                            let _ = done.send(());
                        }
                        return;
                    }
                };
                // Gone: nothing is asked of it, nothing reaches it.
                self.host.forget(&alive.target.secret);
                let _ = std::fs::remove_file(&alive.target.socket);
                self.hooks_down(&id);
                if started.elapsed() >= policy.stable {
                    crashes = 0;
                }
            }
            crashes += 1;
            tracing::error!(
                "installed extension `{id}` crashed ({crashes} of {}): {why}",
                policy.max_crashes
            );
            if crashes >= policy.max_crashes {
                self.give_up(&id, generation, why, crashes);
                return;
            }
            let delay = policy.delay(crashes);
            let (stop_tx, mut waiting) = oneshot::channel::<oneshot::Sender<()>>();
            if !self.restarting(&id, generation, &why, crashes, delay, stop_tx) {
                return;
            }
            tokio::select! {
                () = tokio::time::sleep(delay) => {}
                done = &mut waiting => {
                    if let Ok(done) = done {
                        let _ = done.send(());
                    }
                    return;
                }
            }
            match self.relaunch(&id, generation).await {
                Ok(Some(launched)) => {
                    let Launched {
                        process,
                        target,
                        handshake,
                    } = launched;
                    match self.activate(
                        &id,
                        &target,
                        &handshake,
                        process.pid(),
                        None,
                        Some(generation),
                    ) {
                        Some(stop_rx) => {
                            started = Instant::now();
                            running = Some(Running {
                                process,
                                target,
                                stop_rx,
                            });
                        }
                        None => {
                            let mut process = process;
                            process.stop().await;
                            self.host.forget(&target.secret);
                            let _ = std::fs::remove_file(&target.socket);
                            return;
                        }
                    }
                }
                // A gesture took the extension over meanwhile.
                Ok(None) => return,
                Err(refusal) => why = refusal.to_string(),
            }
        }
    }

    /// Start `id` again after a crash, from what was installed.
    async fn relaunch(
        &self,
        id: &str,
        generation: u64,
    ) -> Result<Option<Launched>, super::refusal::Refusal> {
        let record = self
            .entries()
            .iter()
            .find(|e| e.id == id && e.generation == generation)
            .and_then(|e| e.record.clone());
        let Some(record) = record else {
            return Ok(None);
        };
        self.bring_up(&record, Some(generation)).await
    }

    /// Show that `id` is waiting to start again, and hand the entry the way to
    /// interrupt the wait. `false` when the entry is gone or was taken over.
    fn restarting(
        &self,
        id: &str,
        generation: u64,
        why: &str,
        crash: u32,
        delay: Duration,
        stop: oneshot::Sender<oneshot::Sender<()>>,
    ) -> bool {
        {
            let mut entries = self.entries();
            let Some(entry) = entries
                .iter_mut()
                .find(|e| e.id == id && e.generation == generation)
            else {
                return false;
            };
            entry.state = ExtensionState::Restarting;
            entry.detail = Some(why.to_string());
            entry.target = None;
            entry.pid = None;
            entry.stop = Some(stop);
            entry.crashes = Some((crash, self.policy.max_crashes));
            entry.next_try_at = Some(Instant::now() + delay);
        }
        self.extensions.announce_changed();
        true
    }

    /// Too many crashes in a row: stop trying, say so.
    fn give_up(&self, id: &str, generation: u64, why: String, crashes: u32) {
        {
            let mut entries = self.entries();
            let Some(entry) = entries
                .iter_mut()
                .find(|e| e.id == id && e.generation == generation)
            else {
                return;
            };
            entry.state = ExtensionState::Failed;
            entry.detail = Some(why);
            entry.target = None;
            entry.pid = None;
            entry.stop = None;
            entry.crashes = Some((crashes, self.policy.max_crashes));
            entry.next_try_at = None;
        }
        self.hooks_down(id);
        self.extensions.announce_changed();
    }

    /// The process of `id` is not there: its hooks answer the neutral answer.
    pub(super) fn hooks_down(&self, id: &str) {
        if let Some(entry) = self.entries().iter().find(|e| e.id == id) {
            entry.hooks.down();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_delay_doubles_with_each_crash_up_to_the_cap() {
        let policy = RestartPolicy {
            max_crashes: 5,
            base: Duration::from_secs(1),
            cap: Duration::from_secs(5),
            stable: Duration::from_secs(60),
        };
        let delays: Vec<u64> = (1..=5).map(|n| policy.delay(n).as_secs()).collect();
        assert_eq!(delays, [1, 2, 4, 5, 5]);
        assert_eq!(policy.delay(1000).as_secs(), 5, "no overflow");
    }
}
