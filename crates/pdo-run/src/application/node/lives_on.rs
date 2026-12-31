//! Whether the session of a Tentative still lives, asked before the Tentative
//! is entered again: a re-attach is a resume only when that session is dead
//! (ADR-0113 §6), and the trace it leaves says which.

use pdo_runner::AttemptKey;

use crate::Runs;

/// Whether `session`, of Tentative `key`, still lives. Unless the daemon knows
/// it dead or launches it now, its Runner is asked: until the first report on a
/// link, a session is neither known to live nor known dead (CORE-737). A
/// Runner that cannot answer counts it alive: unknown is never a death.
///
/// It may wait for that answer: never under the admission lock.
pub(crate) fn lives_on(state: &Runs, key: &AttemptKey, session: &str) -> bool {
    let runner = state.runner();
    if runner.session_dead(session) {
        return false;
    }
    runner.session_in_launch(session)
        || runner
            .inventory(&[(key.clone(), session.to_string())])
            .iter()
            .any(|attempt| attempt.session_alive)
}
