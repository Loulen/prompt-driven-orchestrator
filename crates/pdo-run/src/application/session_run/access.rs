//! What a Run de session is asked about: its reads are those of its session,
//! in its Projet, as are its Mise de côté and the resume that follows; nothing
//! else is done to it as a Run: its extension and its terminal drive it.

use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_session::application::hosted::{RESUME, SET_ASIDE};
use pdo_session::application::pilot_guard::authorize_guard;
use pdo_session::domain::hosted::HostedRecord;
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

/// The gesture on the session of `record` that `operation`, on its Run, is:
/// setting it aside, or resuming it once it is.
fn gesture_on_session(record: &HostedRecord, operation: &Operation) -> Option<Operation> {
    let Verb::Action(action) = &operation.verb else {
        return None;
    };
    let action = match (&operation.resource, action.as_str()) {
        (ResourceKind::Run, SET_ASIDE) => SET_ASIDE,
        (ResourceKind::Run, "resume_run") if record.is_set_aside() => RESUME,
        _ => return None,
    };
    Some(
        Operation::new(ResourceKind::Session, Verb::Action(action.into()))
            .on(record.id())
            .in_projects(record.projects()),
    )
}

impl Runs {
    /// The record of the session the Run of `operation` executes; `None` when
    /// it executes none.
    fn session_of(&self, operation: &Operation) -> Option<HostedRecord> {
        self.session_runs.record(run_of(operation)?)
    }

    /// The Projets of the session the Run of `operation` executes; `None` when
    /// it executes none.
    fn session_projects_of(&self, operation: &Operation) -> Option<Vec<String>> {
        Some(self.session_of(operation)?.projects())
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
    /// ([`Runs::scoped`]). A Run de session takes none but the reads, its Mise
    /// de côté and its resume, asked on its session after its Garde de
    /// pilotage.
    pub async fn authorize(&self, actor: &Actor, operation: &Operation) -> Result<(), Denied> {
        let operation = if operation.verb == Verb::Read {
            self.read_as_asked(operation.clone()).await
        } else if let Some(record) = self.session_of(operation) {
            let Some(gesture) = gesture_on_session(&record, operation) else {
                return Err(Denied::new(DRIVEN_BY_ITS_SESSION).saying(DRIVEN_BY_ITS_SESSION));
            };
            let guard = record.session.pilot_guard.as_ref();
            authorize_guard(self.extensions(), actor, guard)?;
            gesture
        } else {
            self.scoped(operation.clone()).await
        };
        authorize(self.extensions(), actor, &operation)
    }
}
