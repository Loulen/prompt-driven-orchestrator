//! The embedded Runner's *Purge des caches*: the runner context's walk
//! ([`pdo_runner::adapters::disk::purge_build_caches`]) on the daemon's disk,
//! where the embedded Runner's Runs and the mirrors of the provided Runners'
//! Runs live.

use std::path::Path;

use crate::application::ports::BuildCaches;
use crate::domain::build_cache::PurgeReport;

/// The [`BuildCaches`] of the embedded Runner.
#[derive(Debug, Default, Clone, Copy)]
pub struct FsBuildCaches;

impl BuildCaches for FsBuildCaches {
    fn purge(&self, run_dir: &Path) -> PurgeReport {
        pdo_runner::adapters::disk::purge_build_caches(run_dir)
    }
}
