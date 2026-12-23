//! The *Sessions en lancement* (CORE-506, CORE-679): a Tentative whose launch
//! is reserved (its `NodeStarted`) or sent, and not answered yet. Its session
//! may not exist yet: the liveness sweep takes it for alive until the launch
//! answers, the daemon stops it, or its bound passes. Every Runner keeps it,
//! the embedded one as a provided one.

use std::collections::HashMap;
use std::time::Instant;

/// A launch not answered yet.
#[derive(Debug, Clone, Copy)]
struct InLaunch {
    /// Past it, the launch is taken as lost (failed, or never sent).
    until: Instant,
    stopped: bool,
}

/// The Tentatives (a session and its attempt) in launch. The Tentatives of
/// one iteration share their session's name: each is told apart by its
/// attempt.
#[derive(Debug, Default)]
pub struct SessionsInLaunch {
    launching: HashMap<(String, u32), InLaunch>,
}

impl SessionsInLaunch {
    /// The launch of Tentative `attempt` of `session` is reserved or sent,
    /// until `until` at most. Marked again, it keeps whether it was stopped.
    pub fn mark(&mut self, session: &str, attempt: u32, until: Instant) {
        self.launching
            .entry((session.to_string(), attempt))
            .and_modify(|launch| launch.until = until)
            .or_insert(InLaunch {
                until,
                stopped: false,
            });
    }

    /// The launch of Tentative `attempt` of `session` answered: no longer in
    /// launch. Whether the daemon stopped it meanwhile. Another Tentative
    /// still in launch stays so.
    pub fn answered(&mut self, session: &str, attempt: u32) -> bool {
        self.launching
            .remove(&(session.to_string(), attempt))
            .is_some_and(|launch| launch.stopped)
    }

    /// The daemon stopped `session`, whatever Tentative it runs: every one in
    /// launch is stopped.
    pub fn stop_session(&mut self, session: &str) {
        for ((name, _), launch) in self.launching.iter_mut() {
            if name == session {
                launch.stopped = true;
            }
        }
    }

    /// The daemon stopped `session` because it ran Tentative `attempt`: a
    /// later Tentative in launch is not.
    pub fn stop_tentative(&mut self, session: &str, attempt: u32) {
        if let Some(launch) = self.launching.get_mut(&(session.to_string(), attempt)) {
            launch.stopped = true;
        }
    }

    /// Whether a Tentative of `session` is in launch at `now`, not stopped.
    pub fn in_launch(&self, session: &str, now: Instant) -> bool {
        self.launching
            .iter()
            .any(|((name, _), launch)| name == session && !launch.stopped && now < launch.until)
    }

    /// Forget the launches whose bound passed at `now`.
    pub fn expire(&mut self, now: Instant) {
        self.launching.retain(|_, launch| now < launch.until);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn a_marked_session_is_in_launch_until_its_bound() {
        let mut marks = SessionsInLaunch::default();
        let t0 = Instant::now();
        marks.mark("s", 1, t0 + secs(60));
        assert!(marks.in_launch("s", t0));
        assert!(!marks.in_launch("other", t0));
        assert!(!marks.in_launch("s", t0 + secs(61)));
        marks.expire(t0 + secs(61));
        assert!(!marks.answered("s", 1));
    }

    #[test]
    fn the_answer_lifts_the_mark() {
        let mut marks = SessionsInLaunch::default();
        let t0 = Instant::now();
        marks.mark("s", 1, t0 + secs(60));
        assert!(!marks.answered("s", 1));
        assert!(!marks.in_launch("s", t0));
    }

    #[test]
    fn a_stopped_session_is_no_longer_in_launch_and_its_answer_says_so() {
        let mut marks = SessionsInLaunch::default();
        let t0 = Instant::now();
        marks.mark("s", 1, t0 + secs(60));
        marks.stop_session("s");
        assert!(!marks.in_launch("s", t0));
        // Marked again (the send of the launch): still stopped.
        marks.mark("s", 1, t0 + secs(60));
        assert!(!marks.in_launch("s", t0));
        assert!(marks.answered("s", 1));
    }

    #[test]
    fn stopping_one_tentative_leaves_a_later_one_in_launch() {
        let mut marks = SessionsInLaunch::default();
        let t0 = Instant::now();
        marks.mark("s", 1, t0 + secs(60));
        marks.mark("s", 2, t0 + secs(60));
        marks.stop_tentative("s", 1);
        assert!(marks.in_launch("s", t0));
        assert!(marks.answered("s", 1));
        assert!(!marks.answered("s", 2));
        assert!(!marks.in_launch("s", t0));
    }
}
