//! The Pipeline Manager's sessions, observed through the Runner (CORE-387): one
//! liveness probe per read.

use std::sync::Arc;

use pdo_runner::Runner;
use pdo_session::domain::names::manager_session_name;

use crate::application::ports::ManagerSessions;

pub struct RunnerManagerSessions(pub Arc<dyn Runner>);

impl ManagerSessions for RunnerManagerSessions {
    fn exists(&self, run_id: &str) -> bool {
        self.0.session_alive(&manager_session_name(run_id))
    }
}
