//! The *Ménage de fin de Run* (ADR-0136), as the registry drives it: a Run
//! on the embedded Runner is tidied in the daemon; a provided Runner is told
//! the Runs it is entrusted (its Affectations, each live or ended) when its
//! link opens, whenever one of them ends or is archived, and once a Run set
//! aside from it runs again elsewhere, and tidies the rest itself.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use pdo_extension_api::RunnerId;

use super::{ProvidedRunner, RunnerRegistry};
use crate::application::{LaunchGate, Stopping};
use crate::domain::end_of_run::{EntrustedRun, RunTidy};

/// What the registry keeps of the Ménage de fin de Run.
#[derive(Default)]
pub(super) struct Entrusting {
    /// The Runs on a provided Runner that ended: what the list of the Runs
    /// entrusted to it says terminal.
    ended: std::sync::Mutex<std::collections::HashSet<String>>,
    /// Whether the Affectations are loaded (boot): no list leaves before,
    /// or it would miss some.
    loaded: std::sync::atomic::AtomicBool,
    /// The Runs whose journal could not be read at boot: wherever they are,
    /// every list says them live, so that no Runner tidies them.
    unread: std::sync::Mutex<std::collections::HashSet<String>>,
    /// Held from the reading of a list to its sending, and by whatever
    /// changes what a list says (an Affectation, a Run living again): a list
    /// never reaches a Runner after the launch of a Run it does not name.
    telling: std::sync::Mutex<()>,
    /// The Runs set aside (ADR-0133), each with the Runner it left: its
    /// workspace stays there for a Reprise on the same Runner, so every
    /// list to that Runner says it live until it runs again or is gone.
    aside: std::sync::Mutex<std::collections::HashMap<String, RunnerId>>,
    /// Keeps the tidy of a Run that ended off the Run launched again since.
    gate: LaunchGate,
}

