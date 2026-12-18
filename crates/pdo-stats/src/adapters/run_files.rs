//! [`RunFiles`] over this daemon's disk: where a Run's transcripts and stores
//! live (sandbox-aware, #408/#708; the Transcript gardé of an archived Run,
//! the mirror of a Run on a provided Runner),
//! its memoized cost (the run context's
//! `run_cost`), its footprint, and the price table of the HOST home.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::Arc;

use pdo_run::adapters::run_cost::{
    as_read_from, compute_run_cost_breakdown_cached, event_fingerprint,
    max_transcript_mtime_millis, reported_stores_mtime_millis,
};
use pdo_run::application::node::transcript_mirror::transcript_locations;
use pdo_run::application::paths::kept_or_mirrored_transcripts;
use pdo_run::domain::event::Event;
use pdo_run::domain::prices::PriceTable;
use pdo_run::domain::run_cost::CostContribution;
use pdo_runner::application::Runner;
use pdo_sandbox::adapters::staging::stores::{transcripts_root, HarnessStores};
use pdo_sandbox::domain::mode::SandboxMode;

use crate::application::ports::{RunFiles, RunFilesRoots};

/// The Runs' files of this daemon.
pub struct DiskRunFiles {
    /// The daemon's repo root: the repository of a historical Run that names
    /// none (ADR-0033).
    repo_root: PathBuf,
    /// Replaces `$HOME` for the sandbox staging and the price files (the
    /// per-daemon test seam).
    home_override: Option<PathBuf>,
    /// The daemon's Runner: a Run on the embedded Runner that no longer
    /// lives has its mirror caught up before it is read, as its detail does.
    runner: Option<Arc<dyn Runner>>,
}

impl DiskRunFiles {
    pub fn new(repo_root: PathBuf, home_override: Option<PathBuf>) -> Self {
        Self {
            repo_root,
            home_override,
            runner: None,
        }
    }

    /// Read the Runs' transcripts as the run context reads them, through
    /// `runner`.
    pub fn reading_through(mut self, runner: Arc<dyn Runner>) -> Self {
        self.runner = Some(runner);
        self
    }

    /// `(home_root, sandbox_root)`: the override, else `$HOME`. HOME absent →
    /// degrade to the empty root rather than fail the aggregate.
    fn home_roots(&self) -> (PathBuf, PathBuf) {
        match &self.home_override {
            Some(home) => pdo_sandbox::adapters::host::roots_under(home),
            None => pdo_sandbox::adapters::host::default_roots_from_env().unwrap_or_else(|| {
                let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
                let sandbox = home.join(".pdo").join("sandbox");
                (home, sandbox)
            }),
        }
    }
}

impl RunFiles for DiskRunFiles {
    fn roots(&self, run_id: &str, payload: &serde_json::Value, events: &[Event]) -> RunFilesRoots {
        let (home_root, sandbox_root) = self.home_roots();
        // CORE-383: the Run's own folder, as its `run_started` froze it.
        let run_dir =
            pdo_run::application::paths::run_dir_of_started(&self.repo_root, run_id, payload);
        // #432: all the folds ever need is the off-ness of the frozen sandbox,
        // read straight off the `run_started` payload — never a decode of the
        // closed enum, never a profile lookup inside a per-Run loop.
        let sandboxed = payload
            .get("sandbox")
            .and_then(|v| v.as_str())
            .is_some_and(|s| {
                let t = s.trim();
                !t.is_empty() && !t.eq_ignore_ascii_case(SandboxMode::OFF_WIRE)
            });
        // An archived Run is read from its Transcript gardé; a Run on a
        // provided Runner, or one no longer live, from its mirror, as its
        // detail reads it: the run context's one read policy.
        let repo_root = pdo_run::application::paths::effective_repo_of_started(
            &self.repo_root,
            run_id,
            payload,
        );
        let copied = pdo_run::domain::projection::project(events).and_then(|run| {
            if let Some(runner) = &self.runner {
                let at = transcript_locations(runner.as_ref(), &self.repo_root, events, &run);
                return Some(at).filter(|at| at.ignores_config_dirs);
            }
            kept_or_mirrored_transcripts(Some(&home_root), &repo_root, &run)
        });
        if let Some(copied) = copied {
            return RunFilesRoots {
                claude_root: copied.projects_root,
                run_dir,
                stores: copied.stores,
                ignores_config_dirs: copied.ignores_config_dirs,
            };
        }
        RunFilesRoots {
            claude_root: transcripts_root(sandboxed, run_id, &home_root, &sandbox_root),
            run_dir,
            stores: HarnessStores::for_run(sandboxed, run_id, &home_root, &sandbox_root),
            ignores_config_dirs: false,
        }
    }

    fn cost_contributions(
        &self,
        events: &[Event],
        roots: &RunFilesRoots,
        run_id: &str,
        prices: &PriceTable,
    ) -> Vec<CostContribution> {
        compute_run_cost_breakdown_cached(
            &as_read_from(events, roots.ignores_config_dirs),
            &roots.claude_root,
            &roots.stores,
            &roots.run_dir,
            run_id,
            prices,
        )
        .contributions
    }

    fn footprint(&self, events: &[Event], roots: &RunFilesRoots, _run_id: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        event_fingerprint(events).hash(&mut hasher);
        max_transcript_mtime_millis(&roots.claude_root, &roots.run_dir).hash(&mut hasher);
        reported_stores_mtime_millis(events, &roots.claude_root, &roots.stores, &roots.run_dir)
            .hash(&mut hasher);
        hasher.finish()
    }

    fn prices(&self) -> PriceTable {
        // Prices are an instance concept: the HOST home, even for a sandboxed
        // Run — the #408 seam moves the TRANSCRIPT root, not this one.
        PriceTable::load(&self.home_roots().0)
    }
}
