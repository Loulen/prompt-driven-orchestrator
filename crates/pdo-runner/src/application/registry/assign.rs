//! The Affectation of a Run, as the registry asks it: the provider's answer,
//! then what the core rules on it (a sandboxed Run stays on the embedded
//! Runner, a Runner that drains takes nothing, one that cannot host the Run
//! is not kept).
//!
//! A Runner too old for a Run without a repository, or for that of a session,
//! is not kept either: the
//! provider is asked again, told that Runner cannot carry the Run and why
//! ([`AssignmentRequest::unfit`]), and told it at once the next times, until
//! that Runner answers with a newer pdo.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Mutex;

use pdo_extension_api::{Assignment, AssignmentRequest, RunnerId, UnfitRunner};
use tracing::warn;

use super::placed::refuses_sandboxed;
use super::{Affectation, CannotHost, Placed, RunnerRegistry};
use crate::application::relay::RunOwner;

/// What the registry keeps of the Runners too old for a Run without a
/// repository, or for that of a session.
#[derive(Default)]
pub(super) struct Unfit {
    /// Each one, and why, as it was last found.
    runners: Mutex<BTreeMap<RunnerId, String>>,
    /// Why each Run that waits for want of a newer Runner does.
    waits: Mutex<HashMap<String, String>>,
}

/// What one answer of the provider comes to.
enum Ruled {
    Placed(Placed),
    /// It named a Runner that cannot host the Run.
    NotHosted(RunnerId, CannotHost),
}

impl RunnerRegistry {
    /// Ask the provider where the Run of `request` runs, and remember it.
    /// `root` is the daemon's repository of the Run, or its run dir without
    /// one. A sandboxed Run, a Run a provided Runner cannot host, a provider
    /// that panics: the embedded Runner, with a warning, unless it takes no
    /// Run. A Run that waits or is refused is remembered nowhere; one that
    /// holds no place never waits, and is refused instead. Blocking: a
    /// Run without a repository, or of a session, may open the link of the
    /// Runner named.
    pub fn assign(&self, request: &AssignmentRequest, root: &Path) -> Placed {
        self.unfit_waits().remove(&request.run_id);
        let mut request = request.clone();
        if request.without_repository || request.session {
            request.unfit = self.still_unfit(&request, root);
        }
        loop {
            let (runner, cannot) = match self.ask(&request, root) {
                Ruled::Placed(Placed::Waits(why)) if request.holds_no_place => {
                    return Placed::Refused(Self::nowhere(why));
                }
                Ruled::Placed(Placed::Waits(why)) => {
                    self.waits_for_a_newer_one(&request);
                    return Placed::Waits(why.or_else(|| self.too_old_for(&request.run_id)));
                }
                Ruled::Placed(placed) => return placed,
                Ruled::NotHosted(runner, cannot) => (runner, cannot),
            };
            // Asked again without it, unless the provider was told already.
            if cannot.too_old && !request.unfit.iter().any(|u| u.runner == runner) {
                self.unfit_runners()
                    .insert(runner.clone(), cannot.why.clone());
                request.unfit.push(UnfitRunner::new(runner, cannot.why));
                continue;
            }
            self.record(&request.run_id, None);
            return match self.refused_unhosted(&runner, &cannot) {
                Some(refused) => refused,
                None => {
                    self.waits_for_a_newer_one(&request);
                    Placed::embedded()
                }
            };
        }
    }

    /// The provider's answer to `request`, ruled on.
    fn ask(&self, request: &AssignmentRequest, root: &Path) -> Ruled {
        let (Some(provider), Some(_)) = (&self.provider, &self.connector) else {
            return Ruled::Placed(Placed::embedded());
        };
        let answer = self.answer_of(provider.as_ref(), request);
        // A Runner the provider named but the core does not keep: the
        // provider is told at once, as for an Affectation forgotten later.
        let overruled = |id: &RunnerId| self.tell_forgotten(&request.run_id, id);
        let nowhere = |placed: Placed| {
            self.record(&request.run_id, None);
            Ruled::Placed(placed)
        };
        let id = match answer {
            Assignment::Embedded => return nowhere(Placed::embedded()),
            other if request.sandboxed && !refuses_sandboxed(&other) => {
                warn!(
                    "run {}: a sandboxed Run stays on the embedded Runner, not where the \
                     provider answers",
                    request.run_id
                );
                if let Assignment::Runner(id) = &other {
                    overruled(id);
                }
                return nowhere(Placed::embedded());
            }
            Assignment::Wait if request.holds_no_place => {
                let refusal = self.refused_to_wait(request);
                self.tell_nothing_waits(&request.run_id);
                return nowhere(Placed::Refused(refusal));
            }
            Assignment::Wait => return nowhere(Placed::Waits(None)),
            Assignment::Refused(refusal) => return nowhere(Placed::Refused(refusal)),
            Assignment::Runner(id) => id,
        };
        if self.still_draining(&id) {
            self.overrule_for_drain(&request.run_id, &id);
            let name = self.name_of(&id);
            overruled(&id);
            return nowhere(Placed::Waits(Some(format!(
                "the Runner {name} it was given to drains: it waits for another one"
            ))));
        }
        let Some(provided) = self.fresh(&id) else {
            overruled(&id);
            return nowhere(Placed::embedded());
        };
        if let Err(cannot) = provided.can_host(request, root) {
            warn!(
                "run {}: Runner `{id}` cannot host it ({})",
                request.run_id, cannot.why
            );
            overruled(&id);
            return Ruled::NotHosted(id, cannot);
        }
        provided.adopt(&request.run_id, RunOwner::of(request));
        self.record(&request.run_id, Some(id.clone()));
        let name = Some(self.name_of(&id));
        Ruled::Placed(Placed::On(Affectation {
            runner: Some(id),
            name,
        }))
    }

    /// The Runners known too old for a Run such as that of `request`, each asked again: one updated since is no longer named.
    pub(super) fn still_unfit(&self, request: &AssignmentRequest, root: &Path) -> Vec<UnfitRunner> {
        let known: Vec<RunnerId> = self.unfit_runners().keys().cloned().collect();
        let mut unfit = Vec::new();
        for runner in known {
            let cannot = self
                .fresh(&runner)
                .and_then(|provided| provided.can_host(request, root).err())
                .filter(|cannot| cannot.too_old);
            match cannot {
                Some(cannot) => unfit.push(UnfitRunner::new(runner, cannot.why)),
                None => {
                    self.unfit_runners().remove(&runner);
                }
            }
        }
        unfit
    }

    /// Remember why the Run of `request` waits when Runners are too old for
    /// it.
    fn waits_for_a_newer_one(&self, request: &AssignmentRequest) {
        if request.unfit.is_empty() {
            return;
        }
        let each: Vec<String> = request
            .unfit
            .iter()
            .map(|u| {
                format!(
                    "Runner {} cannot carry it: {}",
                    self.name_of(&u.runner),
                    u.why
                )
            })
            .collect();
        self.unfit_waits()
            .insert(request.run_id.clone(), each.join("; "));
    }

    /// Which Runners are too old for the waiting Run `run_id`, and why;
    /// `None` when none is.
    pub fn too_old_for(&self, run_id: &str) -> Option<String> {
        self.unfit_waits().get(run_id).cloned()
    }

    fn unfit_runners(&self) -> std::sync::MutexGuard<'_, BTreeMap<RunnerId, String>> {
        self.unfit.runners.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn unfit_waits(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.unfit.waits.lock().unwrap_or_else(|e| e.into_inner())
    }
}
