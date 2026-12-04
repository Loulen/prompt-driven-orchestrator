//! The sessions of a Run, as the registry routes them: the Run a session
//! belongs to, and the terminal of a session on a provided Runner.

use pdo_session::application::ports::{RemoteTerminal, RemoteTerminals};
use pdo_session::domain::names::{parse_session_name, ParsedSession};

use super::RunnerRegistry;

/// The Run a session belongs to: a node's, a Pipeline Manager's, a Run
/// shell's. `None` for the sessions outside any Run.
pub fn run_of_session(session: &str) -> Option<String> {
    match parse_session_name(session)? {
        ParsedSession::NodeRun { run_id, .. }
        | ParsedSession::Manager { run_id }
        | ParsedSession::Shell { run_id } => Some(run_id),
        _ => None,
    }
}

impl RemoteTerminals for RunnerRegistry {
    fn open(&self, session: &str, cols: u16, rows: u16) -> Option<RemoteTerminal> {
        let run = run_of_session(session)?;
        self.provided_for(&run)?.open_terminal(session, cols, rows)
    }
}
