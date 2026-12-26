//! The price table in force for ONE cost read: three tiers merged **by family
//! key** — manual (`~/.pdo/prices/models.yaml`, written by the human alone) →
//! fetched (`~/.pdo/prices/fetched.json`, written by the daemon alone) →
//! embedded (`builtin::PRICES`, the compiled floor). See ADR-0034 and ADR-0022's #427
//! amendment.
//!
//! This module never reads `$HOME`: a root goes in, path-math + `std::fs` come
//! out. A global `$HOME` read costs a crate-wide test lock (see
//! `library_store.rs:967`).
//!
//! ## What is load-bearing here
//! - **Merge by key, never replacement.** A key present in a tier wins; a key
//!   absent keeps whatever the next tier says. Under global replacement,
//!   forgetting `claude-opus-4-8` would erase 79 941 of ~116 200 transcript
//!   lines — a wrong-price bug converted into a total blackout — and would
//!   freeze the table against future releases.
//! - **The embedded tier is a FLOOR, not a seed.** `claude-opus-4-0`,
//!   `claude-sonnet-4-0` and `claude-3-5-haiku` are absent from every remote
//!   source examined, so the `const` is their ONLY pricer. The floor ALSO carries
//!   the current generation, so a never-synced offline instance prices its
//!   default model instead of reading `~$0.0000 †`; models.dev does carry those,
//!   so a sync overrides them by key. "Seed" in ADR-0034 means materialising the
//!   `const` onto a disk file; adding `const` rows is not that.
//! - **De-dating is asymmetric on purpose.** A dated key in the *manual* file is
//!   REFUSED (stripping would silently collapse two rows the author wanted
//!   distinct, and the refusal teaches); a dated id from the *source* is
//!   DE-DATED (refusing would throw away `claude-haiku-4-5`, which is the form
//!   transcripts actually write).
//! - **Absent is silent; present-but-rejected is said once.** A missing file is
//!   the normal state of every instance. A rejected row goes inert, its key
//!   falls through to the next tier, and [`PriceTable::diagnostic`] names it —
//!   once per distinct fingerprint in the log, and always in `GET /settings`.
//!
//! The tiers are read from disk by `adapters::price_files` ([`PriceTable::load`]);
//! the sync that writes the fetched tier (the single egress) lives with the
//! settings of the instance, strictly OUTSIDE the read path.

mod builtin;
pub mod parse;

use std::collections::BTreeMap;
use std::hash::Hasher;
use std::path::PathBuf;
use std::sync::Mutex;
use tracing::warn;
use ts_rs::TS;

use builtin::{PRICES, SYNTHETIC};

/// Drop a trailing 8-digit date segment so a dated id resolves to its family
/// key: `claude-sonnet-4-5-20250929` → `claude-sonnet-4-5`. A version-only id is
/// returned unchanged. Moved here from `run_cost.rs` — the fetch normaliser uses
/// it too.
pub fn strip_date_suffix(model: &str) -> &str {
    if let Some((head, tail)) = model.rsplit_once('-') {
        if tail.len() == 8 && tail.bytes().all(|b| b.is_ascii_digit()) {
            return head;
        }
    }
    model
}

/// Per-MTok `(input, output)` list price. `PartialEq` and not `Eq` — these are
/// `f64` (same reason as `CostStat`).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Price {
    pub input: f64,
    pub output: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "lowercase")]
pub enum PriceTier {
    Manual,
    Fetched,
    Embedded,
}

/// A refused row and why — the material of BOTH the `warn!` and the
/// `GET /settings` `reason`, so the two can never drift.
#[derive(Debug, Clone, PartialEq)]
pub struct RejectedRow {
    pub key: String,
    pub why: String,
}

/// Where a fetched document came from and when. `None` for the manual tier: the
/// human's file carries no provenance, by design (PDO never writes it).
#[derive(Debug, Clone, PartialEq)]
pub struct Provenance {
    pub source: String,
    pub fetched_at: String,
}

/// One parsed on-disk tier. An unparseable document yields `unparseable:
/// Some(err)` and NO rows — never an `Err`: a bad price file must not be able to
/// fail a cost read.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ParsedTier {
    pub rows: BTreeMap<String, Price>,
    pub rejected: Vec<RejectedRow>,
    pub unparseable: Option<String>,
    pub provenance: Option<Provenance>,
}

