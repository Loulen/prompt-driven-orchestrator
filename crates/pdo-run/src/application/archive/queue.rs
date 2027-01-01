//! The file of the **Démontages** (CONTEXT.md, ADR draft « l'archivage répond
//! avant le démontage »): the archive answers once its Runs are `archived`,
//! their teardowns go on here, in the background, a few at a time.
//!
//! A Run is torn down once at a time (a second ask while it is being torn
//! down is dropped); the git part of the teardowns of one repository goes
//! one at a time, since two `git branch -D` of the same repository race for
//! its `packed-refs`. At boot, the daemon resumes the teardown of every Run
//! archived whose folder is still there ([`resume_teardowns`]).

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use futures_util::FutureExt;
use tokio::sync::{Notify, Semaphore};
use tracing::{error, info, warn};

use super::teardown::{needs_teardown, tear_down};
use crate::application::events::load_projected;
use crate::application::paths::run_dir_of_summary;
use crate::domain::run_summary::RunSummary;
use crate::domain::session_run::scope::Sessions;
use crate::domain::state::{RunState, RunStatus};
use crate::Runs;

/// How many Runs are torn down at the same time.
pub const MAX_CONCURRENT_TEARDOWNS: usize = 4;

/// The teardowns in flight, and what orders them.
pub struct Teardowns {
    slots: Arc<Semaphore>,
    /// The Runs being torn down, or waiting for a slot.
    in_flight: Mutex<HashSet<String>>,
    /// The Runs a person asked to retry the teardown of: its outcome is said
    /// even when it is the failure already said.
    retried: Mutex<HashSet<String>>,
    /// Woken each time a teardown ends.
    ended: Notify,
    /// One git teardown at a time, by repository.
    repositories: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
    /// Test seam: while armed, a teardown waits before it starts.
    gate_armed: AtomicBool,
    gate: Notify,
}

impl Default for Teardowns {
    fn default() -> Self {
        Self {
            slots: Arc::new(Semaphore::new(MAX_CONCURRENT_TEARDOWNS)),
            in_flight: Mutex::default(),
            retried: Mutex::default(),
            ended: Notify::new(),
            repositories: Mutex::default(),
            gate_armed: AtomicBool::new(false),
            gate: Notify::new(),
        }
    }
}

impl Teardowns {
    /// The lock of the git teardowns of `repo_root`.
    pub(super) fn repository(&self, repo_root: &Path) -> Arc<Mutex<()>> {
        let mut repositories = self.repositories.lock().unwrap_or_else(|e| e.into_inner());
        repositories
            .entry(repo_root.to_path_buf())
            .or_default()
            .clone()
    }

    fn claim(&self, run_id: &str) -> bool {
        let mut in_flight = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        in_flight.insert(run_id.to_string())
    }

    /// A person asked to retry the teardown of `run_id`.
    pub(super) fn mark_retried(&self, run_id: &str) {
        let mut retried = self.retried.lock().unwrap_or_else(|e| e.into_inner());
        retried.insert(run_id.to_string());
    }

    /// The teardown of `run_id` ended: `true` when a Retry asked meanwhile
    /// waits for one more, which keeps its place; else it leaves the flight.
    /// One step under the flight's lock: a Retry asked a moment later finds
    /// the Run out of flight and queues it.
    fn again_or_end(&self, run_id: &str) -> bool {
        let mut in_flight = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        let retried = self.retried.lock().unwrap_or_else(|e| e.into_inner());
        if retried.contains(run_id) {
            return true;
        }
        drop(retried);
        in_flight.remove(run_id);
        drop(in_flight);
        self.ended.notify_waiters();
        false
    }

    /// Whether a person asked to retry the teardown of `run_id`, since the
    /// last teardown of it that said its outcome.
    pub(super) fn take_retried(&self, run_id: &str) -> bool {
        let mut retried = self.retried.lock().unwrap_or_else(|e| e.into_inner());
        retried.remove(run_id)
    }

