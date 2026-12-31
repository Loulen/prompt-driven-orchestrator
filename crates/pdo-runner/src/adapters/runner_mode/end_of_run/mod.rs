//! The *Ménage de fin de Run* of `pdo runner` (ADR-0136): told the Runs the
//! daemon entrusts to it, the Runner tidies every other Run it holds — its
//! workspaces on disk, so what a previous process left goes too — and what a
//! Run ended no longer needs, its Secrets confiés first.
//!
//! A list may cross a launch on the link (the daemon wrote it before it
//! assigned a Run, the Runner reads it after that Run's clone began): a Run
//! whose launch reached the Runner after the list is spared by it
//! ([`Entrusting`]); the next list names it. It is asked again right before
//! each Run is stopped: the tidy of the Runs before it takes ten seconds each
//! when a process of theirs resists.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tracing::{info, warn};

use super::RunnerSide;
use crate::adapters::processes::{log_stopped, Tidier};
use crate::application::secrets::Secrets;
use crate::application::{LaunchGate, Moment, Runner, Stopping};
use crate::domain::contract::{RunnerRequest, SecretOp};
use crate::domain::end_of_run::{tidy_plan, EntrustedRun, RunTidy};

/// The lists of entrusted Runs the Runner got, and when each Run last
/// launched something against them.
#[derive(Default)]
pub(crate) struct Entrusting {
    /// When the last list arrived.
    last: Mutex<Option<Moment>>,
    /// The launches of each Run, against the lists.
    gate: LaunchGate,
    /// One tidy at a time.
    tidying: Mutex<()>,
}

impl Entrusting {
    /// A list arrived: when.
    fn arrived(&self) -> Moment {
        let list = self.gate.moment();
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Some(list);
        list
    }

    /// Whether a list arrived after `list`.
    fn outdated(&self, list: Moment) -> bool {
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) > Some(list)
    }

    /// `request` launches something of a Run: no list that arrived before
    /// it tidies that Run. In the order of the link.
    pub(super) fn touch(&self, request: &RunnerRequest) {
        if let Some(run_id) = Self::launched_by(request) {
            self.gate.launching(run_id);
        }
    }

    /// Block until no tidy stops the Run `request` launches something of.
    pub(super) fn wait(&self, request: &RunnerRequest) {
        if let Some(run_id) = Self::launched_by(request) {
            self.gate.wait(run_id);
        }
    }

    /// The Run `request` launches something of.
    fn launched_by(request: &RunnerRequest) -> Option<&str> {
        Some(match request {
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
            _ => return None,
        })
    }

    /// Whether list `list` leaves `run_id` alone: its launch came after.
    fn spares(&self, run_id: &str, list: Moment) -> bool {
        self.gate.launched_since(run_id, list)
    }

    /// Stop `run_id`, archived: whatever it launched.
    pub(super) fn stop(&self, run_id: &str) -> Stopping {
        self.gate.stop(run_id)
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
    pub(crate) fn reconcile(&self, list: Moment, runs: &[EntrustedRun]) {
        let _one = self
            .entrusting
            .tidying
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if self.entrusting.outdated(list) {
            return;
        }
        let held = self.held_runs();
        let plan = tidy_plan(held.iter().map(String::as_str), runs, |run| {
            self.entrusting.spares(run, list)
        });
        for (run_id, tidy) in plan {
            // Asked again: the Runs before it may have taken long to stop.
            let gate = &self.entrusting.gate;
            let Some(stopping) = gate.stop_unless_launched(&run_id, list) else {
                info!("run {run_id}: launched again since the list of the Runs, not tidied");
                continue;
            };
            // Before its processes are given time to end.
            if let Err(e) = self.embedded.remove_secrets(&run_id) {
                warn!("run {run_id}: {e:#}");
            }
            self.tidy_run(&run_id, tidy, stopping);
        }
    }

    /// Stop what `tidy` stops of `run_id`; for a Run gone, forget it and
    /// remove its Dossier privé, then its workspace. One whose Dossier privé
    /// is still there keeps its workspace, so the next list tidies it again.
    /// The launches of the Run wait for `stopping`: until what stops is
    /// signalled for a Run ended, until its workspace is gone for a Run gone.
    pub(super) fn tidy_run(&self, run_id: &str, tidy: RunTidy, stopping: Stopping) {
        let workspace = self.clone_of(run_id);
        if tidy == RunTidy::Gone {
            self.embedded.forget_run(run_id);
            self.transcripts.unfollow_run(run_id);
        }
        let dirs: Vec<PathBuf> = workspace.iter().cloned().collect();
        let mut stopping = Some(stopping);
        let stopped = Tidier::new(self.tmux.as_ref()).tidy(
            run_id,
            &dirs,
            tidy,
            &|session| {
                self.forget_session(session);
                self.tmux.kill(session);
            },
            || drop(stopping.take_if(|_| tidy == RunTidy::Ended)),
        );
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
