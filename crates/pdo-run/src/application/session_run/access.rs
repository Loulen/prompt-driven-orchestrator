//! What a Run de session is asked about: its reads are those of its session,
//! in its Projet, and nothing else is done to it as a Run — its extension and
//! its terminal drive it.

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_session::domain::names::session_run_session_name;

use crate::application::operations::run_of;
use crate::Runs;

/// Why a gesture on a Run is refused on a Run de session.
const DRIVEN_BY_ITS_SESSION: &str = "this run executes a session: it is driven from its session, \
     which its extension opens, relaunches and terminates";

/// Reading the session the Run `run_id` executes, in `projects`.
pub(crate) fn read_session<P: Into<String>>(
    run_id: &str,
    projects: impl IntoIterator<Item = P>,
) -> Operation {
    Operation::new(ResourceKind::Session, Verb::Read)
        .on(session_run_session_name(run_id))
        .in_projects(projects)
}

impl Runs {
    /// The Projets of the session the Run of `operation` executes; `None` when
    /// it executes none.
    fn session_projects_of(&self, operation: &Operation) -> Option<Vec<String>> {
        let record = self.session_runs.record(run_of(operation)?)?;
        Some(record.projects())
    }

    /// `operation` as it is asked: a read of a Run de session is the read of
    /// its session, any other in the Projets of its Run.
    pub(crate) async fn read_as_asked(&self, operation: Operation) -> Operation {
        match (run_of(&operation), self.session_projects_of(&operation)) {
            (Some(run_id), Some(projects)) => read_session(run_id, projects),
            _ => self.scoped(operation).await,
        }
    }

    /// Ask the extensions whether `actor` may run `operation`: every gesture
    /// of an actor does, never a transition of the scheduler (D10). An
    /// Operation on a Run or a node is asked in the Projets of its Run
    /// ([`Runs::scoped`]). A Run de session takes none but the reads.
    pub async fn authorize(&self, actor: &Actor, operation: &Operation) -> Result<(), Denied> {
        let operation = if operation.verb == Verb::Read {
            self.read_as_asked(operation.clone()).await
        } else if self.session_projects_of(operation).is_some() {
            return Err(Denied::new(DRIVEN_BY_ITS_SESSION).saying(DRIVEN_BY_ITS_SESSION));
        } else {
            self.scoped(operation.clone()).await
        };
        authorize(self.extensions(), actor, &operation)
    }
}