impl Entrusting {
    /// Hold the lists back while an Affectation or a revival is recorded.
    pub(super) fn hold(&self) -> std::sync::MutexGuard<'_, ()> {
        self.telling.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl RunnerRegistry {
    /// Where the end of a Run takes its [`Stopping`]: refused once the Run
    /// launched something after its end was read.
    pub fn launch_gate(&self) -> &LaunchGate {
        &self.entrusting.gate
    }

    /// `run_id` ended or is gone: tidied on the embedded Runner, or its
    /// provided Runner told what it is entrusted now. So is the one it was
    /// set aside from before it resumed elsewhere: what it still holds of the
    /// Run, its Secrets confiés included, does not outlive it there.
    /// `stopping` is held until they are told: a launch of the Run follows
    /// the list on the link, and its Runner spares it.
    pub(super) fn tidy_run(&self, run_id: &str, run_dir: &Path, tidy: RunTidy, stopping: Stopping) {
        let Some(runner) = self.runner_of(run_id).or_else(|| self.left_by(run_id)) else {
            self.embedded.end_of_run(run_id, run_dir, tidy, stopping);
            return;
        };
        let left = self.aside_runs().get(run_id).cloned();
        match tidy {
            RunTidy::Ended => {
                self.ended_runs().insert(run_id.to_string());
            }
            RunTidy::Gone => {
                self.record(run_id, None);
                self.ended_runs().remove(run_id);
                self.aside_runs().remove(run_id);
            }
        }
        self.entrust(&runner);
        if let Some(left) = left.filter(|left| *left != runner) {
            self.aside_runs().remove(run_id);
            self.entrust(&left);
        }
        drop(stopping);
    }

    /// `run_id` left `runner` (archived, forgotten): it is not ended any
    /// more, it is nowhere; its Runner is told, and so is the one it was set
    /// aside from before, which may still hold its folder.
    pub(super) fn run_gone(&self, run_id: &str, runner: Option<&RunnerId>) {
        self.ended_runs().remove(run_id);
        let left = self.aside_runs().remove(run_id);
        let left = left.filter(|left| Some(left) != runner);
        for told in runner.into_iter().chain(left.as_ref()) {
            self.entrust(told);
        }
    }

    /// `run_id` was set aside from `runner` (ADR-0133), its Affectation
    /// given back: its workspace stays there, said live, until the Run runs
    /// again on a Runner or is gone. A Runner it left before that one is
    /// told it holds the Run no more.
    pub fn set_aside_from(&self, run_id: &str, runner: &RunnerId) {
        let before = {
            let _held = self.entrusting.hold();
            self.aside_runs().insert(run_id.to_string(), runner.clone())
        };
        if let Some(before) = before.filter(|before| before != runner) {
            self.entrust(&before);
        }
    }

    /// `run_id`, set aside before, runs again where its new Affectation says
    /// (its Reprise done, or its relaunch): it left for good the Runner it was
    /// set aside from, unless it is back there. That Runner is told at once:
    /// it would otherwise keep the workspace, and go on sending what it holds
    /// of the Run, until the next list it gets.
    pub fn runs_again(&self, run_id: &str) {
        let left = {
            let _held = self.entrusting.hold();
            self.aside_runs().remove(run_id)
        };
        if let Some(left) = left.filter(|left| self.runner_of(run_id).as_ref() != Some(left)) {
            self.entrust(&left);
        }
    }

    /// The Runner `run_id` was set aside from, while it runs nowhere.
    fn left_by(&self, run_id: &str) -> Option<RunnerId> {
        let left = self.aside_runs().get(run_id).cloned()?;
        self.runner_of(run_id).is_none().then_some(left)
    }

    /// A node or the Pipeline Manager of `run_id` launches: the Run lives
    /// again (a reopen, a resume), whatever it was. Blocks while its end is
    /// being tidied.
    pub(super) fn revived(&self, run_id: &str) {
        self.launch_gate().launching(run_id);
        self.launch_gate().wait(run_id);
        let _held = self.entrusting.hold();
        self.ended_runs().remove(run_id);
    }

    /// Remember that `run_id`, on a provided Runner, ended: what the boot
    /// reads in its journal. Nothing is told.
    pub fn mark_ended(&self, run_id: &str) {
        self.ended_runs().insert(run_id.to_string());
    }

    /// The journal of `run_id` could not be read (boot): every list says it
    /// live, wherever it is.
    pub fn mark_unread(&self, run_id: &str) {
        self.entrusting
            .unread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(run_id.to_string());
    }

    /// The Affectations are loaded (boot): from now on the Runs entrusted to
    /// a provided Runner are told, and every provided Runner whose link is
    /// open is told at once.
    pub fn assignments_loaded(&self) {
        self.entrusting.loaded.store(true, Ordering::SeqCst);
        let runners: Vec<RunnerId> = self.provided_map().keys().cloned().collect();
        for runner in runners {
            self.entrust(&runner);
        }
    }

    /// Tell `runner` the Runs entrusted to it, when its link is open.
    pub fn entrust(&self, runner: &RunnerId) {
        let provided = self.provided_map().get(runner).cloned();
        if let Some(provided) = provided {
            self.entrust_on(runner, &provided);
        }
    }

    /// Tell `on`, the provided Runner `runner` (the one the registry holds,
    /// or the one about to be held once its link opened), the Runs entrusted
    /// to it. Nothing before the Affectations are loaded.
    pub fn entrust_on(&self, runner: &RunnerId, on: &Arc<dyn ProvidedRunner>) {
        if !self.entrusting.loaded.load(Ordering::SeqCst) {
            return;
        }
        let _held = self.entrusting.hold();
        on.tell_entrusted(&self.entrusted_to(runner));
    }

    /// The Runs assigned to `runner` or set aside from it, each live or
    /// ended, and every Run whose journal could not be read, live.
    pub fn entrusted_to(&self, runner: &RunnerId) -> Vec<EntrustedRun> {
        let mut runs = self.runs_on(runner);
        let aside: Vec<String> = self
            .aside_runs()
            .iter()
            .filter(|(_, left)| *left == runner)
            .map(|(run, _)| run.clone())
            .collect();
        for run in aside {
            if !runs.contains(&run) && self.runner_of(&run).is_none() {
                runs.push(run);
            }
        }
        let unread = self
            .entrusting
            .unread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        runs.extend(
            unread
                .iter()
                .filter(|run| !runs.contains(run))
                .cloned()
                .collect::<Vec<_>>(),
        );
        let ended = self.ended_runs();
        runs.into_iter()
            .map(|run| match ended.contains(&run) && !unread.contains(&run) {
                true => EntrustedRun::ended(run),
                false => EntrustedRun::live(run),
            })
            .collect()
    }

    fn aside_runs(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<String, RunnerId>> {
        self.entrusting
            .aside
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn ended_runs(&self) -> std::sync::MutexGuard<'_, std::collections::HashSet<String>> {
        self.entrusting
            .ended
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }
}
