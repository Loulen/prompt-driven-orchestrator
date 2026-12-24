//! The *Ménage de fin de Run* of `pdo runner` (ADR-0136): told the Runs the
//! daemon entrusts to it, the Runner tidies every other Run it holds — its
//! workspaces on disk, so what a previous process left goes too — and what a
//! Run ended no longer needs, its Secrets confiés first.
//!
//! A list may cross a launch on the link (the daemon wrote it before it
//! assigned a Run, the Runner reads it after that Run's clone began): a Run
//! whose launch reached the Runner after the list is spared by it
//! ([`Entrusting`]); the next list names it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use tracing::{info, warn};

use super::RunnerSide;
use crate::adapters::processes::{log_stopped, Tidier};
use crate::application::secrets::Secrets;
use crate::application::Runner;
use crate::domain::contract::{RunnerRequest, SecretOp};
use crate::domain::end_of_run::{tidy_plan, EntrustedRun, RunTidy};

/// The lists of entrusted Runs the Runner got, and when each Run last
/// launched something against them.
#[derive(Default)]
pub(crate) struct Entrusting {
    /// How many lists arrived.
    lists: AtomicU64,
    /// For each Run, how many lists had arrived when its last launch did.
    touched: Mutex<HashMap<String, u64>>,
    /// One tidy at a time.
    tidying: Mutex<()>,
}

impl Entrusting {
    /// A list arrived: its number.
    fn arrived(&self) -> u64 {
        self.lists.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// `request` launches something of a Run: no list that arrived before
    /// it tidies that Run.
    pub(super) fn touch(&self, request: &RunnerRequest) {
        let run_id = match request {
            RunnerRequest::PrepareRun(prepare) => &prepare.run_id,
            RunnerRequest::LaunchNode(command) | RunnerRequest::LaunchInfra(command) => {
                &command.key.run_id
            }
            RunnerRequest::ResumeNode(command) => &command.key.run_id,
            // Given to a Run that lives: a list written before never erases it.
            RunnerRequest::Secrets {
                run_id,
                op: SecretOp::Put { .. },
            } => run_id,
            _ => return,
        };
        let lists = self.lists.load(Ordering::SeqCst);
        self.touched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(run_id.clone(), lists);
    }

    /// Whether list `list` leaves `run_id` alone: its launch came after.
    fn spares(&self, run_id: &str, list: u64) -> bool {
        self.touched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(run_id)
            .is_some_and(|&at| at >= list)
    }

    fn forget(&self, run_id: &str) {
        self.touched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(run_id);
    }
}

impl RunnerSide {
    /// The daemon told the Runs it entrusts: tidied off the loop, on a
    /// thread of their own (a process has ten seconds to end).
    pub(super) fn entrusted(self: &Arc<Self>, runs: Vec<EntrustedRun>) {
        let list = self.entrusting.arrived();
        let side = self.clone();
        tokio::task::spawn_blocking(move || side.reconcile(list, &runs));
    }

    /// Tidy every Run the Runner holds that list `list` does not entrust
    /// as a live Run. A newer list does it instead.
    pub(crate) fn reconcile(&self, list: u64, runs: &[EntrustedRun]) {
        let _one = self
            .entrusting
            .tidying
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if list < self.entrusting.lists.load(Ordering::SeqCst) {
            return;
        }
        let held = self.held_runs();
        let plan = tidy_plan(held.iter().map(String::as_str), runs, |run| {
            self.entrusting.spares(run, list)
        });
        for (run_id, tidy) in plan {
            // Before its processes are given time to end, and unless the Run
            // was reopened and given one since.
            if !self.entrusting.spares(&run_id, list) {
                if let Err(e) = self.embedded.remove_secrets(&run_id) {
                    warn!("run {run_id}: {e:#}");
                }
            }
            self.tidy_run(&run_id, tidy);
        }
    }

    /// Stop what `tidy` stops of `run_id`; for a Run gone, forget it and
    /// remove its Dossier privé, then its workspace. One whose Dossier privé
    /// is still there keeps its workspace, so the next list tidies it again.
    pub(super) fn tidy_run(&self, run_id: &str, tidy: RunTidy) {
        let workspace = self.clone_of(run_id);
        if tidy == RunTidy::Gone {
            self.embedded.forget_run(run_id);
            self.transcripts.unfollow_run(run_id);
            self.entrusting.forget(run_id);
        }
        let dirs: Vec<PathBuf> = workspace.iter().cloned().collect();
        let stopped = Tidier::new(self.tmux.as_ref()).tidy(run_id, &dirs, tidy, &|session| {
            self.forget_session(session);
            self.tmux.kill(session);
        });
        log_stopped(run_id, tidy, &stopped);
        if tidy == RunTidy::Ended {
            return;
        }
        self.runs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(run_id);
        if let Err(e) = self.embedded.drop_private_dir(run_id) {
            warn!("run {run_id}: {e:#}; its workspace stays until it goes");
            return;
        }
        if let Some(workspace) = workspace.filter(|w| w.exists()) {
            match std::fs::remove_dir_all(&workspace) {
                Ok(()) => info!(
                    "run {run_id}: entrusted no more, its workspace {} removed",
                    workspace.display()
                ),
                Err(e) => warn!(
                    "run {run_id}: its workspace {} could not be removed: {e}",
                    workspace.display()
                ),
            }
        }
    }

    /// The Runs the Runner holds: a workspace under its root (what a
    /// previous process cloned included), and every Run its process knows.
    fn held_runs(&self) -> Vec<String> {
        let mut held: Vec<String> = std::fs::read_dir(&self.options.root)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| {
                let run_id = e.file_name().to_str()?.to_string();
                is_workspace(&e.path(), &run_id).then_some(run_id)
            })
            .collect();
        held.extend(
            self.runs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .keys()
                .cloned(),
        );
        held.sort();
        held.dedup();
        held
    }

    /// Stop tracking a session: its death is told to nobody.
    fn forget_session(&self, session: &str) {
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(session);
        self.untrack(session);
    }

    /// On stopping: every session on its socket, then every process left in
    /// a workspace under its root (ADR-0136: a Runner that stops leaves
    /// nothing running).
    pub(super) fn stop_everything(&self) {
        self.end_sessions(None);
        for session in self.tmux.list_pdo_sessions() {
            self.tmux.kill(&session);
        }
        let (processes, killed) = Tidier::new(self.tmux.as_ref()).stop_processes(
            std::slice::from_ref(&self.options.root),
            None,
            &[],
        );
        if !processes.is_empty() {
            info!(
                "pdo runner `{}`: stopping, {} process(es) left in its workspaces stopped [{}], {killed} killed",
                self.options.name,
                processes.len(),
                processes.join(", ")
            );
        }
    }
}

/// Whether `dir`, a directory `run_id` under the Runner's root, is a Run's
/// workspace: a plain id, a clone (its `.git`) or a Run's layout in it.
/// Never a hidden directory (the Dépôts de référence).
fn is_workspace(dir: &std::path::Path, run_id: &str) -> bool {
    crate::domain::placement::plain_id(run_id)
        && !run_id.starts_with('.')
        && (dir.join(".git").exists()
            || pdo_workspace::domain::worktree_layout::default_run_dir(dir, run_id).exists())
}

#[cfg(test)]
mod tests;
