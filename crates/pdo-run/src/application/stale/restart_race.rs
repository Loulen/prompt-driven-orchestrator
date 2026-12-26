//! A session found dead by a sweep whose snapshot predates a restart of the same
//! iteration. `restart_node` kills the session, appends a new `NodeStarted`, then
//! spawns a session under the very same name: the death the sweep saw is the
//! restart's own kill. Acting on it would interrupt the restarted iteration and
//! reap — kill — its new session.

use crate::application::events::load_events;
use crate::domain::event::{Event, EventKind};
use crate::Runs;

fn started(events: &[Event], node_id: &str, iter: i64) -> usize {
    events
        .iter()
        .filter(|e| {
            e.kind == EventKind::NodeStarted
                && e.node_id.as_deref() == Some(node_id)
                && e.iter == Some(iter)
        })
        .count()
}

/// Whether `(node_id, iter)` was started again in `fresh` since `snapshot`.
pub(super) fn restarted_since(
    snapshot: &[Event],
    fresh: &[Event],
    node_id: &str,
    iter: i64,
) -> bool {
    started(fresh, node_id, iter) > started(snapshot, node_id, iter)
}

/// [`restarted_since`] against the log as it is now. A log that cannot be read
/// changes nothing: the sweep acts on its snapshot, as before.
pub(super) async fn restarted_since_snapshot(
    runs: &Runs,
    snapshot: &[Event],
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> bool {
    load_events(runs, run_id)
        .await
        .is_ok_and(|fresh| restarted_since(snapshot, &fresh, node_id, iter))
}
