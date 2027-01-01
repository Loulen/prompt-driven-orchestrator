//! The declared wait of a Session hébergée (ADR-0092 §4): its agent says it
//! waits for a person (`pdo wait-user`), and the Enter of a person on its
//! terminal lifts it, as for a Node (ADR-0069 §1).

use pdo_extension_api::HostedState;
use pdo_kernel::authorization::{authorize, Denied};
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::info;

use super::Hosted;
use crate::application::declared_wait::DeclareWaitError;
use crate::domain::declared_wait::{truncate_message, DeclareOutcome};
use crate::domain::hosted::{HostedRecord, WaitDeclared};
use crate::domain::names::HOSTED_NODE;
use crate::domain::set_aside::RESUME;

/// The action of the `session` Operation that declares a wait.
pub const WAIT_USER: &str = "wait_user";

/// Why a wait was not declared on a Session hébergée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostedWaitError {
    /// No Session hébergée is recorded under that name.
    NotFound,
    /// It holds no running agent: it is starting, ended, or its tmux session
    /// is gone.
    NotRunning,
    /// The Operation `session` × `wait_user` was refused.
    Refused(Denied),
}

impl HostedWaitError {
    pub fn slug(&self) -> &'static str {
        match self {
            Self::NotFound => "hosted_session_not_found",
            Self::NotRunning => "hosted_session_not_running",
            Self::Refused(_) => "forbidden",
        }
    }

    pub fn message(&self, id: &str) -> String {
        match self {
            Self::NotFound => format!("no hosted session {id}"),
            Self::NotRunning => format!("the hosted session {id} is not running"),
            Self::Refused(denied) => denied.to_string(),
        }
    }
}

impl Hosted {
    /// The agent of the session `id` declares it waits for a person, saying
    /// `message`: the Operation `session` × `wait_user` on it, in its Projet,
    /// then `awaiting_user`, published. A repeat with the same message is a
    /// no-op; a new message refreshes the wait. The Enter rule counts from
    /// here.
    pub async fn declare_wait(
        &self,
        actor: &Actor,
        id: &str,
        message: Option<&str>,
    ) -> Result<DeclareOutcome, HostedWaitError> {
        // Asked before the session is looked up: a refused caller learns
        // nothing of it.
        let operation = Operation::new(ResourceKind::Session, Verb::Action(WAIT_USER.into()))
            .on(id)
            .in_projects(self.registry.projects_of(id));
        authorize(self.host.as_ref(), actor, &operation).map_err(HostedWaitError::Refused)?;
        let record = self.registry.by_id(id).ok_or(HostedWaitError::NotFound)?;
        let holds_agent = matches!(
            record.session.state,
            HostedState::Running | HostedState::AwaitingUser
        );
        if !holds_agent || !self.tmux.session_exists(id) {
            return Err(HostedWaitError::NotRunning);
        }
        if let Some(run) = &record.run {
            return self
                .declare
                .on_session_run(&run.run_id, message)
                .await
                .map_err(|_| HostedWaitError::NotRunning);
        }
        self.declare_without_run(id, message)
    }

    /// The turn of the agent of the session `id` ended, as its harness tells:
    /// the Operation `session` × `wait_user` on it, in its Projet, then it
    /// waits for a person, whatever its agent said of it. `Noop` for a session
    /// that already waits, or whose agent has background work open.
    pub async fn turn_ended(
        &self,
        actor: &Actor,
        id: &str,
    ) -> Result<DeclareOutcome, HostedWaitError> {
        let operation = Operation::new(ResourceKind::Session, Verb::Action(WAIT_USER.into()))
            .on(id)
            .in_projects(self.registry.projects_of(id));
        authorize(self.host.as_ref(), actor, &operation).map_err(HostedWaitError::Refused)?;
        let record = self.registry.by_id(id).ok_or(HostedWaitError::NotFound)?;
        // No hook was armed in a session recorded before the Runs de session.
        let Some(run) = &record.run else {
            return Ok(DeclareOutcome::Noop);
        };
        self.declare
            .on_session_turn_end(&run.run_id)
            .await
            .map_err(|_| HostedWaitError::NotRunning)
    }