impl ParsedTier {
    #[cfg(test)]
    pub(crate) fn of(rows: &[(&str, f64, f64)]) -> Self {
        Self {
            rows: rows
                .iter()
                .map(|(k, i, o)| {
                    (
                        (*k).to_string(),
                        Price {
                            input: *i,
                            output: *o,
                        },
                    )
                })
                .collect(),
            ..Default::default()
        }
    }
}

/// The table resolved for one read, plus the fingerprint saying WHICH table it
/// is. That fingerprint is why this is not a bare map: it is a component of
/// `run_cost`'s memo key, without which a sync would stay invisible on
/// `/stats/cost` until the daemon restarted.
#[derive(Debug, Clone, PartialEq)]
pub struct PriceTable {
    pub(crate) resolved: BTreeMap<String, (Price, PriceTier)>,
    pub(crate) manual: ParsedTier,
    pub(crate) fetched: ParsedTier,
    pub(crate) manual_keys: Vec<String>,
    pub(crate) fingerprint: u64,
    /// Set by [`Self::load`] only, so `diagnostic()` can name the real file.
    /// `None` for a table built by the pure [`Self::resolve`].
    pub(crate) manual_path: Option<PathBuf>,
    pub(crate) fetched_path: Option<PathBuf>,
}

impl Default for PriceTable {
    fn default() -> Self {
        Self::builtin()
    }
}

impl PriceTable {
    /// The floor alone. Pure, no IO, no `$HOME`. `fingerprint() == 0`.
    pub fn builtin() -> Self {
        Self::resolve(ParsedTier::default(), ParsedTier::default(), 0)
    }

    /// PURE, TOTAL resolver — tiers injected, zero IO. ONE resolver shared by
    /// the cost computation and by the `GET /settings` view, so what the UI
    /// shows can never drift from what actually prices.
    pub fn resolve(manual: ParsedTier, fetched: ParsedTier, fingerprint: u64) -> Self {
        let mut resolved: BTreeMap<String, (Price, PriceTier)> = BTreeMap::new();
        // Lowest precedence first, so a higher tier simply overwrites.
        for (k, i, o) in PRICES {
            resolved.insert(
                (*k).to_string(),
                (
                    Price {
                        input: *i,
                        output: *o,
                    },
                    PriceTier::Embedded,
                ),
            );
        }
        for (k, p) in &fetched.rows {
            resolved.insert(k.clone(), (*p, PriceTier::Fetched));
        }
        for (k, p) in &manual.rows {
            resolved.insert(k.clone(), (*p, PriceTier::Manual));
        }
        let manual_keys = manual.rows.keys().cloned().collect();
        Self {
            resolved,
            manual,
            fetched,
            manual_keys,
            fingerprint,
            manual_path: None,
            fetched_path: None,
        }
    }

    /// Per-MTok price, or `None` for a model unknown to all THREE tiers (the
    /// caller then flips `partial` and the line contributes $0).
    ///
    /// `<synthetic>` is priced $0 **above every table** — ORDER IS LOAD-BEARING.
    /// Moving the lookup first would let a price file turn the sentinel into a
    /// real cost, and would break the `Some((0,0))` / `None` distinction that
    /// keeps `partial` honest.
    pub fn price_for(&self, model: &str) -> Option<Price> {
        if model == SYNTHETIC {
            return Some(Price {
                input: 0.0,
                output: 0.0,
            });
        }
        self.resolved.get(strip_date_suffix(model)).map(|(p, _)| *p)
    }

    /// Which tier decides a family key, or `None` if no tier knows it. For the
    /// view and for the sync report.
    pub fn tier_of(&self, key: &str) -> Option<PriceTier> {
        self.resolved.get(key).map(|(_, t)| *t)
    }

