//! What a session's Operations are asked on: in the Projets of its Run, or as
//! the record of a Session hébergée says, with its Garde de pilotage.

use std::sync::Arc;

use pdo_kernel::{Operation, Place, Verb};

use super::HostedRegistry;
use crate::application::ports::{BoxFuture, RunProjects};

/// The Projets of the Runs, and those of the Sessions hébergées by their
/// record.
pub(crate) struct WithHosted {
    pub(crate) runs: Arc<dyn RunProjects>,
    pub(crate) hosted: Arc<HostedRegistry>,
}

impl RunProjects for WithHosted {
    fn projects_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Vec<String>> {
        self.runs.projects_of_run(run_id)
    }

    fn shell_place_of_run<'a>(&'a self, run_id: &'a str) -> BoxFuture<'a, Option<Place>> {
        self.runs.shell_place_of_run(run_id)
    }

    fn operation_on_hosted(&self, session: &str, verb: Verb) -> Operation {
        self.hosted.operation_on(session, verb)
    }

    fn pilot_guard_of_hosted(&self, session: &str) -> Option<Operation> {
        self.hosted.pilot_guard_of(session)
    }
}