    /// The wait of a session recorded before the Runs de session.
    fn declare_without_run(
        &self,
        id: &str,
        message: Option<&str>,
    ) -> Result<DeclareOutcome, HostedWaitError> {
        let message = message.map(truncate_message).filter(|m| !m.is_empty());
        let now = pdo_kernel::clock::now_iso();
        let mut declared = None;
        let updated = self.registry.update(id, |r| {
            declared = r.await_user(message.clone(), &now);
            declared.is_some()
        });
        match (updated, declared) {
            (None, _) => Err(HostedWaitError::NotFound),
            (Some((record, _)), None) if record.session.state == HostedState::AwaitingUser => {
                Ok(DeclareOutcome::Noop)
            }
            (Some(_), None) => Err(HostedWaitError::NotRunning),
            (Some(_), Some(declared)) => {
                self.typed.forget(id);
                info!(
                    "Hosted session {id} declared a wait{}",
                    message.map(|m| format!(": {m}")).unwrap_or_default()
                );
                Ok(match declared {
                    WaitDeclared::Declared => DeclareOutcome::Declared,
                    WaitDeclared::Refreshed => DeclareOutcome::Refreshed,
                })
            }
        }
    }

    /// A person's Enter reached the session `id`: if it waits, the Operation
    /// `session` × `resume` on it is asked for `actor`, and it runs again,
    /// published. Whether the wait was lifted.
    pub async fn lift_wait(&self, actor: &Actor, id: &str) -> Result<bool, String> {
        let Some(record) = self.registry.by_id(id) else {
            return Ok(false);
        };
        if record.session.state != HostedState::AwaitingUser {
            return Ok(false);
        }
        self.authorize(actor, RESUME, &record)
            .map_err(|refusal| refusal.message)?;
        let lifted = self.resume(actor, &record).await?;
        if lifted {
            info!("Hosted session {id} resumed on the user's Enter");
        }
        Ok(lifted)
    }

    async fn resume(&self, actor: &Actor, record: &HostedRecord) -> Result<bool, String> {
        if let Some(run) = &record.run {
            let payload = serde_json::json!({ "source": "pty_enter", "actor": actor });
            self.waits
                .record_resumed(&run.run_id, HOSTED_NODE, 1, payload)
                .await?;
            return Ok(true);
        }
        let now = pdo_kernel::clock::now_iso();
        let resumed = self.registry.update(record.id(), |r| r.resume(&now));
        Ok(matches!(resumed, Some((_, true))))
    }

    /// The user answered in the dialog of the harness of the session `id`: the
    /// Operation `session` × `wait_user` on it, in its Projet, then the wait
    /// that dialog declared is lifted, published. Whether it was: a session
    /// that does not wait, or on something else, is left alone.
    pub async fn lift_on_answer(&self, actor: &Actor, id: &str) -> Result<bool, HostedWaitError> {
        let operation = Operation::new(ResourceKind::Session, Verb::Action(WAIT_USER.into()))
            .on(id)
            .in_projects(self.registry.projects_of(id));
        authorize(self.host.as_ref(), actor, &operation).map_err(HostedWaitError::Refused)?;
        let record = self.registry.by_id(id).ok_or(HostedWaitError::NotFound)?;
        // No hook was armed in a session recorded before the Runs de session.
        let Some(run) = &record.run else {
            return Ok(false);
        };
        self.answer
            .on_node(actor, &run.run_id, HOSTED_NODE, 1)
            .await
            .map_err(|e| match e {
                DeclareWaitError::Refused(denied) => HostedWaitError::Refused(denied),
                DeclareWaitError::Wait(_) => HostedWaitError::NotRunning,
            })
    }
}
