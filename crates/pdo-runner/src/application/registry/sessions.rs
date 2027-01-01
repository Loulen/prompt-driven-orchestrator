//! The sessions of a Run, as the registry routes them: the Run a session
//! belongs to, the terminal of a session on a provided Runner, and whether a
//! session is still in launch.

use pdo_session::application::ports::{RemoteTerminal, RemoteTerminals};
use pdo_session::domain::names::parse_session_name;

use super::RunnerRegistry;
use crate::application::sessions::Sessions;

/// The Run a session belongs to: a node's, a Pipeline Manager's, a Run
/// shell's. `None` for a name PDO does not give.
pub fn run_of_session(session: &str) -> Option<String> {
    Some(parse_session_name(session)?.run_id().to_string())
}

impl RemoteTerminals for RunnerRegistry {
    fn open(&self, session: &str, cols: u16, rows: u16) -> Option<RemoteTerminal> {
        let run = run_of_session(session)?;
        self.provided_for(&run)?.open_terminal(session, cols, rows)
    }

    fn in_launch(&self, session: &str) -> bool {
        self.session_in_launch(session)
    }
}
