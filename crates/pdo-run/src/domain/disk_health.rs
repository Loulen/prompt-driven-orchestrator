//! The rules of the *Santé du disque* (CONTEXT.md): the level of a filesystem
//! from its use, the thresholds that set it, and the order the *Empreintes
//! disque* of the Runs are read in. Pure: the statvfs and the walk are the
//! adapter's (`adapters::disk_probe`).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How full a filesystem that holds Runs is. Ordered: `Ok < Warn < Critical`,
/// so the global level is the `max` of the filesystems'.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum DiskLevel {
    Ok,
    Warn,
    Critical,
}

impl DiskLevel {
    /// The level of a filesystem `used_pct` % full: `critical` from the
    /// critical threshold on, `warn` from the warn threshold on, `ok` below.
    pub fn of(used_pct: f64, thresholds: DiskThresholds) -> Self {
        if used_pct >= f64::from(thresholds.critical_pct) {
            Self::Critical
        } else if used_pct >= f64::from(thresholds.warn_pct) {
            Self::Warn
        } else {
            Self::Ok
        }
    }

    /// The worst of `levels`; `ok` when there is none.
    pub fn worst(levels: impl IntoIterator<Item = DiskLevel>) -> Self {
        levels.into_iter().max().unwrap_or(Self::Ok)
    }
}

/// The % of use from which a filesystem is `warn`, then `critical`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct DiskThresholds {
    pub warn_pct: u8,
    pub critical_pct: u8,
}

/// The thresholds when the daemon's environment names none: 80 % and 90 %.
pub const DEFAULT_WARN_PCT: u8 = 80;
pub const DEFAULT_CRITICAL_PCT: u8 = 90;

impl Default for DiskThresholds {
    fn default() -> Self {
        Self {
            warn_pct: DEFAULT_WARN_PCT,
            critical_pct: DEFAULT_CRITICAL_PCT,
        }
    }
}

impl DiskThresholds {
    /// The thresholds the raw values of the daemon's environment give, each
    /// `None` when unset (its default then). A value must be an integer in
    /// `1..=100`, and `warn < critical`; otherwise `Err` says why and the
    /// caller falls back to [`DiskThresholds::default`].
    pub fn parse(warn: Option<&str>, critical: Option<&str>) -> Result<Self, String> {
        let one = |raw: Option<&str>, default: u8, name: &str| -> Result<u8, String> {
            let Some(raw) = raw else {
                return Ok(default);
            };
            match raw.trim().parse::<u8>() {
                Ok(n) if (1..=100).contains(&n) => Ok(n),
                _ => Err(format!("{name} = {raw:?} is not an integer in 1..=100")),
            }
        };
        let warn_pct = one(warn, DEFAULT_WARN_PCT, "warn")?;
        let critical_pct = one(critical, DEFAULT_CRITICAL_PCT, "critical")?;
        if warn_pct >= critical_pct {
            return Err(format!(
                "warn ({warn_pct} %) must stay under critical ({critical_pct} %)"
            ));
        }
        Ok(Self {
            warn_pct,
            critical_pct,
        })
    }
}

/// The % of a filesystem in use, as `df` computes it: the blocks reserved to
/// root count as not available. `blocks`, `free` and `available` are
/// statvfs's `f_blocks`, `f_bfree` and `f_bavail`. Unrounded: the level
/// compares it, [`one_decimal`] is for display.
pub fn used_pct(blocks: u64, free: u64, available: u64) -> f64 {
    let used = blocks.saturating_sub(free);
    let denominator = used.saturating_add(available);
    if denominator == 0 {
        return 0.0;
    }
    used as f64 * 100.0 / denominator as f64
}

/// `pct` to one decimal, as the payload carries it.
pub fn one_decimal(pct: f64) -> f64 {
    (pct * 10.0).round() / 10.0
}

/// What a Run's worktrees weigh on the disk: in all, and the part of its
/// *Caches de build*.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Footprint {
    pub footprint_bytes: u64,
    pub build_cache_bytes: u64,
}

