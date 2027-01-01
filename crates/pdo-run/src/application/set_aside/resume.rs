//! The **Reprise** of a Run set aside (ADR-0133). A person asks for it (an
//! answer to one of its nodes, a Resume, a message to its Pipeline Manager);
//! the core asks for its Affectation again, naming the Runner it left; on a
//! Runner, the Run takes its Point de reprise back there and each session
//! resumes its conversation, told where it went, the person's answer kept
//! until then. Without a place, it waits ahead of the new Runs.

use std::sync::Arc;

use pdo_extension_api::{AssignmentRequest, RunnerId};
use pdo_runner::application::registry::Placed;
use serde::Serialize;
use tracing::{info, warn};

use super::turn_of;
use crate::application::events::{emit_run_event, load_events};
use crate::application::paths::effective_repo_root;
use crate::domain::event::EventKind;
use crate::domain::projection;
use crate::domain::set_aside::FolderThere;
use crate::domain::state::{KeptAnswer, NodeStatus, RunState, SetAside, SetAsidePhase};
use crate::Runs;

/// Who asks for the Reprise, and the answer it brings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeCause {
    /// An answer to a node set aside (the Réponse, the Inbox of an extension).
    Answer { source: String, answer: KeptAnswer },
    /// The secret `name` a node set aside requested was given or refused
    /// (`source`): the projection says which, and the node is told of it.
    Secret {
        source: &'static str,
        node_id: String,
        iter: i64,
        name: String,
    },
    /// « Resume »: back without an answer, for the live terminal.
    Resume,
    /// A message to its Pipeline Manager, or a launch in the Run.
    Manager,
    /// The Drain of its Runner cut a node at work (ADR-0133): it resumes at
    /// once elsewhere, without waiting for an answer.
    Drain,
}

impl ResumeCause {
    fn payload(&self) -> serde_json::Value {
        match self {
            ResumeCause::Answer { source, answer } => {
                serde_json::json!({ "source": source, "answer": answer })
            }
            ResumeCause::Secret {
                source,
                node_id,
                iter,
                name,
            } => serde_json::json!({
                "source": source,
                "secret": { "node_id": node_id, "iter": iter, "name": name },
            }),
            ResumeCause::Resume => serde_json::json!({ "source": "resume" }),
            ResumeCause::Manager => serde_json::json!({ "source": "manager" }),
            ResumeCause::Drain => serde_json::json!({ "source": "drain" }),
        }
    }
}

/// Where the Reprise stands once asked: what the person who asked reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Resumption {
    pub phase: SetAsidePhase,
    /// The Runner it resumes on, while `resuming`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub runner_name: Option<String>,
    /// Why the Reprise was refused: the Run stays set aside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
}

impl Runs {
    /// Ask for the Reprise of `run_id` (`cause`): its answer kept, its
    /// Affectation asked when nobody asked yet, its sessions brought back on
    /// their own task. `Ok(None)` when the Run is not set aside.
    pub async fn ask_resume(
        self: &Arc<Self>,
        run_id: &str,
        cause: ResumeCause,
    ) -> Result<Option<Resumption>, String> {
        let (resumption, placed) = match self.ask(run_id, cause).await? {
            Some(asked) => asked,
            None => return Ok(None),
        };
        if placed {
            let resumer = self.clone();
            let run = run_id.to_string();
            tokio::spawn(async move { resumer.finish_resume(&run).await });
        }
        Ok(Some(resumption))
    }

    /// Ask for the Reprise and wait until its sessions are back: `Err` when
    /// the Run waits for a Runner or its Reprise was refused. Nothing for a
    /// Run that is not set aside.
    pub async fn resume_now(&self, run_id: &str, cause: ResumeCause) -> Result<(), String> {
        let resumption = match self.ask(run_id, cause).await? {
            None => return Ok(()),
            Some((resumption, _)) => resumption,
        };
        match resumption.phase {
            SetAsidePhase::Waiting => {
                Err("the Run waits for a Runner to resume: it starts once one has a place".into())
            }
            SetAsidePhase::SetAside => Err(resumption
                .refusal
                .unwrap_or_else(|| "the Reprise was refused".into())),
            SetAsidePhase::Resuming => {
                Box::pin(self.finish_resume(run_id)).await;
                match self.set_aside_of(run_id).await? {
                    None => Ok(()),
                    Some(aside) => Err(aside
                        .refusal
                        .unwrap_or_else(|| "the Run is still set aside".into())),
                }
            }
        }
    }

