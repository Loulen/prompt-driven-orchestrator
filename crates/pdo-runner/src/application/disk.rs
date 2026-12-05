//! What the decision side learns of a provided Runner's disk: the outcome of
//! a *Purge des caches* it asked there ([`RunnerPurge`]), and the last *Santé
//! du disque* the Runner reported with its heartbeat ([`ProvidedDisk`]).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::domain::build_cache::PurgeReport;
use crate::domain::disk::DiskReport;

/// The *Purge des caches* of a Run on its provided Runner: done, with what it
/// freed there (the Runner's paths), or not done and why (a Runner of
/// protocol 2, a lost or unreachable Runner, a failure there). A purge not
/// done is recorded so, never an error: the Run and the daemon's mirror are
/// untouched by it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerPurge {
    /// How people read the Runner.
    pub runner: String,
    pub done: bool,
    /// Why it was not done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub report: PurgeReport,
}

impl RunnerPurge {
    pub fn done(runner: impl Into<String>, report: PurgeReport) -> Self {
        Self {
            runner: runner.into(),
            done: true,
            reason: None,
            report,
        }
    }

    pub fn not_done(runner: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            runner: runner.into(),
            done: false,
            reason: Some(reason.into()),
            report: PurgeReport::default(),
        }
    }
}

/// The last *Santé du disque* a provided Runner reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProvidedDisk {
    /// How people read the Runner.
    pub runner: String,
    /// Its last report; `None` before the first (or from a Runner of
    /// protocol 2, which sends none).
    pub report: Option<DiskReport>,
    /// ISO instant the daemon received it.
    pub received_at: Option<String>,
    /// How long ago the daemon received it.
    pub age: Option<Duration>,
    /// Its provider declared it lost: the report is its last.
    pub lost: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_purge_reads_flat_and_says_why_it_was_not_done() {
        let done = RunnerPurge::done(
            "Test Runner",
            PurgeReport {
                bytes_freed: 7,
                purged: vec!["/r/target".into()],
                errors: vec![],
            },
        );
        let json = serde_json::to_value(&done).unwrap();
        assert_eq!(json["done"], true);
        assert_eq!(json["bytes_freed"], 7);
        assert!(json.get("reason").is_none());
        let not = serde_json::to_value(RunnerPurge::not_done("x", "speaks protocol 2")).unwrap();
        assert_eq!(not["done"], false);
        assert_eq!(not["reason"], "speaks protocol 2");
        assert_eq!(not["bytes_freed"], 0);
    }
}
