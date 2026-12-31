//! The creations a stop of the daemon cut (CORE-776): a Run whose
//! `RunStarted` is written and none of whose nodes ever started, or only
//! reserved its session ([`super::unopened_start`]), whoever created it. The
//! next daemon finishes each one from where it stopped, on a detached task:
//! the extensions told, the Affectation asked, the container prepared, the
//! first nodes launched, or the Run failed with why.
//!
//! Never from the boot recovery, which launches nothing (ADR-0009) and leaves
//! these Runs alone: [`Runs::resume_cut_creations`] comes after it. A Run
//! already waiting for a Runner, or being prepared on one, has its own way
//! back (`run_queue`, `preparation`).
//!
//! [`StartsUnderWay`] names the Runs whose first nodes are being started, by
//! their creation or by its resumption: one of the two at a time, and the
//! stall sweep parks none of them meanwhile.

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pdo_extension_api::AssignmentRequest;
use pdo_kernel::attributes::ExtensionData;
use pdo_runner::application::registry::Placed;
use tracing::{error, info, warn};

use crate::application::affectation::{Assigned, UnderFloor};
use crate::application::create_run::freeze;
use crate::application::events::{
    emit_run_event, load_events, load_live_run_ids, reload_run_state,
};
use crate::application::paths::{effective_repo_root, resolve_run_pipeline_path};
use crate::application::run_queue::refused_sentence;
use crate::application::scheduler::node_completion::retry_waiting_nodes_of;
use crate::domain::cut_creation::{is_cut, is_placed, is_unfinished, waits_for_a_slot};
use crate::domain::event::{Event, EventKind};
use crate::domain::projection;
use crate::domain::state::{RunState, RunStatus};
use crate::Runs;

/// How long the resumption waits for the installed extensions to be back
/// before it goes on without them.
const EXTENSIONS_BACK: Duration = Duration::from_secs(60);

/// How long it waits for the Runner a Run was assigned to, asked once a second.
const RUNNER_BACK: Duration = Duration::from_secs(30);

/// Why a cut creation cannot go on: its own copy of the pipeline is not there.
const NO_PIPELINE: &str =
    "the daemon stopped while the Run was being created, before its pipeline was \
     copied: start it again";

/// How often a Run resumed by hand looks whether its resumption is over.
const FOLLOW: Duration = Duration::from_millis(200);

/// The Runs whose first nodes are being started.
#[derive(Clone, Default)]
pub(crate) struct StartsUnderWay {
    held: Arc<Mutex<HashSet<String>>>,
    /// Those the last stop cut, paused ones included: a Run paused before its
    /// creation was finished has it finished when it is resumed.
    cut: Arc<Mutex<HashSet<String>>>,
}

/// The start of a Run, held until its first nodes are launched.
pub(crate) struct Starting {
    all: StartsUnderWay,
    run_id: String,
}

impl StartsUnderWay {
    /// Hold the start of `run_id`; `None` while someone else does.
    pub(crate) fn hold(&self, run_id: &str) -> Option<Starting> {
        self.runs().insert(run_id.to_string()).then(|| Starting {
            all: self.clone(),
            run_id: run_id.to_string(),
        })
    }

    pub(crate) fn contains(&self, run_id: &str) -> bool {
        self.runs().contains(run_id)
    }

