//! The disk of a Runner, as the *Santé du disque* (CONTEXT.md) reads it: the
//! use of a filesystem, the *Empreinte disque* of a Run, and the report a
//! provided Runner sends with its heartbeat ([`DiskReport`]). The levels and
//! their thresholds are the daemon's: a Runner reports raw figures. Pure: the
//! statvfs and the walk are the adapter's (`adapters::disk`).

use serde::{Deserialize, Serialize};

/// What a Run's worktrees weigh on the disk: in all, and the part of its
/// *Caches de build*.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Footprint {
    pub footprint_bytes: u64,
    pub build_cache_bytes: u64,
}

/// The % of a filesystem in use, as `df` computes it: the blocks reserved to
/// root count as not available. `blocks`, `free` and `available` are
/// statvfs's `f_blocks`, `f_bfree` and `f_bavail`. Unrounded: the level
/// compares it, the payload rounds it.
pub fn used_pct(blocks: u64, free: u64, available: u64) -> f64 {
    let used = blocks.saturating_sub(free);
    let denominator = used.saturating_add(available);
    if denominator == 0 {
        return 0.0;
    }
    used as f64 * 100.0 / denominator as f64
}

/// The *Santé du disque* of a provided Runner, sent with its heartbeat
/// (protocol 3): its filesystems, read at the beat, and the footprints of the
/// Runs it holds, from its last measurement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiskReport {
    /// The filesystem that holds the Runner's root of Runs.
    #[serde(default)]
    pub filesystems: Vec<FilesystemUsage>,
    /// One per Run cloned on the Runner (its whole clone).
    #[serde(default)]
    pub runs: Vec<RunDisk>,
    /// ISO instant of the last measurement of the footprints; `None` before
    /// the first.
    #[serde(default)]
    pub measured_at: Option<String>,
}

/// One filesystem, as a Runner reads it: whole bytes, so the % of use is
/// computed by the daemon ([`FilesystemUsage::used_pct`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilesystemUsage {
    /// Its mount point, on the Runner.
    pub mount: String,
    pub total_bytes: u64,
    /// What a non-root process may still write.
    pub available_bytes: u64,
    /// What is written (the blocks reserved to root are neither used nor
    /// available).
    pub used_bytes: u64,
}

impl FilesystemUsage {
    /// The % in use, as `df` computes it, unrounded.
    pub fn used_pct(&self) -> f64 {
        let denominator = self.used_bytes.saturating_add(self.available_bytes);
        if denominator == 0 {
            return 0.0;
        }
        self.used_bytes as f64 * 100.0 / denominator as f64
    }
}

/// The *Empreinte disque* of one Run on a Runner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunDisk {
    pub run_id: String,
    #[serde(flatten)]
    pub footprint: Footprint,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_pct_counts_reserved_blocks_as_not_available_like_df() {
        // 1000 blocks, 100 free of which 50 reserved to root: 900 used, 50
        // available → 900 / 950 = 94.7 %, what `df` prints (95 % rounded up).
        assert!((used_pct(1000, 100, 50) - 94.736).abs() < 0.001);
        assert_eq!(used_pct(1000, 1000, 1000), 0.0);
        assert_eq!(used_pct(1000, 0, 0), 100.0);
        assert_eq!(used_pct(0, 0, 0), 0.0);
    }

    #[test]
    fn a_report_round_trips_and_a_missing_part_is_empty() {
        let report = DiskReport {
            filesystems: vec![FilesystemUsage {
                mount: "/".into(),
                total_bytes: 100,
                available_bytes: 40,
                used_bytes: 60,
            }],
            runs: vec![RunDisk {
                run_id: "r".into(),
                footprint: Footprint {
                    footprint_bytes: 10,
                    build_cache_bytes: 4,
                },
            }],
            measured_at: Some("2026-12-04T12:00:00.000Z".into()),
        };
        assert_eq!(report.filesystems[0].used_pct(), 60.0);
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["runs"][0]["build_cache_bytes"], 4);
        assert_eq!(serde_json::from_value::<DiskReport>(json).unwrap(), report);
        let empty: DiskReport = serde_json::from_str("{}").unwrap();
        assert!(empty.filesystems.is_empty() && empty.runs.is_empty());
        assert_eq!(empty.measured_at, None);
    }
}
