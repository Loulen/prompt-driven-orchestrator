//! The gestures of an extension on the sessions it opened, as their Runs take
//! them. None asks an Operation: the session context did.

use std::sync::Arc;

use axum::response::Response;
use pdo_extension_api::{HostedConfig, HostedRefusal, OpenSession};
use pdo_harness::agent_choice::AgentChoice;
use pdo_kernel::Actor;
use pdo_session::domain::hosted::HostedRecord;
use pdo_session::domain::names::{session_run_session_name, HOSTED_NODE};
use pdo_session::domain::set_aside::EXTENSION_ANSWER;
use tracing::warn;

use crate::application::archive::{cleanup_run_with, ArchiveOptions};
use crate::application::commands::cancel::cancel_run;
use crate::application::events::{append_event, load_events, reload_run_state};
use crate::application::gesture;
use crate::application::rearm_sandbox::rearm_sandbox;
use crate::application::run_queue::never_left_queue;
use crate::application::scheduler::node_completion::spawn_ready_after_event;
use crate::application::session_run::access::NOT_ENDED;
use crate::application::set_aside::resume::{ResumeCause, Resumption};
use crate::application::settings::stored_default_harness;
use crate::application::stale::runner_death::end_dead_session;
use crate::domain::attempt::current_key;
use crate::domain::event::EventKind;
use crate::domain::session_run::{
    agent_choice, command, CONFIGURE, ITER, RELAUNCH, TERMINATE, ZOOM,
};
use crate::domain::state::{KeptAnswer, RunStatus};
use crate::Runs;

fn failed(why: impl Into<String>) -> HostedRefusal {
    HostedRefusal::new(500, why)
}

fn unrecorded(e: anyhow::Error) -> HostedRefusal {
    failed(format!("the session could not be recorded: {e:#}"))
}

fn not_ended() -> HostedRefusal {
    HostedRefusal::new(409, NOT_ENDED)
}

/// Why `record` ended, as its journal says it.
pub(super) fn last_word(record: &HostedRecord) -> String {
    let said = record.journal.last().and_then(|last| last.message.clone());
    said.unwrap_or_else(|| "its agent did not start".into())
}

/// The refusal `response` carries, when it is one.
async fn refusal_in(response: Response) -> Option<HostedRefusal> {
    if response.status().is_success() {
        return None;
    }
    let status = response.status().as_u16();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap_or_default();
    let said = match serde_json::from_slice::<serde_json::Value>(&bytes) {
        Ok(body) => ["message", "error"]
            .iter()
            .find_map(|key| body[key].as_str().map(str::to_string)),
        Err(_) => None,
    };
    let said = said.unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned());
    Some(HostedRefusal::new(status, said))
}

impl Runs {
    /// Why no session opens in a folder of this machine now: an extension
    /// imposes a Sandbox, or leaves its Runs to the Runners it provides.
    /// `None` when one can.
    pub fn path_refused(&self) -> Option<String> {
        if let Some(imposed) = self.extensions().imposed_sandbox() {
            return Some(format!(
                "a session does not open in a folder of the daemon's machine: a Sandbox is \
                 imposed by {}. Open it on a repository of its project, or in an empty folder",
                imposed.names()
            ));
        }
        (!self.runners().embedded_takes_runs()).then(|| {
            "a session does not open in a folder of the daemon's machine: its Runs go to remote \
             Runners. Open it on a repository of its project, or in an empty folder"
                .to_string()
        })
    }

    /// Whether the daemon knows the harness `name`.
    pub async fn knows_harness(&self, name: &str) -> bool {
        let home = self.runner().host_home();
        let registry = pdo_harness::adapters::descriptor_file::load(&home);
        registry.resolve(name.trim()).is_some()
    }

    /// The agent `config` names for the Run of its session: on the harness it
    /// names, else the instance's; `None` when it names nothing, which leaves
    /// the Agent of the Run to resolve as any other's.
    pub(crate) async fn session_agent_choice(&self, config: &HostedConfig) -> Option<AgentChoice> {
        let stored = stored_default_harness(self).await;
        let default = pdo_harness::resolver::resolve_infra_harness(None, stored.as_deref());
        agent_choice(config, &default)
    }

