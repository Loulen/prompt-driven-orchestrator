//! The **Drain** of a provided Runner (ADR-0133): no Run is placed there any
//! more, each of its Runs is set aside, a node at work given a delay to end
//! its turn, then cut and resumed at once elsewhere. Its provider asks for it
//! (`Host::drain_runner`), or the Runner itself on its stop signal.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use pdo_extension_api::{
    DrainCause, DrainReport, RunnerDrain, RunnerId, SetAsideRefusal, SetAsideRequest,
    SET_ASIDE_FAILED, SET_ASIDE_MAX_TURN_DELAY, SET_ASIDE_NODE_WORKING, SET_ASIDE_NOT_LIVE,
    SET_ASIDE_RUN_NOT_FOUND,
};
use tracing::{info, warn};

use super::resume::ResumeCause;
use crate::application::node::launch::node_run_isolation;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::RunState;
use crate::Runs;

/// How a Run left a Runner that drains.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Left {
    SetAside,
    Cut,
    Moved,
    Ended,
    Stayed(SetAsideRefusal),
}

impl Runs {
    /// Drain `runner`: its provider told it drains, each of its Runs set
    /// aside (a node at work given `turn_delay`, then cut and resumed at once
    /// elsewhere), then its provider and the Runner told it is drained. On
    /// the Runner's stop signal (`DrainCause::Signal`), no Run is placed
    /// there until a new Instance of it links, or it is lost; asked, the
    /// Runner takes Runs again after.
    pub async fn drain_runner(
        self: &Arc<Self>,
        runner: &RunnerId,
        turn_delay: Duration,
        cause: DrainCause,
    ) -> DrainReport {
        let turn_delay = turn_delay.min(SET_ASIDE_MAX_TURN_DELAY);
        self.runners().start_drain(runner, cause);
        let runs = self.runners().runs_on(runner);
        let name = self.runners().name_of(runner);
        info!(
            "Runner `{name}` drains ({cause:?}): {} Run(s), {}s for a node at work to end its turn",
            runs.len(),
            turn_delay.as_secs()
        );
        let drain = RunnerDrain::new(cause, SystemTime::now() + turn_delay, runs.clone());
        let (runners, id) = (self.runners().clone(), runner.clone());
        let _ = tokio::task::spawn_blocking(move || runners.tell_draining(&id, &drain)).await;

        let tasks: Vec<_> = runs
            .into_iter()
            .map(|run_id| {
                let runs = self.clone();
                tokio::spawn(async move {
                    let left = runs.drain_run(&run_id, turn_delay).await;
                    (run_id, left)
                })
            })
            .collect();
        let mut report = DrainReport::default();
        for task in tasks {
            let Ok((run_id, left)) = task.await else {
                continue;
            };
            match left {
                Left::SetAside => report.set_aside.push(run_id),
                Left::Cut => report.cut.push(run_id),
                Left::Moved => report.moved.push(run_id),
                Left::Ended => report.ended.push(run_id),
                Left::Stayed(refusal) => {
                    warn!("run {run_id} stays on the Runner `{name}` that drains: {refusal}");
                    report.stayed.push((run_id, refusal));
                }
            }
        }
        info!(
            "Runner `{name}` drained: {} set aside, {} cut and resumed, {} moved, {} ended, {} stayed",
            report.set_aside.len(),
            report.cut.len(),
            report.moved.len(),
            report.ended.len(),
            report.stayed.len()
        );
        let (runners, id, told) = (self.runners().clone(), runner.clone(), report.clone());
        let _ = tokio::task::spawn_blocking(move || runners.end_drain(&id, cause, &told)).await;
        let walker = self.clone();
        tokio::spawn(async move { walker.walk_waiting_runs().await });
        report
    }