    /// The resolved table, in `BTreeMap` order. The SAME map `price_for` reads,
    /// so the `GET /settings` view can never enumerate a set the pricer would
    /// price otherwise. Exposes neither the container nor the internal
    /// `(Price, PriceTier)` tuple, so the wire JSON stays assembled in axum.
    pub fn resolved_entries(&self) -> impl Iterator<Item = (&str, Price, PriceTier)> + '_ {
        self.resolved.iter().map(|(k, (p, t))| (k.as_str(), *p, *t))
    }

    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    /// The keys the manual tier actually decided — the `GET /settings` signal
    /// that a hand edit is shadowing a sync.
    pub fn manual_keys(&self) -> &[String] {
        &self.manual_keys
    }

    /// Rows accepted from `fetched.json` (0 when the file is absent or inert).
    pub fn fetched_rows(&self) -> usize {
        self.fetched.rows.len()
    }

    /// The fetched tier's rows, for the sync's added/updated/unchanged diff.
    pub fn fetched_prices(&self) -> &BTreeMap<String, Price> {
        &self.fetched.rows
    }

    /// Vintage of the fetched tier: the table's date is readable, not guessed.
    pub fn fetched_at(&self) -> Option<&str> {
        self.fetched
            .provenance
            .as_ref()
            .map(|p| p.fetched_at.as_str())
    }

    /// URL of the last successful fetch.
    pub fn source(&self) -> Option<&str> {
        self.fetched.provenance.as_ref().map(|p| p.source.as_str())
    }

    /// ONE message naming every inert file and every refused row, or `None` when
    /// nothing is wrong. PURE, so a unit test can pin it instead of a terminal.
    /// ADR-0015:44 — two lines for one problem read as two problems.
    pub fn diagnostic(&self) -> Option<String> {
        let mut parts: Vec<String> = Vec::new();
        for (tier, parsed, path) in [
            ("manual", &self.manual, self.manual_path.as_ref()),
            ("fetched", &self.fetched, self.fetched_path.as_ref()),
        ] {
            let where_ = match path {
                Some(p) => format!("{} price tier ({})", tier, p.display()),
                None => format!("{tier} price tier"),
            };
            if let Some(err) = &parsed.unparseable {
                parts.push(format!("{where_} is entirely inert: {err}"));
            }
            if !parsed.rejected.is_empty() {
                let rows = parsed
                    .rejected
                    .iter()
                    .map(|r| format!("`{}` ({})", r.key, r.why))
                    .collect::<Vec<_>>()
                    .join(", ");
                parts.push(format!(
                    "{where_} refused {} row(s), each falling through to the next tier: {rows}",
                    parsed.rejected.len()
                ));
            }
        }
        if parts.is_empty() {
            None
        } else {
            Some(format!("price table (#427) — {}", parts.join(" ; ")))
        }
    }

    /// Say a diagnostic at most once per distinct table. A *differently* bad file
    /// has a different fingerprint and so is said again.
    ///
    /// A `static` de-dup is a novation here — the crate's two conventions are
    /// unique *placement* (`warn_about_retired_sandbox_settings`, called once at
    /// boot) and de-dup through the *event log* (`stale_detector.rs:653`).
    /// Neither applies to a loader called once per request.
    pub(crate) fn warn_once(&self) {
        static LAST_WARNED: Mutex<Option<u64>> = Mutex::new(None);
        let Some(msg) = self.diagnostic() else {
            return;
        };
        let mut guard = LAST_WARNED.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == Some(self.fingerprint) {
            return;
        }
        *guard = Some(self.fingerprint);
        warn!("{msg}");
    }
}

/// Content hash of the bytes actually read. `0` ⇔ both files absent.
///
/// Preferred over mtime: no millisecond granularity, no copy-preserves-mtime
/// trap. The hasher need NOT be stable across Rust versions — the only consumer
/// is `run_cost`'s process-local RAM memo.
pub fn fingerprint_of(manual: Option<&[u8]>, fetched: Option<&[u8]>) -> u64 {
    if manual.is_none() && fetched.is_none() {
        return 0;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for part in [manual, fetched] {
        match part {
            // Length-prefixed so `("ab", "c")` and `("a", "bc")` cannot collide.
            Some(b) => {
                h.write_u8(1);
                h.write_usize(b.len());
                h.write(b);
            }
            None => h.write_u8(0),
        }
    }
    // `0` is reserved for "no file at all", so a real table never claims it.
    match h.finish() {
        0 => 1,
        v => v,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// The cost kept in memory is thrown away when a file changes: no two contents are told apart by
    /// luck, and no file at all is 0.
    #[test]
    fn two_files_are_known_by_all_they_hold() {
        let contents: [(Option<&str>, Option<&str>); 8] = [
            (None, None),
            (Some(""), None),
            (None, Some("")),
            (Some("a"), None),
            (None, Some("a")),
            (Some("b"), None),
            (Some("ab"), Some("c")),
            (Some("a"), Some("bc")),
        ];
        let known = contents.map(|(manual, fetched)| {
            fingerprint_of(manual.map(str::as_bytes), fetched.map(str::as_bytes))
        });
        assert_eq!(known[0], 0);
        assert_eq!(known.iter().collect::<HashSet<_>>().len(), 8, "{known:?}");
    }
}