    /// Open the session `open` of `extension` for `actor`: the id of the
    /// session. One whose agent could not start leaves nothing.
    pub async fn open_session(
        self: &Arc<Self>,
        extension: &str,
        actor: &Actor,
        open: &OpenSession,
    ) -> Result<String, HostedRefusal> {
        let run_id = self.create_session_run(extension, actor, open).await?;
        let why = match self.session_runs.record(&run_id) {
            Some(record) if record.is_live() => return Ok(session_run_session_name(&run_id)),
            Some(record) => last_word(&record),
            None => "its log could not be read".into(),
        };
        if let Err(kept) = self.forget_session(&run_id).await {
            warn!("run {run_id}: its session did not start, and it stays: {kept:?}");
        }
        Err(failed(format!("failed to open the session: {why}")))
    }

    /// Start the ended session of the Run `run_id` again, for `actor`: on the
    /// Runner it is on, on another when that one was lost, or once there is a
    /// place for it when it never had one.
    pub async fn relaunch_session(
        self: &Arc<Self>,
        run_id: &str,
        actor: &Actor,
    ) -> Result<(), HostedRefusal> {
        // The end-of-run tidy of its last end would stop its new agent.
        drop(self.tidying.of(run_id).write_owned().await);
        let (events, run) = reload_run_state(self, run_id)
            .await
            .ok_or_else(|| failed(format!("run {run_id} cannot be read")))?;
        self.session_ended(run_id)?;
        if run.session_folder().is_some() {
            if let Some(why) = self.path_refused() {
                return Err(HostedRefusal::new(409, why));
            }
        }
        let placed = !never_left_queue(&events);
        let rearmed = if placed {
            Box::pin(self.relaunch_elsewhere(run_id))
                .await
                .map_err(|why| HostedRefusal::new(409, why))?;
            match Box::pin(rearm_sandbox(self, run)).await {
                Ok(rearmed) => Some(rearmed),
                Err(refused) => {
                    use axum::response::IntoResponse;
                    let refusal = refusal_in(refused.into_response()).await;
                    return Err(refusal.unwrap_or_else(not_ended));
                }
            }
        } else {
            None
        };
        let started = self.start_again(run_id, actor, placed).await;
        match (rearmed, &started) {
            (Some(rearmed), Ok(())) => rearmed.mark_ready(self).await,
            (Some(rearmed), Err(_)) => rearmed.settle().await,
            (None, _) => {}
        }
        started?;
        if !placed {
            let runs = self.clone();
            tokio::spawn(async move { runs.walk_waiting_runs().await });
            return Ok(());
        }
        Box::pin(spawn_ready_after_event(self, run_id)).await;
        match self.session_runs.record(run_id) {
            Some(record) if !record.is_live() => Err(failed(format!(
                "failed to relaunch the session: {}",
                last_word(&record)
            ))),
            _ => Ok(()),
        }
    }

    /// Refuse the Run of a session that is not ended.
    fn session_ended(&self, run_id: &str) -> Result<(), HostedRefusal> {
        match self.session_runs.record(run_id) {
            Some(record) if record.is_live() => Err(not_ended()),
            Some(_) => Ok(()),
            None => Err(HostedRefusal::new(404, "no such session")),
        }
    }

    /// Record that `actor` starts it again, unless another gesture did;
    /// `placed`: on the Runner it is on, else it waits for one.
    async fn start_again(
        &self,
        run_id: &str,
        actor: &Actor,
        placed: bool,
    ) -> Result<(), HostedRefusal> {
        let _end_held = self.hold_end().await;
        self.session_ended(run_id)?;
        let relaunched = command(run_id, RELAUNCH, serde_json::json!({}));
        self.record_gesture(run_id, actor, relaunched).await?;
        if !placed {
            let kind = EventKind::RunWaitingForRunner;
            crate::application::events::emit_run_event(self, run_id, kind, None).await;
        }
        Ok(())
    }

    async fn record_gesture(
        &self,
        run_id: &str,
        actor: &Actor,
        event: crate::domain::event::Event,
    ) -> Result<(), HostedRefusal> {
        gesture::by(actor, run_id, append_event(self, &event))
            .await
            .map(drop)
            .map_err(unrecorded)
    }