    /// A Run set aside between two nodes (a Drain): the Point de reprise of
    /// the last node done in its worktree pushed, so its next node starts
    /// from that work wherever the Run moves.
    pub(super) async fn carry_last_done(
        &self,
        events: &[Event],
        run: &RunState,
    ) -> Result<(), SetAsideRefusal> {
        let Some((node_id, iter)) = events
            .iter()
            .rev()
            .filter(|e| e.kind == EventKind::NodeCompleted)
            .filter_map(|e| Some((e.node_id.clone()?, e.iter.unwrap_or(1))))
            .find(|(node, iter)| !node_run_isolation(events, run, node, *iter))
        else {
            return Ok(());
        };
        match crate::application::resume_point::push_now(self, events, run, &node_id, iter).await {
            Ok(commit) => {
                let commit = commit.as_deref().unwrap_or("(none kept)");
                info!(
                    "run {}: {node_id}'s Point de reprise {commit} carries its work",
                    run.run_id
                );
                Ok(())
            }
            Err(e) => Err(SetAsideRefusal::new(
                SET_ASIDE_FAILED,
                format!("the Point de reprise of the node {node_id} was not pushed: {e:#}"),
            )
            .on_node(node_id)),
        }
    }

    /// Set `run_id` aside for the Drain of its Runner; a node cut at work,
    /// or a Run between two nodes, resumes at once elsewhere.
    async fn drain_run(self: &Arc<Self>, run_id: &str, turn_delay: Duration) -> Left {
        let deadline = std::time::Instant::now() + turn_delay;
        let done = loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let request = SetAsideRequest::new(run_id).with_turn_delay(Some(left));
            match self.set_aside_with(&request, true).await {
                Ok(done) => break done,
                Err(refusal)
                    if refusal.code == SET_ASIDE_NOT_LIVE
                        || refusal.code == SET_ASIDE_RUN_NOT_FOUND =>
                {
                    return Left::Ended
                }
                // Answered while it was being set aside, or between two nodes:
                // asked again until the deadline, then cut.
                Err(refusal)
                    if refusal.code == SET_ASIDE_NODE_WORKING
                        && std::time::Instant::now() < deadline + Duration::from_secs(5) =>
                {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(refusal) => return Left::Stayed(refusal),
            }
        };
        let left = match (done.cut.is_empty(), done.nodes.is_empty()) {
            (true, false) => return Left::SetAside,
            (true, true) => Left::Moved,
            (false, _) => Left::Cut,
        };
        info!(
            "run {run_id}: {} by the Drain, resumed at once",
            match left {
                Left::Moved => "between two nodes".to_string(),
                _ => format!("{} cut at work", done.cut.join(", ")),
            }
        );
        match Box::pin(self.ask_resume(run_id, ResumeCause::Drain)).await {
            Ok(Some(resumption)) if resumption.refusal.is_some() => warn!(
                "run {run_id}: its Reprise after the Drain was refused: {}",
                resumption.refusal.unwrap_or_default()
            ),
            Ok(_) => {}
            Err(e) => warn!("run {run_id}: its Reprise after the Drain was not asked: {e}"),
        }
        left
    }
}

impl Runs {
    /// Just after an Affectation was overruled because its Runner drains,
    /// a walk of the waiting Runs waits for the end of the pause
    /// ([`pdo_runner::application::registry::DRAIN_WALK_PAUSE`]): one walk
    /// then, for every signal meanwhile. `true` when the walk is put off.
    pub(crate) fn walk_after_the_drain_pause(self: &Arc<Self>) -> bool {
        let Some(pause) = self.runners().drain_walk_pause() else {
            return false;
        };
        if self.runners().put_off_walk() {
            let runs = self.clone();
            tokio::spawn(async move {
                let mut pause = pause;
                loop {
                    tokio::time::sleep(pause).await;
                    match runs.runners().drain_walk_pause() {
                        Some(more) => pause = more,
                        None => break,
                    }
                }
                runs.runners().walk_goes();
                runs.walk_now().await
            });
        }
        true
    }
}