    fn runs(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.held.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cut(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.cut.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Starting {
    fn drop(&mut self) {
        self.all.runs().remove(&self.run_id);
    }
}

impl Runs {
    /// At the daemon's start, once the boot recovery is over and before
    /// anything is served: find the creations the previous stop cut, and
    /// finish them on a detached task, in order of creation. Returns once they
    /// are found: a Run created from now on is none of them.
    pub async fn resume_cut_creations(self: &Arc<Self>) {
        let live = match load_live_run_ids(self).await {
            Ok(ids) => ids,
            Err(e) => {
                warn!("the creations cut by the last stop could not be read: {e:#}");
                return;
            }
        };
        let mut cut: Vec<(String, Starting)> = Vec::new();
        for run_id in live {
            // Held before it is read: a creation under way holds its own.
            let Some(starting) = self.starts.hold(&run_id) else {
                continue;
            };
            let Ok(events) = load_events(self, &run_id).await else {
                continue;
            };
            let Some(run) = projection::project(&events) else {
                continue;
            };
            let reserved = !self.unopened_starts(&events, &run).is_empty();
            if reserved || is_unfinished(&events, &run) {
                self.starts.cut().insert(run_id.clone());
            }
            if reserved && run.status == RunStatus::Paused {
                // Its creation goes on once it is resumed.
                let runs = self.clone();
                tokio::spawn(async move {
                    runs.give_back_unopened(&run_id).await;
                    drop(starting);
                });
            } else if reserved || is_cut(&events, &run) {
                let created_at = events.first().map(|e| e.ts.clone()).unwrap_or_default();
                cut.push((created_at, starting));
            } else if waits_for_a_slot(&events, &run) {
                // The boot recovery of a nested daemon did not ask again.
                let runs = self.clone();
                tokio::spawn(async move {
                    let _advance = runs.begin_advance(&run_id).await;
                    retry_waiting_nodes_of(&runs, &run_id, &[]).await;
                });
            }
        }
        if cut.is_empty() {
            return;
        }
        cut.sort_by(|(at, a), (bt, b)| (at, &a.run_id).cmp(&(bt, &b.run_id)));
        let runs = self.clone();
        tokio::spawn(async move {
            let back = runs.extensions().started();
            if tokio::time::timeout(EXTENSIONS_BACK, back).await.is_err() {
                warn!("an installed extension is still starting: the cut creations go on");
            }
            for (_, starting) in cut {
                let (runs, run_id) = (runs.clone(), starting.run_id.clone());
                info!("run {run_id}: its creation was cut by the last stop, it goes on");
                // On its own task: a panic is this Run's alone.
                let done = tokio::spawn(async move { runs.finish_creation(starting).await });
                if let Err(e) = done.await {
                    error!("run {run_id}: its creation could not be finished: {e}");
                }
            }
        });
    }

    /// Finish the cut creation of the Run `starting` holds.
    async fn finish_creation(self: &Arc<Self>, starting: Starting) {
        let run_id = starting.run_id.clone();
        if !self.place_cut_creation(&run_id).await {
            return;
        }
        // Detached: the next Run does not wait for this one's Runner.
        let runs = self.clone();
        tokio::spawn(async move {
            runs.wait_for_its_runner(&run_id).await;
            if runs.give_back_unopened(&run_id).await {
                runs.start_placed(&run_id, Some(starting)).await;
            }
        });
    }

    /// Whether resuming `run` by hand is finishing the creation the last stop
    /// cut ([`Self::finish_when_free`]), not driving its nodes.
    pub(crate) fn resumes_a_cut_creation(&self, events: &[Event], run: &RunState) -> bool {
        self.starts.cut().contains(&run.run_id)
            && (is_unfinished(events, run) || !self.unopened_starts(events, run).is_empty())
    }

    /// Finish the cut creation of `run_id`, just resumed by hand, on a detached
    /// task: after the resumption under way, which may have seen it paused.
    pub(crate) fn finish_when_free(self: &Arc<Self>, run_id: &str) {
        let (runs, run_id) = (self.clone(), run_id.to_string());
        tokio::spawn(async move {
            let starting = loop {
                match runs.starts.hold(&run_id) {
                    Some(starting) => break starting,
                    None => tokio::time::sleep(FOLLOW).await,
                }
            };
            runs.finish_creation(starting).await;
        });
    }

    /// Bring the cut creation of `run_id` to its launch: the extensions told,
    /// its Affectation asked, unless its log says both were done. `false` when
    /// nothing is to launch now: it failed, waits for a Runner or is being
    /// prepared on one, or it stopped being a cut creation meanwhile.
    async fn place_cut_creation(self: &Arc<Self>, run_id: &str) -> bool {
        let Some((events, run)) = reload_run_state(self, run_id).await else {
            return false;
        };
        if !is_cut(&events, &run) && self.unopened_starts(&events, &run).is_empty() {
            return false;
        }
        if is_placed(&events) {
            return true;
        }
        // Maybe told already: the log does not say it, so once more.
        if let Some(actor) = &run.created_by {
            self.stamp_run(actor, run_id, &data_of(&events)).await;
        }
        match self.leads_nowhere(&run) {
            Some(reason) => {
                self.fail_cut(run_id, &reason).await;
                false
            }
            None => self.ask_cut_affectation(run_id, &run).await,
        }
    }

    /// Why nothing of `run` would ever start, as its creation checks it.
    fn leads_nowhere(&self, run: &RunState) -> Option<String> {
        let parsed = std::fs::read_to_string(resolve_run_pipeline_path(self, run))
            .ok()
            .and_then(|yaml| pdo_pipeline::domain::pipeline::parse_pipeline(&yaml).ok());
        match parsed {
            Some(parsed) => pdo_pipeline::domain::pipeline::start_leads_nowhere(&parsed.pipeline)
                .map(String::from),
            None => Some(NO_PIPELINE.to_string()),
        }
    }

    /// Ask where the Run goes, as its creation did, and act on the answer.
    /// `true` when it starts now, on the embedded Runner.
    async fn ask_cut_affectation(self: &Arc<Self>, run_id: &str, run: &RunState) -> bool {
        // A Run on a repository only has a folder elsewhere once it was given
        // to the embedded Runner: no provided one works there.
        if !run.place.no_repo && run.place.run_dir.is_some() {
            return true;
        }
        let repo = (!run.place.no_repo).then(|| effective_repo_root(self, run));
        let harnesses = crate::application::agent_chain::run_harnesses_of(self, run_id, run).await;
        let request = harnesses.asked_in(
            AssignmentRequest::new(run_id)
                .in_project(run.project_id.clone())
                .by(run.created_by.clone())
                .sandboxed(!run.sandbox.is_off()),
        );
        let floor = self.floor_of_waiting(run);
        let placed = {
            let (runners, floor) = (self.runners().clone(), floor.clone());
            let ask = move || floor.place(&runners, request, repo.as_deref());
            tokio::task::spawn_blocking(ask).await
        };
        match placed {
            Ok(Placed::On(affectation)) => match affectation.runner {
                Some(runner) => {
                    // Its preparation says when it is there (as at a creation).
                    self.runners().record(run_id, None);
                    let name = affectation.name.unwrap_or_else(|| runner.to_string());
                    self.begin_preparation(run_id, runner, name).await;
                    false
                }
                None => self.raise_cut(run_id, &floor).await,
            },
            Ok(Placed::Refused(refusal)) => {
                self.fail_cut(run_id, &refused_sentence(&refusal)).await;
                false
            }
            Ok(Placed::Waits(_)) => {
                self.queue_cut(run_id).await;
                false
            }
            Err(e) => {
                warn!("run {run_id}: its Affectation could not be asked, it waits: {e}");
                self.queue_cut(run_id).await;
                false
            }
        }
    }

    /// The Run goes on the embedded Runner, in the Sandbox an extension
    /// imposes there, if one does. `false` when it does not start.
    async fn raise_cut(&self, run_id: &str, floor: &UnderFloor) -> bool {
        let Some(imposed) = floor.raises() else {
            return true;
        };
        match freeze::raised(self, imposed).await {
            // Through the queue, whose departure records the Sandbox.
            Ok(sandbox) => {
                self.record_if_cut(run_id, EventKind::RunWaitingForRunner, None)
                    .await
                    && self
                        .leave_queue(run_id, &Assigned::default(), Some(&sandbox))
                        .await
            }
            Err((_, body)) => {
                let why = body["error"].as_str().unwrap_or("no Sandbox");
                self.fail_cut(run_id, why).await;
                false
            }
        }
    }

    /// No Runner has a place for the Run: it waits like any other.
    async fn queue_cut(self: &Arc<Self>, run_id: &str) {
        if self
            .record_if_cut(run_id, EventKind::RunWaitingForRunner, None)
            .await
        {
            info!("run {run_id} waits for a Runner");
            // A place freed meanwhile would have found it not waiting yet.
            let runs = self.clone();
            tokio::spawn(async move { runs.walk_waiting_runs().await });
        }
    }

    async fn fail_cut(&self, run_id: &str, reason: &str) {
        warn!("run {run_id}: its creation cannot go on: {reason}");
        let why = serde_json::json!({ "reason": reason });
        self.record_if_cut(run_id, EventKind::RunFailed, Some(why))
            .await;
    }

    /// Record `kind` on the Run unless it was paused, stopped or started
    /// meanwhile; whether it did. Its pause and its end are held back.
    async fn record_if_cut(
        &self,
        run_id: &str,
        kind: EventKind,
        payload: Option<serde_json::Value>,
    ) -> bool {
        let _held_back = self.hold_pause().await;
        let still = reload_run_state(self, run_id)
            .await
            .is_some_and(|(events, run)| is_cut(&events, &run));
        if still {
            emit_run_event(self, run_id, kind, payload).await;
        }
        still
    }

    /// Give the provided Runner of `run_id` the time to be back: its link
    /// closed with the previous daemon. Past [`RUNNER_BACK`] the launch says
    /// what it could not reach.
    async fn wait_for_its_runner(&self, run_id: &str) {
        let Some(runner) = self.runners().runner_of(run_id) else {
            return;
        };
        let deadline = tokio::time::Instant::now() + RUNNER_BACK;
        while tokio::time::Instant::now() < deadline {
            let (runners, id) = (self.runners().clone(), runner.clone());
            let reached = tokio::task::spawn_blocking(move || runners.reach_again(&id, &[])).await;
            let running = self.run_status(run_id).await == Some(RunStatus::Running);
            // Lost for good: the launch moves the Run elsewhere.
            let lost = self.runners().lost_runners().contains(&runner);
            if !running || lost || matches!(reached, Ok(Ok(()))) {
                return;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    async fn run_status(&self, run_id: &str) -> Option<RunStatus> {
        let (_, run) = reload_run_state(self, run_id).await?;
        Some(run.status)
    }
}

/// The data the creation carried for the extensions, as its `RunStarted`
/// froze it.
fn data_of(events: &[Event]) -> ExtensionData {
    events
        .iter()
        .find(|e| e.kind == EventKind::RunStarted)
        .and_then(|e| e.payload.as_ref()?.get("extensions").cloned())
        .and_then(|data| serde_json::from_value(data).ok())
        .unwrap_or_default()
}
