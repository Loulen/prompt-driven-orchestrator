//! A Run that holds no place (contract 1.18, the Agent de support): it never
//! waits for one. Where its provider has it wait, it is refused with why; and
//! where it would go is asked before it exists.

use std::path::Path;

use pdo_extension_api::{Assignment, AssignmentRefusal, AssignmentRequest, UnfitRunner};
use tracing::warn;

use super::{Affectation, Placed, RunnerRegistry};

/// The `refusal.code` of a Run that holds no place and that no Runner can
/// carry now.
const NO_RUNNER: &str = "no_runner";

impl RunnerRegistry {
    /// The refusal of a Run that holds no place and would have waited,
    /// because of `why`.
    pub fn nowhere(why: Option<String>) -> AssignmentRefusal {
        AssignmentRefusal::new(
            NO_RUNNER,
            why.unwrap_or_else(|| "No Runner can carry it now".into()),
        )
    }

    /// The refusal of the Run of `request`, which the provider has wait: why,
    /// as it says it, else the state of its Runners.
    pub(super) fn refused_to_wait(&self, request: &AssignmentRequest) -> AssignmentRefusal {
        if let Some(why) = self.wait_reason(&request.run_id, request.actor.as_ref()) {
            let refusal = Self::nowhere(Some(why.reason));
            return match why.remedy {
                Some(remedy) => refusal.with_remedy(remedy),
                None => refusal,
            };
        }
        let runners = self.capacity().map(|c| c.runners).unwrap_or_default();
        let each: Vec<String> = runners
            .iter()
            .map(|line| format!("{} ({})", line.name, line.state))
            .collect();
        Self::nowhere(
            (!each.is_empty()).then(|| format!("No Runner can carry it now: {}", each.join(", "))),
        )
    }

    /// Where the Run of `request`, which does not exist, would go if it were
    /// created now: nothing is remembered nor reserved. `root`: a folder of
    /// the daemon. Blocking: it may open the link of the Runner named.
    pub fn would_assign(&self, request: &AssignmentRequest, root: &Path) -> Placed {
        let (Some(provider), Some(_)) = (&self.provider, &self.connector) else {
            return Placed::embedded();
        };
        let mut request = request.clone();
        request.unfit = self.still_unfit(&request, root);
        loop {
            let asked = std::panic::AssertUnwindSafe(|| provider.would_assign(&request));
            let answer = std::panic::catch_unwind(asked).unwrap_or_else(|_| {
                warn!("the Runner provider panicked saying where a Run would go");
                match self.embedded_takes_runs() {
                    true => Assignment::Embedded,
                    false => Assignment::Wait,
                }
            });
            let id = match answer {
                Assignment::Embedded => return Placed::embedded(),
                Assignment::Wait => return Placed::Refused(self.refused_to_wait(&request)),
                Assignment::Refused(refusal) => return Placed::Refused(refusal),
                Assignment::Runner(id) => id,
            };
            let name = self.name_of(&id);
            if self.still_draining(&id) {
                return Placed::Refused(Self::nowhere(Some(format!("the Runner {name} drains"))));
            }
            let Some(provided) = self.fresh(&id) else {
                return Placed::embedded();
            };
            let Err(cannot) = provided.can_host(&request, root) else {
                return Placed::On(Affectation {
                    runner: Some(id),
                    name: Some(name),
                });
            };
            if cannot.too_old && !request.unfit.iter().any(|u| u.runner == id) {
                request.unfit.push(UnfitRunner::new(id, cannot.why));
                continue;
            }
            let refused = self.refused_unhosted(&id, &cannot);
            return refused.unwrap_or_else(Placed::embedded);
        }
    }
}