/// Sort `items` from the heaviest footprint to the lightest, a tie by run id
/// so the order is stable.
pub fn sort_heaviest_first<T>(items: &mut [T], key: impl Fn(&T) -> (u64, &str)) {
    items.sort_by(|a, b| {
        let (a_bytes, a_id) = key(a);
        let (b_bytes, b_id) = key(b);
        b_bytes.cmp(&a_bytes).then_with(|| a_id.cmp(b_id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULTS: DiskThresholds = DiskThresholds {
        warn_pct: 80,
        critical_pct: 90,
    };

    #[test]
    fn the_level_turns_at_each_threshold() {
        assert_eq!(DiskLevel::of(0.0, DEFAULTS), DiskLevel::Ok);
        assert_eq!(DiskLevel::of(79.9, DEFAULTS), DiskLevel::Ok);
        assert_eq!(DiskLevel::of(80.0, DEFAULTS), DiskLevel::Warn);
        assert_eq!(DiskLevel::of(89.9, DEFAULTS), DiskLevel::Warn);
        assert_eq!(DiskLevel::of(90.0, DEFAULTS), DiskLevel::Critical);
        assert_eq!(DiskLevel::of(100.0, DEFAULTS), DiskLevel::Critical);
    }

    #[test]
    fn the_global_level_is_the_worst_and_ok_without_filesystem() {
        assert_eq!(DiskLevel::worst([]), DiskLevel::Ok);
        assert_eq!(
            DiskLevel::worst([DiskLevel::Ok, DiskLevel::Critical, DiskLevel::Warn]),
            DiskLevel::Critical
        );
        assert_eq!(
            DiskLevel::worst([DiskLevel::Ok, DiskLevel::Warn]),
            DiskLevel::Warn
        );
    }

    #[test]
    fn the_level_is_snake_case_on_the_wire() {
        assert_eq!(
            serde_json::to_value(DiskLevel::Critical).unwrap(),
            serde_json::json!("critical")
        );
    }

    #[test]
    fn the_thresholds_default_to_80_and_90() {
        assert_eq!(DiskThresholds::parse(None, None), Ok(DEFAULTS));
        assert_eq!(DiskThresholds::default(), DEFAULTS);
    }

    #[test]
    fn the_thresholds_read_the_environment() {
        let t = DiskThresholds::parse(Some("1"), Some(" 2 ")).unwrap();
        assert_eq!((t.warn_pct, t.critical_pct), (1, 2));
        let t = DiskThresholds::parse(Some("70"), None).unwrap();
        assert_eq!((t.warn_pct, t.critical_pct), (70, 90));
        let t = DiskThresholds::parse(None, Some("100")).unwrap();
        assert_eq!((t.warn_pct, t.critical_pct), (80, 100));
    }

    #[test]
    fn invalid_thresholds_are_refused() {
        for (warn, critical) in [
            (Some("90"), Some("90")),
            (Some("95"), None),
            (Some("0"), None),
            (None, Some("101")),
            (Some("80.5"), None),
            (Some("eighty"), None),
            (Some("-1"), None),
            (Some(""), None),
        ] {
            assert!(
                DiskThresholds::parse(warn, critical).is_err(),
                "{warn:?} / {critical:?} should be refused"
            );
        }
    }

    #[test]
    fn used_pct_counts_reserved_blocks_as_not_available_like_df() {
        // 1000 blocks, 100 free of which 50 reserved to root: 900 used, 50
        // available → 900 / 950 = 94.7 %, what `df` prints (95 % rounded up).
        assert_eq!(one_decimal(used_pct(1000, 100, 50)), 94.7);
        assert_eq!(used_pct(1000, 1000, 1000), 0.0);
        assert_eq!(used_pct(1000, 0, 0), 100.0);
        assert_eq!(used_pct(0, 0, 0), 0.0);
    }

    #[test]
    fn the_level_compares_the_unrounded_use() {
        // 89.95 % shows as 90.0 but is not yet critical.
        let pct = used_pct(10_000, 1_005, 1_005);
        assert!(pct < 90.0, "{pct}");
        assert_eq!(DiskLevel::of(pct, DEFAULTS), DiskLevel::Warn);
        assert_eq!(one_decimal(pct), 90.0);
    }

    #[test]
    fn footprints_sort_heaviest_first_then_by_run_id() {
        let mut runs = vec![("b", 10_u64), ("a", 10), ("c", 30), ("d", 0)];
        sort_heaviest_first(&mut runs, |(id, bytes)| (*bytes, *id));
        let ids: Vec<&str> = runs.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, ["c", "a", "b", "d"]);
    }
}
