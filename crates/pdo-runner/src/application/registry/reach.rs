//! A provided Runner reached again once its provider may have it back
//! (CORE-502): the Runs it holds, the Runners declared lost, and the opening
//! of a link where a Runner back declares the sessions still alive there.

use std::collections::HashSet;
use std::path::PathBuf;

use pdo_extension_api::RunnerId;

use super::RunnerRegistry;
use crate::application::relay::RunOwner;

/// A Run a provided Runner holds, as the daemon's journal knows it.
#[derive(Debug, Clone)]
pub struct HeldRun {
    pub run_id: String,
    /// The daemon's repository of the Run.
    pub daemon_root: PathBuf,
    /// Where the Run is cloned on the Runner.
    pub workspace_root: PathBuf,
    /// For whom its git operations are made.
    pub owner: RunOwner,
}

impl RunnerRegistry {
    /// Every Run assigned to a provided Runner, with that Runner.
    pub fn assigned_runs(&self) -> Vec<(String, RunnerId)> {
        let mut runs: Vec<(String, RunnerId)> = self
            .assignments()
            .iter()
            .map(|(run, id)| (run.clone(), id.clone()))
            .collect();
        runs.sort_by(|a, b| a.0.cmp(&b.0));
        runs
    }

    /// The provided Runners declared lost since this daemon reached them.
    pub fn lost_runners(&self) -> Vec<RunnerId> {
        let mut lost: Vec<RunnerId> = self
            .provided_map()
            .iter()
            .filter(|(_, p)| p.is_lost())
            .map(|(id, _)| id.clone())
            .collect();
        lost.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        lost
    }

    /// Reach `runner` again once its provider may have it back (CORE-502):
    /// open its link, where it declares the sessions still alive there
    /// ([`Declaration`]). A Runner declared lost is reached afresh, holding
    /// `runs` (each Run with its owner), and replaces the lost one only once
    /// its link opened: one that cannot be reached stays lost. A Runner the registry holds and that was not
    /// lost opens its link if none is open. Blocking; a second call while one
    /// runs for the same Runner does nothing.
    pub fn reach_again(&self, runner: &RunnerId, runs: &[HeldRun]) -> anyhow::Result<()> {
        let Some(connector) = self.connector.clone() else {
            return Ok(());
        };
        if !self.reaching().insert(runner.clone()) {
            return Ok(());
        }
        let reached = (|| {
            let held = self.provided_map().get(runner).cloned();
            if let Some(held) = held.filter(|p| !p.is_lost()) {
                return held.reach();
            }
            let fresh = connector.connect(runner);
            for run in runs {
                let (root, workspace) = (&run.daemon_root, &run.workspace_root);
                fresh.restore(&run.run_id, root, workspace, run.owner.clone());
            }
            fresh.reach()?;
            let mut provided = self.provided_map();
            // Reached meanwhile by an Affectation: that one stays.
            if provided.get(runner).is_none_or(|p| p.is_lost()) {
                provided.insert(runner.clone(), fresh);
            }
            Ok(())
        })();
        self.reaching().remove(runner);
        reached
    }

    fn reaching(&self) -> std::sync::MutexGuard<'_, HashSet<RunnerId>> {
        self.reaching.lock().unwrap_or_else(|e| e.into_inner())
    }
}
