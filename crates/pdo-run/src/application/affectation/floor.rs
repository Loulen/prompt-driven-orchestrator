//! The Plancher imposé of the Sandbox as it bears on the placement of a Run
//! (ADR-0151). The one place it is
//! applied: a creation, a waiting Run asked again and a relaunch after a loss
//! all ask here where the Run goes.
//!
//! On the embedded Runner, a Run without an explicit choice is raised to the
//! floor ([`UnderFloor::raises`]); one whose `off` stands is not taken, and
//! waits for a provided Runner ([`UnderFloor::excludes_embedded`]).

use std::path::PathBuf;
use std::sync::Arc;

use pdo_extension_api::{AssignmentRequest, WaitReason};
use pdo_kernel::extension_host::ImposedSandbox;
use pdo_runner::application::registry::{Placed, RunnerRegistry};

use crate::application::events::load_events;
use crate::domain::projection;
use crate::domain::state::{RunState, SandboxMode};
use crate::Runs;

/// What the floor asks of one Run about to be placed. Read once per
/// placement: the request to the provider and what its answer becomes agree.
#[derive(Debug, Clone, Default)]
pub(crate) struct UnderFloor {
    /// The floor the Run's mode is below, if any.
    below: Option<ImposedSandbox>,
    /// Whether its `off` stands: chosen, or already run.
    off_stands: bool,
}

impl UnderFloor {
    fn new(imposed: Option<ImposedSandbox>, mode: &SandboxMode, off_stands: bool) -> Self {
        Self {
            // A single rung (`SandboxFloor::Sandboxed`): any staging profile
            // meets it.
            below: imposed.filter(|_| mode.is_off()),
            off_stands,
        }
    }

    /// Whether the embedded Runner does not take the Run.
    pub fn excludes_embedded(&self) -> bool {
        self.below.is_some() && self.off_stands
    }

    /// The floor the Run is raised to when it lands on the embedded Runner.
    pub fn raises(&self) -> Option<&ImposedSandbox> {
        self.below.as_ref().filter(|_| !self.off_stands)
    }

    /// Where the Run of `request` goes: what its provider answers, on the
    /// embedded Runner without one. `root`: its repository, or its run dir
    /// without one. A Run the embedded Runner does not take waits there
    /// instead. Off the runtime's workers: it may open the link of a Runner.
    pub async fn place(
        &self,
        runners: &Arc<RunnerRegistry>,
        request: AssignmentRequest,
        root: PathBuf,
    ) -> Result<Placed, String> {
        let excluded = self.excludes_embedded();
        let request = request.excluding_embedded(excluded);
        let never_waits = request.holds_no_place;
        let runners = runners.clone();
        let placed = tokio::task::spawn_blocking(move || runners.assign(&request, &root))
            .await
            .map_err(|e| format!("its Affectation could not be asked: {e}"))?;
        Ok(self.ruled(placed, excluded, never_waits))
    }

    /// `placed`, once the floor is asked: where the embedded Runner is
    /// `excluded`, the Run waits for another one, or is refused when it
    /// `never_waits`.
    fn ruled(&self, placed: Placed, excluded: bool, never_waits: bool) -> Placed {
        match placed {
            Placed::On(affectation) if excluded && affectation.runner.is_none() => {
                let why = self.below.as_ref().map(not_taken);
                match never_waits {
                    true => Placed::Refused(RunnerRegistry::nowhere(why)),
                    false => Placed::Waits(why),
                }
            }
            placed => placed,
        }
    }

    /// Where the Run of `request` would go if it were placed now, nothing
    /// reserved: see [`Self::place`].
    pub async fn preview(
        &self,
        runners: &Arc<RunnerRegistry>,
        request: AssignmentRequest,
        root: PathBuf,
    ) -> Result<Placed, String> {
        let excluded = self.excludes_embedded();
        let request = request.excluding_embedded(excluded);
        let never_waits = request.holds_no_place;
        let runners = runners.clone();
        let placed = tokio::task::spawn_blocking(move || runners.would_assign(&request, &root))
            .await
            .map_err(|e| format!("its Affectation could not be asked: {e}"))?;
        Ok(self.ruled(placed, excluded, never_waits))
    }
}

/// Why the embedded Runner does not take a Run whose `off` stands.
fn not_taken(imposed: &ImposedSandbox) -> String {
    format!(
        "the daemon's machine only takes Runs in a Sandbox, imposed by {}",
        imposed.names()
    )
}

impl Runs {
    /// The floor over a Run not placed yet, its mode resolved to `mode`,
    /// `chosen` explicitly or not.
    pub(crate) fn floor_of_new(&self, mode: &SandboxMode, chosen: bool) -> UnderFloor {
        UnderFloor::new(self.extensions().imposed_sandbox(), mode, chosen)
    }

    /// The floor over a Run in the queue, which has run nowhere yet.
    pub(crate) fn floor_of_waiting(&self, state: &RunState) -> UnderFloor {
        self.floor_of_new(&state.sandbox, state.affectation.off_chosen)
    }

    /// The floor over a Run that already ran on a provided Runner: its mode
    /// is settled, chosen or not (ADR-0030, point 8).
    pub(crate) fn floor_of_started(&self, state: &RunState) -> UnderFloor {
        self.floor_of_new(&state.sandbox, true)
    }

    /// Why the waiting Run `run_id` waits when its provider says nothing: the
    /// embedded Runner does not take it.
    pub(crate) async fn floor_wait_reason(&self, run_id: &str) -> Option<WaitReason> {
        let events = load_events(self, run_id).await.ok()?;
        let floor = self.floor_of_waiting(&projection::project(&events)?);
        let imposed = floor.below.as_ref().filter(|_| floor.excludes_embedded())?;
        Some(
            WaitReason::new(format!(
                "Its Sandbox is off, and {}: it waits for a remote Runner",
                not_taken(imposed)
            ))
            .with_remedy(
                "Create it in a Sandbox, or without naming one, to run it on the daemon's machine",
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use pdo_extension_api::SandboxFloor;
    use pdo_kernel::extension_host::ImposingExtension;

    use super::*;

    fn imposed() -> Option<ImposedSandbox> {
        Some(ImposedSandbox {
            floor: SandboxFloor::Sandboxed,
            by: vec![ImposingExtension {
                id: "guard".into(),
                name: "Guard".into(),
            }],
        })
    }

    #[test]
    fn off_is_raised_when_nobody_chose_it_and_kept_out_when_it_stands() {
        let unchosen = UnderFloor::new(imposed(), &SandboxMode::Off, false);
        assert_eq!(unchosen.raises(), imposed().as_ref());
        assert!(!unchosen.excludes_embedded());

        let chosen = UnderFloor::new(imposed(), &SandboxMode::Off, true);
        assert_eq!(chosen.raises(), None);
        assert!(chosen.excludes_embedded());
    }

    #[test]
    fn a_sandboxed_run_meets_the_floor_and_nothing_applies_without_one() {
        let minimal = SandboxMode::Profile("minimal".into());
        for chosen in [true, false] {
            for floor in [
                UnderFloor::new(imposed(), &minimal, chosen),
                UnderFloor::new(None, &SandboxMode::Off, chosen),
            ] {
                assert_eq!(floor.raises(), None);
                assert!(!floor.excludes_embedded());
            }
        }
    }
}
