//! The write of the end of a Run: held against the launches and the pauses, the
//! stops of what is at work recorded first, their sessions reaped once released.

use tracing::{error, warn};

use crate::application::events::{append_event, reload_run_state};
use crate::application::node::stop_at_work::{reap_stopped, record_stops};
use crate::application::run_locks::EndHeld;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::RunState;
use crate::Runs;

/// `Runs::hold_end`, and what the end written under it cuts. To
/// [`release`](Self::release): dropped, it leaves the sessions it cut alive.
pub(super) struct HeldEnd<'a> {
    pub state: &'a Runs,
    held: EndHeld<'a>,
    run: Option<RunState>,
    stopped: Vec<(String, i64)>,
}

impl<'a> HeldEnd<'a> {
    pub async fn hold(state: &'a Runs) -> Self {
        HeldEnd {
            state,
            held: state.hold_end().await,
            run: None,
            stopped: Vec::new(),
        }
    }

    /// Record the stop of what is at work in `run`, just read. A stop the log
    /// refuses never holds the end back.
    pub async fn stop_at_work(&mut self, run: &RunState, reason: &str) {
        if let Err(e) = record_stops(self.state, run, reason, &mut self.stopped).await {
            let run_id = &run.run_id;
            error!("run {run_id}: ended with a node left at work: {e:#}");
        }
        self.run = Some(run.clone());
    }

    /// Append the end of a Run just read as not over yet, the stops of what is
    /// at work first. Read again for them: a node completes without this lock,
    /// and what it finished is not cut. An unreadable log holds no end back.
    /// Returns whether the log holds it: the transition guard may still refuse a
    /// `RunCompleted`, and the end-of-Run work must not follow.
    pub async fn write(
        &mut self,
        run_id: &str,
        kind: EventKind,
        payload: Option<serde_json::Value>,
    ) -> bool {
        if let Some((_, run)) = reload_run_state(self.state, run_id).await {
            self.stop_at_work(&run, cut_by(&kind)).await;
        }
        let end = Event {
            id: None,
            run_id: run_id.to_string(),
            ts: pdo_kernel::clock::now_iso(),
            kind,
            node_id: None,
            iter: None,
            payload,
        };
        match append_event(self.state, &end).await {
            Ok(_) => true,
            Err(e) => {
                warn!("run {run_id} not ended ({:?}): {e:#}", end.kind);
                false
            }
        }
    }

    /// Let the launches and the pauses go on, then reap what was stopped, the
    /// end written or not: on a provided Runner, a kill waits for a launch in
    /// progress.
    pub fn release(self) {
        drop(self.held);
        if let Some(run) = &self.run {
            reap_stopped(self.state, run, &self.stopped);
        }
    }
}

/// Why a node was stopped by the end of its Run ([`super::run_end`] says it for
/// a halt).
fn cut_by(end: &EventKind) -> &'static str {
    match end {
        EventKind::RunCompleted => "the Run completed while this node was at work",
        EventKind::RunSkipped => "the Run was skipped while this node was at work",
        _ => "the Run failed while this node was at work",
    }
}