    fn end(&self, run_id: &str) {
        let mut in_flight = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        in_flight.remove(run_id);
        drop(in_flight);
        self.ended.notify_waiters();
    }

    fn holds(&self, run_id: Option<&str>) -> bool {
        let in_flight = self.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        match run_id {
            Some(id) => in_flight.contains(id),
            None => !in_flight.is_empty(),
        }
    }

    /// Wait until no teardown of `run_id` (`None`: of any Run) is in flight.
    pub async fn settled(&self, run_id: Option<&str>) {
        loop {
            let ended = self.ended.notified();
            if !self.holds(run_id) {
                return;
            }
            ended.await;
        }
    }

    async fn pass_gate(&self) {
        while self.gate_armed.load(Ordering::SeqCst) {
            let opened = self.gate.notified();
            if !self.gate_armed.load(Ordering::SeqCst) {
                break;
            }
            opened.await;
        }
    }
}

impl Runs {
    /// Queue the teardown of `run_state`, archived: it starts when a slot is
    /// free. Dropped when the Run is already being torn down.
    pub fn queue_teardown(self: &Arc<Self>, run_state: RunState) {
        let run_id = run_state.run_id.clone();
        if !self.teardowns.claim(&run_id) {
            info!("run {run_id}: its teardown is already in flight");
            return;
        }
        let state = self.clone();
        tokio::spawn(async move {
            let teardowns = &state.teardowns;
            teardowns.pass_gate().await;
            let slot = teardowns.slots.clone().acquire_owned().await;
            // A Retry asked while this teardown had already said how it
            // ended: once more, so that the Retry is answered too.
            loop {
                // Boxed: a debug build polls the daemon on a test's small stack.
                let outcome = std::panic::AssertUnwindSafe(Box::pin(tear_down(&state, &run_state)))
                    .catch_unwind()
                    .await;
                if outcome.is_err() {
                    error!("run {run_id}: its teardown panicked; resumed at the next boot");
                    teardowns.end(&run_id);
                    break;
                }
                if !teardowns.again_or_end(&run_id) {
                    break;
                }
            }
            drop(slot);
        });
    }

    /// Wait until the teardown of `run_id` (`None`: every teardown) is done.
    pub async fn teardowns_settled(&self, run_id: Option<&str>) {
        self.teardowns.settled(run_id).await;
    }

    /// Test seam: the teardowns queued from now wait before they start,
    /// until [`Self::release_teardown_gate`].
    pub fn arm_teardown_gate(&self) {
        self.teardowns.gate_armed.store(true, Ordering::SeqCst);
    }

    /// Test seam: let the waiting teardowns start.
    pub fn release_teardown_gate(&self) {
        self.teardowns.gate_armed.store(false, Ordering::SeqCst);
        self.teardowns.gate.notify_waiters();
    }
}

/// Whether the Run `summary` holds room on the daemon's disk: not archived,
/// or archived while its folders are still there (its teardown going on, or
/// incomplete). What the *Santé du disque* measures.
pub(crate) fn holds_disk(state: &Runs, summary: &RunSummary) -> bool {
    summary.status != RunStatus::Archived
        || needs_teardown(state, &run_dir_of_summary(state, summary), &summary.run_id)
        || state.runner().private_dir_left(&summary.run_id).is_some()
}

/// Queue the teardown of every Run archived whose folders are still on the
/// disk: a daemon stopped during a teardown, or an Archivage incomplet.
pub async fn resume_teardowns(state: &Arc<Runs>) {
    let summaries = match state.store().summaries(Sessions::Shown).await {
        Ok(summaries) => summaries,
        Err(e) => {
            warn!("the teardowns to resume could not be listed: {e:#}");
            return;
        }
    };
    for summary in summaries {
        if summary.status != RunStatus::Archived || !holds_disk(state, &summary) {
            continue;
        }
        let Ok((_, run_state)) = load_projected(state, &summary.run_id).await else {
            continue;
        };
        info!("run {}: its teardown resumes", summary.run_id);
        state.queue_teardown(run_state);
    }
}
