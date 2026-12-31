//! What a Run de session is asked about: its reads are those of its session,
//! in its Projet, and its housekeeping (its archive, the purge of its caches,
//! its forgetting) is the forgetting of its session. Nothing else is done to
//! it as a Run: its extension and its terminal drive it.

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_session::domain::hosted::FORGET;
use pdo_session::domain::names::session_run_session_name;

use crate::application::operations::run_of;
use crate::Runs;

/// Why a gesture on a Run is refused on a Run de session.
const DRIVEN_BY_ITS_SESSION: &str = "this run executes a session: it is driven from its session, \
     which its extension opens, relaunches and terminates";

/// Why a live Run de session is not archived: its archive would stop its agent.
pub(crate) const NOT_ENDED: &str = "the session is not ended: terminate it first";

/// Reading the session the Run `run_id` executes, in `projects`.
pub(crate) fn read_session<P: Into<String>>(
    run_id: &str,
    projects: impl IntoIterator<Item = P>,
) -> Operation {
    Operation::new(ResourceKind::Session, Verb::Read)
        .on(session_run_session_name(run_id))
        .in_projects(projects)
}

/// Whether `operation` keeps house: what is left to do to an ended Run, its
/// folders and its log.
fn keeps_house(operation: &Operation) -> bool {
    operation.resource == ResourceKind::Run
        && match &operation.verb {
            Verb::Delete => true,
            Verb::Action(action) => action == "cleanup_run" || action == "purge_caches",
            _ => false,
        }
}

impl Runs {
    /// `operation` as it is asked, in the Projets of its Run
    /// ([`Runs::scoped`]). On a Run de session, a read is the read of its
    /// session and its housekeeping the forgetting of its session; any other
    /// gesture is refused, whoever makes it.
    pub async fn as_asked(&self, operation: Operation) -> Result<Operation, Denied> {
        let session = run_of(&operation)
            .and_then(|run_id| Some((run_id, self.session_runs.projects_of(run_id)?)));
        let Some((run_id, projects)) = session else {
            return Ok(self.scoped(operation).await);
        };
        if operation.verb == Verb::Read {
            return Ok(read_session(run_id, projects));
        }
        if keeps_house(&operation) {
            let forget = Operation::new(ResourceKind::Session, Verb::Action(FORGET.into()));
            let session = session_run_session_name(run_id);
            return Ok(forget.on(session).in_projects(projects));
        }
        Err(Denied::new(DRIVEN_BY_ITS_SESSION).saying(DRIVEN_BY_ITS_SESSION))
    }

    /// Ask the extensions whether `actor` may run `operation`: every gesture
    /// of an actor does, never a transition of the scheduler (D10). An
    /// Operation on a Run or a node is asked in the Projets of its Run, and
    /// one on a Run de session as [`Runs::as_asked`] says.
    pub async fn authorize(&self, actor: &Actor, operation: &Operation) -> Result<(), Denied> {
        let operation = self.as_asked(operation.clone()).await?;
        authorize(self.extensions(), actor, &operation)
    }

    /// Whether the Run `run_id` executes a session that is not ended.
    pub(crate) fn executes_a_live_session(&self, run_id: &str) -> bool {
        let record = self.session_runs.record(run_id);
        record.is_some_and(|record| record.is_live())
    }
}