    /// Record the ask, and place the Reprise when nobody asked yet: where it
    /// stands, and whether this ask placed it on a Runner. Under the Run's
    /// turn, released before its sessions are brought back.
    async fn ask(
        &self,
        run_id: &str,
        cause: ResumeCause,
    ) -> Result<Option<(Resumption, bool)>, String> {
        // One at a time with the Mise de côté and the Reprise under way: an
        // answer that comes while the sessions are brought back waits for
        // them, then reaches the live session; two asks place it once.
        let turn = turn_of(run_id);
        let _turn = turn.lock().await;
        let Some(aside) = self.set_aside_of(run_id).await? else {
            return Ok(None);
        };
        emit_run_event(
            self,
            run_id,
            EventKind::RunResumeAsked,
            Some(cause.payload()),
        )
        .await;
        if aside.phase != SetAsidePhase::SetAside {
            // Asked already: the answer goes with the Reprise under way.
            let resumption = Resumption {
                phase: aside.phase,
                runner_name: aside.resuming_on,
                refusal: None,
            };
            return Ok(Some((resumption, false)));
        }
        let resumption = Box::pin(self.place_resume(run_id, false)).await;
        let placed = resumption.phase == SetAsidePhase::Resuming;
        Ok(Some((resumption, placed)))
    }

    /// Where the Run set aside stands, `None` when it is not (or ended).
    pub(crate) async fn set_aside_of(&self, run_id: &str) -> Result<Option<SetAside>, String> {
        let events = load_events(self, run_id)
            .await
            .map_err(|e| format!("{e:#}"))?;
        Ok(projection::project(&events)
            .filter(|state| state.status.is_live())
            .and_then(|state| state.affectation.set_aside.map(|aside| *aside)))
    }

    /// Ask the provider where the Run set aside resumes (`waiting`: it
    /// already waits for a place), and record its answer.
    pub(super) async fn place_resume(&self, run_id: &str, waiting: bool) -> Resumption {
        let refused = |reason: String| Resumption {
            phase: SetAsidePhase::SetAside,
            runner_name: None,
            refusal: Some(reason),
        };
        let Ok(events) = load_events(self, run_id).await else {
            return refused("the Run's journal could not be read".into());
        };
        let Some(state) = projection::project(&events) else {
            return refused(format!("run {run_id} not found"));
        };
        let waits_because = state
            .affectation
            .set_aside
            .as_ref()
            .and_then(|aside| aside.waits_because.clone());
        let previous = state
            .affectation
            .set_aside
            .as_ref()
            .and_then(|aside| aside.runner.clone())
            .map(RunnerId::new);
        let harnesses =
            crate::application::agent_chain::run_harnesses_of(self, run_id, &state).await;
        let request = AssignmentRequest::new(run_id)
            .in_project(self.run_project(run_id))
            .by(state.created_by.clone())
            .without_repository(state.place.no_repo)
            .of_session(state.session.is_some())
            .holding_no_place(state.holds_no_place())
            .resuming(previous)
            .waiting(waiting)
            .excluding_embedded(self.floor_of_started(&state).excludes_embedded());
        let request = harnesses.asked_in(request);
        let repo = effective_repo_root(self, &state);
        let runners = self.runners().clone();
        let placed = tokio::task::spawn_blocking(move || runners.assign(&request, &repo)).await;
        let reason = match placed {
            Ok(Placed::On(affectation)) => match affectation.runner {
                Some(runner) => {
                    let name = self.runners().name_of(&runner);
                    emit_run_event(
                        self,
                        run_id,
                        EventKind::RunResuming,
                        Some(serde_json::json!({ "runner": runner.as_str(), "runner_name": name })),
                    )
                    .await;
                    return Resumption {
                        phase: SetAsidePhase::Resuming,
                        runner_name: Some(name),
                        refusal: None,
                    };
                }
                None => "no provided Runner takes the Run: a Run set aside resumes on a \
                         provided Runner"
                    .to_string(),
            },
            Ok(Placed::Waits(reason)) => {
                // Recorded when it starts to wait, or when why it waits changed.
                if !waiting || reason != waits_because {
                    let payload = reason.map(|reason| serde_json::json!({ "reason": reason }));
                    emit_run_event(self, run_id, EventKind::RunResumeWaits, payload).await;
                }
                return Resumption {
                    phase: SetAsidePhase::Waiting,
                    runner_name: None,
                    refusal: None,
                };
            }
            Ok(Placed::Refused(refusal)) => {
                crate::application::run_queue::refused_sentence(&refusal)
            }
            Err(e) => format!("its Affectation could not be asked: {e}"),
        };
        self.refuse_resume(run_id, &reason).await;
        refused(reason)
    }

