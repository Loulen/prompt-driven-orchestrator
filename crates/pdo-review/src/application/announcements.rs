//! The comments being sent, announced before they are recorded (CORE-696): a
//! sending starts the manager, then records its comments, so that a refused
//! start leaves the drafts intact. A reply or a decision quicker than that
//! record waits for the end of the announcement instead of being refused.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use tokio::sync::watch;

/// The longest a reply or a decision waits for its comment to be recorded.
const RECORD_WAIT: Duration = Duration::from_secs(5);

/// The ids each Run is sending. One entry per Run: its sendings go one at a
/// time ([`SendingTurns`](super::sending_turns::SendingTurns)).
#[derive(Default)]
pub(crate) struct Announcements(Mutex<HashMap<String, Sending>>);

struct Sending {
    ids: Vec<String>,
    /// Closes with the announcement.
    ended: watch::Receiver<()>,
}

/// The announcement of a sending, ended when it drops: recorded, refused or
/// cancelled alike.
pub(crate) struct Announcement<'a> {
    announcements: &'a Announcements,
    run_id: String,
    /// Dropped after the entry is gone, which wakes the waiters.
    _ends: watch::Sender<()>,
}

impl Announcements {
    /// Announce that `run_id` is sending `ids`, until the guard drops.
    pub(crate) fn announce(&self, run_id: &str, ids: Vec<String>) -> Announcement<'_> {
        let (ends, ended) = watch::channel(());
        self.sendings()
            .insert(run_id.to_string(), Sending { ids, ended });
        Announcement {
            announcements: self,
            run_id: run_id.to_string(),
            _ends: ends,
        }
    }

    /// Wait until `comment_id` is no longer being sent on `run_id`,
    /// [`RECORD_WAIT`] at most. An id nobody is sending does not wait.
    pub(crate) async fn settled(&self, run_id: &str, comment_id: &str) {
        let ended = self
            .sendings()
            .get(run_id)
            .filter(|sending| sending.ids.iter().any(|id| id == comment_id))
            .map(|sending| sending.ended.clone());
        if let Some(mut ended) = ended {
            // Nothing is ever sent: `changed` returns when the sender drops.
            let _ = tokio::time::timeout(RECORD_WAIT, ended.changed()).await;
        }
    }

    fn sendings(&self) -> MutexGuard<'_, HashMap<String, Sending>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Announcement<'_> {
    fn drop(&mut self) {
        self.announcements.sendings().remove(&self.run_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::{timeout, Instant};

    #[tokio::test(start_paused = true)]
    async fn an_id_announced_on_another_run_does_not_wait() {
        let announcements = Announcements::default();
        let _sending = announcements.announce("r1", vec!["rc-001".into()]);
        let before = Instant::now();
        announcements.settled("r2", "rc-001").await;
        assert_eq!(before.elapsed(), Duration::ZERO);
    }

    #[tokio::test(start_paused = true)]
    async fn the_end_of_an_announcement_wakes_its_waiters_and_forgets_it() {
        let announcements = Announcements::default();
        let sending = announcements.announce("r1", vec!["rc-001".into(), "rc-002".into()]);
        let soon = Duration::from_millis(50);
        let mut first = std::pin::pin!(announcements.settled("r1", "rc-001"));
        let mut second = std::pin::pin!(announcements.settled("r1", "rc-002"));
        assert!(timeout(soon, &mut first).await.is_err());
        assert!(timeout(soon, &mut second).await.is_err());
        let ended = Instant::now();
        drop(sending);
        first.await;
        second.await;
        assert_eq!(ended.elapsed(), Duration::ZERO);
        assert!(announcements.sendings().is_empty());
    }
}
