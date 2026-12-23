//! The embedded Runner's *Sessions en lancement* (CORE-679): a session whose
//! launch the decision side reserved ([`crate::application::Runner::expect_launch`])
//! is alive for the sweep while tmux creates it, until the launch answers,
//! the daemon stops it, or [`EMBEDDED_LAUNCH_BOUND`] passes. In memory only:
//! the mark dies with the daemon, and boot recovery judges on tmux.

use std::sync::MutexGuard;
use std::time::{Duration, Instant};

use super::EmbeddedRunner;
use crate::domain::guarantees::SessionsInLaunch;

/// How long a reservation keeps its session in launch at most: two sweep
/// ticks, far above any real `tmux new-session`. It bounds a reservation
/// never followed by its launch (a spawn that aborts before it).
pub const EMBEDDED_LAUNCH_BOUND: Duration = Duration::from_secs(60);

impl EmbeddedRunner {
    pub(super) fn in_launch(&self) -> MutexGuard<'_, SessionsInLaunch> {
        self.in_launch.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Tentative `attempt` of `session` is about to be reserved then launched.
    pub(super) fn mark_in_launch(&self, session: &str, attempt: u32) {
        self.in_launch()
            .mark(session, attempt, Instant::now() + EMBEDDED_LAUNCH_BOUND);
    }

    /// Whether a Tentative of `session` is in launch now, not stopped.
    pub(super) fn session_in_launch(&self, session: &str) -> bool {
        self.in_launch().in_launch(session, Instant::now())
    }

    /// The launch of Tentative `attempt` of `session` starts: its mark is
    /// lifted when the returned guard drops, on every exit of the launch
    /// (success, refusal, failure, an early `?` or a panic). A failed launch
    /// is then judged on tmux alone.
    pub(super) fn answer_on_drop<'a>(&'a self, session: &'a str, attempt: u32) -> AnswerOnDrop<'a> {
        AnswerOnDrop {
            runner: self,
            session,
            attempt,
        }
    }
}

/// Lifts the mark of a launch when the launch returns.
pub(super) struct AnswerOnDrop<'a> {
    runner: &'a EmbeddedRunner,
    session: &'a str,
    attempt: u32,
}

impl Drop for AnswerOnDrop<'_> {
    fn drop(&mut self) {
        let mut marks = self.runner.in_launch();
        marks.answered(self.session, self.attempt);
        marks.expire(Instant::now());
    }
}