    async fn refuse_resume(&self, run_id: &str, reason: &str) {
        warn!("run {run_id}: its Reprise was refused: {reason}");
        let payload = serde_json::json!({ "reason": reason });
        emit_run_event(self, run_id, EventKind::RunResumeRefused, Some(payload)).await;
    }

    /// Bring the Run whose Reprise a Runner took back on it: its workspace
    /// taken over there, its Point de reprise restored, each session resumed
    /// with what it reads first, then `RunResumeDone`. A Runner that cannot
    /// take it refuses the Reprise: the Run stays set aside.
    pub(crate) async fn finish_resume(&self, run_id: &str) {
        let turn = turn_of(run_id);
        let _turn = turn.lock().await;
        let Ok(events) = load_events(self, run_id).await else {
            return;
        };
        let Some(state) = projection::project(&events) else {
            return;
        };
        let Some(aside) = state.affectation.set_aside.clone() else {
            return;
        };
        if aside.phase != SetAsidePhase::Resuming || !state.status.is_live() {
            return;
        }
        let Some(runner) = self.runners().runner_of(run_id) else {
            // Its Runner was forgotten meanwhile (a restart): ask again.
            if self.place_resume(run_id, false).await.phase == SetAsidePhase::Resuming {
                drop(_turn);
                Box::pin(self.finish_resume(run_id)).await;
            }
            return;
        };
        if state.affectation.runner.as_deref() != Some(runner.as_str()) {
            if let Err(reason) = self.take_over(&state, &runner).await {
                let (runners, run) = (self.runners().clone(), run_id.to_string());
                if let Err(e) = tokio::task::spawn_blocking(move || runners.forget(&run)).await {
                    warn!("run {run_id}: its Affectation was not given back: {e}");
                }
                self.refuse_resume(run_id, &reason).await;
                return;
            }
        }
        let Some(state) = self.reprojected(run_id).await else {
            return;
        };
        crate::application::resume_point::restore_run_worktree(self, &state, None).await;
        let to = self.runners().name_of(&runner);
        let folder = self.folder_on(&state, aside.runner.as_deref() == Some(runner.as_str()));
        let mut resumed = Vec::new();
        let aside_nodes = state.nodes.values().filter(|n| n.set_aside);
        for lap in aside_nodes.flat_map(|n| n.laps_at_work()) {
            let node_id = &lap.node_id;
            // Stopped meanwhile: nothing more comes back.
            if !self.still_live(run_id).await {
                return;
            }
            let cut = lap.status == NodeStatus::Running && aside.cut.contains(node_id);
            if self
                .resume_node(
                    &state,
                    node_id,
                    lap.iter,
                    (aside.runner_name.as_deref(), &to, folder),
                    cut,
                )
                .await
                && !resumed.contains(node_id)
            {
                resumed.push(node_id.clone());
            }
        }
        if !self.still_live(run_id).await {
            return;
        }
        let took_ms = aside.resume_asked_at.as_deref().and_then(since_ms);
        let mut done = serde_json::json!({
            "runner": runner.as_str(),
            "runner_name": to,
            "from_name": aside.runner_name,
            "took_ms": took_ms,
            "nodes": resumed,
        });
        if folder == FolderThere::Empty {
            done["folder_empty"] = true.into();
        }
        emit_run_event(self, run_id, EventKind::RunResumeDone, Some(done)).await;
        // All it needed is here: the Runner it left keeps nothing of it.
        self.runners().runs_again(run_id);
        info!(
            "run {run_id}: resumed on Runner `{to}` ({} node(s))",
            resumed.len()
        );
        // Its nodes held back while it was set aside (between two nodes, or
        // waiting for a session slot) launch now, here, out of its turn.
        drop(_turn);
        crate::application::scheduler::node_completion::spawn_ready_after_event(self, run_id).await;
    }

    async fn still_live(&self, run_id: &str) -> bool {
        self.reprojected(run_id)
            .await
            .is_some_and(|state| state.status.is_live())
    }

    async fn reprojected(&self, run_id: &str) -> Option<RunState> {
        projection::project(&load_events(self, run_id).await.ok()?)
    }
}

/// Milliseconds from the instant `ts` to now.
fn since_ms(ts: &str) -> Option<u64> {
    let then = chrono::DateTime::parse_from_rfc3339(ts).ok()?;
    let ms = (chrono::Utc::now() - then.with_timezone(&chrono::Utc)).num_milliseconds();
    u64::try_from(ms).ok()
}
