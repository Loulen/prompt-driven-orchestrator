//! The sessions a Runner probes with its heartbeat, each with the launch
//! that created it: a beat reads tmux over several calls, and a session
//! stopped then launched again meanwhile, under the same name, is another
//! one (CORE-727).

use std::collections::HashMap;

/// The sessions launched here, each with the number of its last launch.
#[derive(Debug, Default)]
pub(crate) struct ProbedSessions {
    launches: HashMap<String, u64>,
    last: u64,
}

impl ProbedSessions {
    /// `session` was just created: probed from now on.
    pub fn launched(&mut self, session: &str) {
        self.last += 1;
        self.launches.insert(session.to_string(), self.last);
    }

    /// `session` is no longer probed.
    pub fn remove(&mut self, session: &str) {
        self.launches.remove(session);
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.launches.keys()
    }

    /// The sessions as they are now, for [`Self::launched_since`].
    pub fn seen(&self) -> HashMap<String, u64> {
        self.launches.clone()
    }

    /// Whether `session` was launched again since `seen`.
    pub fn launched_since(&self, session: &str, seen: &HashMap<String, u64>) -> bool {
        self.launches
            .get(session)
            .is_some_and(|now| seen.get(session) != Some(now))
    }
}
