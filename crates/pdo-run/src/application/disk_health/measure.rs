//! The background measurement of the *Empreintes disque*: one walk of every
//! non-archived Run's directory, kept until the next. The daemon's loop runs
//! it every [`DISK_MEASURE_INTERVAL`] and when asked
//! ([`Runs::request_disk_measure`], after a purge). A request never walks.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use std::time::Duration;

use tracing::{info, warn};

use crate::domain::disk_health::Footprint;
use crate::domain::session_run::scope::Sessions;
use crate::Runs;
use pdo_runner::adapters::disk::walk_footprint;

/// How often the daemon measures the footprints.
pub const DISK_MEASURE_INTERVAL: Duration = Duration::from_secs(300);

/// The last measurement: when, and each Run's footprint by id.
#[derive(Debug, Clone, Default)]
pub struct FootprintSnapshot {
    pub measured_at: String,
    pub by_run: HashMap<String, Footprint>,
}

/// The state the measurement shares with the reads.
#[derive(Default)]
pub struct DiskMeasures {
    snapshot: RwLock<Option<FootprintSnapshot>>,
    wake: tokio::sync::Notify,
    busy: AtomicBool,
}

/// Clears the `busy` mark when the measurement ends, a panic included.
struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl Runs {
    /// Measure the footprint of every non-archived Run, live ones included,
    /// and keep it for the reads. Never overlaps itself: `false` when a
    /// measurement is already running (this one is skipped).
    pub async fn measure_disk_footprints(&self) -> bool {
        if self
            .disk
            .busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }
        let _busy = Busy(&self.disk.busy);
        let summaries = match self.store.summaries(Sessions::Shown).await {
            Ok(summaries) => summaries,
            Err(e) => {
                warn!("disk measure: cannot list the Runs: {e}");
                return true;
            }
        };
        let dirs: Vec<(String, PathBuf, PathBuf)> = summaries
            .iter()
            .filter(|s| crate::application::archive::queue::holds_disk(self, s))
            // CORE-383: wherever the Racine des Runs put its folder.
            .map(|s| {
                (
                    s.run_id.clone(),
                    crate::application::paths::run_dir_of_summary(self, s),
                    mirror_of_summary(self, s),
                )
            })
            .collect();
        let started = std::time::Instant::now();
        let walked = tokio::task::spawn_blocking(move || {
            dirs.into_iter()
                .map(|(id, dir, mirror)| (id, run_footprint(&dir, &mirror)))
                .collect::<HashMap<_, _>>()
        })
        .await;
        let by_run = match walked {
            Ok(by_run) => by_run,
            Err(e) => {
                warn!("disk measure: the walk failed: {e}");
                return true;
            }
        };
        info!(
            "disk measure: {} run(s) walked in {} ms",
            by_run.len(),
            started.elapsed().as_millis()
        );
        let snapshot = FootprintSnapshot {
            measured_at: pdo_kernel::clock::now_iso(),
            by_run,
        };
        *self
            .disk
            .snapshot
            .write()
            .unwrap_or_else(|e| e.into_inner()) = Some(snapshot);
        true
    }

    /// Ask the background loop for a measurement now (after a purge), rather
    /// than at its next tick.
    pub fn request_disk_measure(&self) {
        self.disk.wake.notify_one();
    }

    /// Resolves when [`Runs::request_disk_measure`] was called (the loop's
    /// early wake).
    pub async fn disk_measure_requested(&self) {
        self.disk.wake.notified().await;
    }

    /// The last measurement, `None` before the first.
    pub fn disk_snapshot(&self) -> Option<FootprintSnapshot> {
        self.disk
            .snapshot
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Where the Miroir des transcripts of the Run `summary` is: in its default
/// folder of its repository, outside its run dir under a Racine des Runs.
fn mirror_of_summary(state: &Runs, summary: &crate::domain::run_summary::RunSummary) -> PathBuf {
    let repo_root = if summary.no_repo {
        crate::application::paths::run_dir_of_summary(state, summary)
    } else {
        crate::application::paths::effective_repo_of(state, summary.target_repo.as_deref())
    };
    crate::application::paths::mirror_dir(&repo_root, &summary.run_id)
}

/// The footprint of a Run: its run dir, and its mirror when it is outside it.
fn run_footprint(run_dir: &Path, mirror: &Path) -> Footprint {
    let mut footprint = walk_footprint(run_dir).unwrap_or_default();
    if !mirror.starts_with(run_dir) {
        if let Some(apart) = walk_footprint(mirror) {
            footprint.footprint_bytes += apart.footprint_bytes;
            footprint.build_cache_bytes += apart.build_cache_bytes;
        }
    }
    footprint
}
