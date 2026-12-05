//! The *Santé du disque* (CONTEXT.md): the free space of each filesystem that
//! holds Runs, its level, and the *Empreinte disque* of each non-archived Run.
//! Read-only: it says what to purge or archive, it deletes nothing (ADR-0012).
//!
//! - [`measure`]: the footprints, measured in the background (every 5 min, and
//!   on request), never during a request.
//! - [`read`]: `GET /disk/health`, statvfs at each request over the last
//!   measurement; the full figures for an administrator, the level alone for
//!   anyone else. Per Runner too (CORE-397): the embedded one (the daemon's
//!   disk), then each provided Runner, from the report its heartbeat carries.

pub mod measure;
pub mod read;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::domain::disk_health::{DiskLevel, DiskThresholds};
use crate::domain::state::RunStatus;

/// `GET /disk/health`. An actor who may not update the instance settings (a
/// non-administrator) gets the reduced form: `level`, `thresholds` and
/// `measured_at`, no `filesystems`, no `runs` and no `runners`.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DiskHealth {
    /// The worst level of the filesystems of every Runner (the daemon's and
    /// each provided Runner's); `ok` with none.
    pub level: DiskLevel,
    pub thresholds: DiskThresholds,
    /// One per distinct filesystem that holds a root of Runs, read at each
    /// request. Absent in the reduced form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub filesystems: Option<Vec<DiskFilesystem>>,
    /// The footprint of each non-archived Run the actor may read, live ones
    /// included, heaviest first, as of `measured_at`. Absent in the reduced
    /// form; empty before the first measurement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runs: Option<Vec<RunFootprint>>,
    /// ISO instant of the last measurement of the footprints; `null` before
    /// the first.
    pub measured_at: Option<String>,
    /// The disk of every Runner: the embedded one first (the daemon's disk,
    /// the same figures as `filesystems` and `runs`), then each provided
    /// Runner this daemon reached, by name. Absent in the reduced form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub runners: Option<Vec<RunnerDiskHealth>>,
}

/// The *Santé du disque* of one Runner.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunnerDiskHealth {
    /// How people read the Runner; `embedded` for the daemon's own.
    pub runner: String,
    /// The embedded Runner: the daemon's disk.
    pub embedded: bool,
    /// Its provider declared it lost: its figures are the last it reported.
    pub lost: bool,
    /// The worst level of its filesystems; `ok` with none.
    pub level: DiskLevel,
    /// Its filesystems, on its own machine; empty before its first report.
    pub filesystems: Vec<DiskFilesystem>,
    /// The footprint of each of its Runs the actor may read, heaviest first.
    /// A provided Runner's is its whole clone of the Run.
    pub runs: Vec<RunFootprint>,
    /// ISO instant of its last measurement of the footprints; `null` before
    /// the first.
    pub measured_at: Option<String>,
    /// Seconds since its figures were read: `0` for the embedded Runner (at
    /// the request), since its last report for a provided one; `null` before
    /// its first report.
    pub age_secs: Option<u64>,
}

/// One filesystem that holds Runs.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DiskFilesystem {
    /// Its mount point.
    pub mount: String,
    pub total_bytes: u64,
    /// What a non-root process may still write.
    pub available_bytes: u64,
    /// As `df` computes it, to one decimal.
    pub used_pct: f64,
    pub level: DiskLevel,
}

/// The *Empreinte disque* of one Run.
#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct RunFootprint {
    pub run_id: String,
    pub pipeline_name: String,
    pub status: RunStatus,
    /// The repository its worktrees live under (`effective_repo_root`); `""`
    /// for a Run sans dépôt (CORE-383).
    pub effective_repo: String,
    /// Its worktree, sub-worktrees and secondary repositories, in bytes.
    pub footprint_bytes: u64,
    /// The part of `footprint_bytes` under a *Cache de build*.
    pub build_cache_bytes: u64,
}