    /// Resume the session of the Run `run_id`, set aside, for `actor`:
    /// `answer` is what its agent reads first, kept until a Runner has a
    /// place.
    pub async fn resume_session(
        self: &Arc<Self>,
        run_id: &str,
        actor: &Actor,
        answer: Option<&str>,
    ) -> Result<(), HostedRefusal> {
        let cause = match answer {
            Some(text) => ResumeCause::Answer {
                source: EXTENSION_ANSWER.to_string(),
                answer: KeptAnswer {
                    node_id: HOSTED_NODE.to_string(),
                    iter: ITER,
                    text: text.to_string(),
                },
            },
            None => ResumeCause::Resume,
        };
        let asked = gesture::by(actor, run_id, self.ask_resume(run_id, cause)).await;
        match asked.map_err(failed)? {
            Some(Resumption {
                refusal: Some(why), ..
            }) => Err(HostedRefusal::new(409, why)),
            Some(_) => Ok(()),
            None => Err(HostedRefusal::new(409, "the session is not set aside")),
        }
    }

    /// End the session of the Run `run_id`, for `actor`; by the daemon itself
    /// without one.
    pub async fn terminate_session(
        self: &Arc<Self>,
        run_id: &str,
        actor: Option<&Actor>,
    ) -> Result<(), HostedRefusal> {
        let ending = async {
            let terminated = command(run_id, TERMINATE, serde_json::json!({}));
            append_event(self, &terminated).await.map_err(unrecorded)?;
            Ok::<_, HostedRefusal>(cancel_run(self.clone(), run_id.to_string()).await)
        };
        let cancelled = match actor {
            Some(actor) => gesture::by(actor, run_id, ending).await?,
            None => ending.await?,
        };
        let refused = refusal_in(cancelled).await;
        match refused {
            // Ended meanwhile: as asked.
            Some(refusal) if refusal.status != 409 => Err(refusal),
            _ => Ok(()),
        }
    }

    /// `config` is the configuration of the session of `run_id`, for its next
    /// launch.
    pub async fn configure_session(
        &self,
        run_id: &str,
        actor: &Actor,
        config: &HostedConfig,
    ) -> Result<(), HostedRefusal> {
        let choice = self.session_agent_choice(config).await;
        let payload = serde_json::json!({ "config": config, "choice": choice });
        self.record_gesture(run_id, actor, command(run_id, CONFIGURE, payload))
            .await
    }

    /// `zoom` percent is the Zoom du terminal of the session of `run_id`.
    pub async fn zoom_session(
        &self,
        run_id: &str,
        actor: &Actor,
        zoom: u16,
    ) -> Result<(), HostedRefusal> {
        let zoomed = command(run_id, ZOOM, serde_json::json!({ "zoom": zoom }));
        self.record_gesture(run_id, actor, zoomed).await
    }

    /// Erase the Run `run_id` of an ended session: its log, its files, its
    /// branch.
    pub async fn forget_session(self: &Arc<Self>, run_id: &str) -> Result<(), HostedRefusal> {
        self.session_ended(run_id)?;
        let run = reload_run_state(self, run_id).await;
        if run.is_none_or(|(_, run)| run.status != RunStatus::Archived) {
            let options = ArchiveOptions {
                force: true,
                dry_run: false,
            };
            let archived = Box::pin(cleanup_run_with(self, run_id, options)).await;
            if let Some(refusal) = refusal_in(archived).await {
                return Err(refusal);
            }
        }
        let erased = Box::pin(self.erase_run(run_id)).await;
        refusal_in(erased).await.map_or(Ok(()), Err)
    }

    /// The process of the session of `run_id` is gone, seen by the watch of
    /// the sessions: it ends, unless its Runner still holds it (a launch under
    /// way counts).
    pub async fn session_exited(&self, run_id: &str) {
        let Ok(events) = load_events(self, run_id).await else {
            return;
        };
        let session = session_run_session_name(run_id);
        let runner = self.runner_link().runner().clone();
        let name = session.clone();
        let alive = tokio::task::spawn_blocking(move || runner.session_alive(&name)).await;
        if alive.unwrap_or(true) {
            return;
        }
        let key = current_key(&events, run_id, HOSTED_NODE, ITER);
        let why = format!("the process of the session {session} ended");
        end_dead_session(self, &key, &why, None).await;
    }

    /// Why each of `run_ids` waits is read again.
    pub async fn refresh_session_waits(&self, run_ids: &[String]) {
        for run_id in run_ids {
            self.session_runs.follow(run_id).await;
        }
    }
}
