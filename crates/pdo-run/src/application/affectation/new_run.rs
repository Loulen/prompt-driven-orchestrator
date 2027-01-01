//! Where a new Run goes, asked before any of it exists: for its creation, and
//! to say beforehand where it would.

use std::path::PathBuf;

use pdo_extension_api::{AssignmentRefusal, AssignmentRequest, RunnerId};
use pdo_pipeline::domain::pipeline::PipelineDef;
use pdo_runner::application::registry::Placed;

use super::UnderFloor;
use crate::application::create_run::CreateRunRequest;
use crate::domain::session_run::SessionRun;
use crate::Runs;

/// What the creation of a Run decided about its Runner.
#[derive(Default)]
pub(crate) struct Assigned {
    pub runner: Option<RunnerId>,
    /// How its provider names that Runner to people.
    pub name: Option<String>,
    /// No Runner has a place for it yet (API 0.46): it is created, and waits.
    pub waits: bool,
}

impl Assigned {
    /// It runs on the embedded Runner, now.
    pub fn is_embedded(&self) -> bool {
        self.runner.is_none() && !self.waits
    }
}

/// The new Run whose Affectation is asked.
pub(crate) struct NewRun<'a> {
    pub run_id: &'a str,
    /// Its repository, or its run dir on a provided Runner for a Run sans
    /// dépôt.
    pub root: PathBuf,
    pub project: Option<&'a str>,
    pub req: &'a CreateRunRequest,
    pub pipeline: &'a PipelineDef,
    pub sandboxed: bool,
}

impl NewRun<'_> {
    /// What its provider is asked.
    async fn request(&self, runs: &Runs) -> AssignmentRequest {
        let req = self.req;
        let request = AssignmentRequest::new(self.run_id)
            .in_project(self.project.map(String::from))
            .by(req.created_by.clone())
            .without_repository(req.no_repo)
            .of_session(req.session.is_some())
            .holding_no_place(req.session.as_ref().is_some_and(SessionRun::is_support))
            .sandboxed(self.sandboxed);
        if !runs.runners().has_provider() {
            return request;
        }
        // CORE-432: the harness its Agent resolves to, the Défaut being its
        // author's (the Trigger's last editor for a fired Run); CORE-444: and
        // every harness its nodes resolve to.
        let harnesses = crate::application::agent_chain::run_harnesses(
            runs,
            self.project,
            req.trigger_editor.as_ref().or(req.created_by.as_ref()),
            req.agent_choice.as_ref(),
            req.harness.as_deref(),
            Some(self.pipeline),
        )
        .await;
        harnesses.asked_in(request)
    }
}

/// Ask the provider (if any) where the new Run runs, under the Plancher
/// imposé `floor`. Before any of its workspace exists: the registry routes its
/// creation there. `Err`: the provider refuses the Run (API 0.46), which is
/// not created.
pub(crate) async fn assign_new_run(
    runs: &Runs,
    new: NewRun<'_>,
    floor: &UnderFloor,
) -> Result<Assigned, AssignmentRefusal> {
    let request = new.request(runs).await;
    let placed = floor.place(runs.runners(), request, new.root).await;
    assigned(placed)
}

/// Where the new Run would run if it were created now, as
/// [`assign_new_run`]; nothing is reserved for it.
pub(crate) async fn would_assign_new_run(
    runs: &Runs,
    new: NewRun<'_>,
    floor: &UnderFloor,
) -> Result<Assigned, AssignmentRefusal> {
    let request = new.request(runs).await;
    let placed = floor.preview(runs.runners(), request, new.root).await;
    assigned(placed)
}

fn assigned(placed: Result<Placed, String>) -> Result<Assigned, AssignmentRefusal> {
    match placed.map_err(|why| AssignmentRefusal::new("not_asked", why))? {
        Placed::On(affectation) => Ok(Assigned {
            runner: affectation.runner,
            name: affectation.name,
            waits: false,
        }),
        Placed::Waits(_) => Ok(Assigned {
            waits: true,
            ..Assigned::default()
        }),
        Placed::Refused(refusal) => Err(refusal),
    }
}
