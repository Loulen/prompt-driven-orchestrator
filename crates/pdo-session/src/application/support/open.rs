//! Open the Agent de support of an Actor, and say before whether it would.

use std::sync::{Arc, PoisonError};

use pdo_harness::domain::agent_choice::AgentChoice;
use pdo_kernel::authorization::authorize;
use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use tracing::{info, warn};

use super::ports::{NotOpened, ResolvedAgent, SupportOpening, SupportPlace};
use super::{ChoiceRefusal, Support, SupportError};
use crate::domain::names::support_session_name_of;
use crate::domain::support::{question_text, SupportAgent};

/// What opening answers: the session, and the agent it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportOpened {
    pub session: String,
    pub agent: SupportAgent,
}

impl Support {
    /// Whether an agent on `choice` would open for `actor` now, and where:
    /// the Operation `session` × `create` on its session, the choice resolved,
    /// then a Runner that can carry it. Nothing is opened nor reserved.
    pub async fn would_open(
        &self,
        actor: &Actor,
        choice: &AgentChoice,
    ) -> Result<SupportPlace, SupportError> {
        self.may_create(actor)?;
        let (_, place) = self.placed(actor, choice).await?;
        Ok(place)
    }

    /// Open the Agent de support of `actor` on `choice`, `question` as its
    /// first message: the Operation `session` × `create` on its session. One
    /// per Actor: with one open already, refused, unless `replace`, which
    /// closes it once the new one is known to open. Its Run starts on the
    /// Runner its provider names, which may still prepare it once this
    /// answers; the choice and the question are remembered as the Actor's
    /// last.
    pub async fn open(
        &self,
        actor: &Actor,
        choice: &AgentChoice,
        question: Option<&str>,
        replace: bool,
    ) -> Result<SupportOpened, SupportError> {
        let session = self.may_create(actor)?;
        let opening = self.opening_of(&session);
        let _one_at_a_time = opening.lock().await;
        let open = self.live(&session).is_some();
        if open && !replace {
            let agent = self.record(&session).agent;
            return Err(SupportError::AlreadyOpen(agent.map(Box::new)));
        }
        // Resolved before the open one is closed: a choice refused closes nothing.
        let (resolved, _) = self.placed(actor, choice).await?;
        for run_id in self.not_closed(&session) {
            let closed = self.sessions.runs.terminate(&run_id, Some(actor)).await;
            match closed {
                Ok(()) => info!("Closed support agent {session} ({run_id}) to open another"),
                // One whose Runner is lost: over for its person.
                Err(e) if !open => warn!("Support agent {session} ({run_id}): {}", e.message),
                Err(e) => return Err(SupportError::Failed(e.message)),
            }
        }

        let question = question.and_then(question_text);
        let agent = SupportAgent {
            choice: choice.clone(),
            label: resolved.label.clone(),
            harness: resolved.harness.name.clone(),
            model: resolved.model.clone(),
            effort: resolved.effort.clone(),
            opened_at: pdo_kernel::clock::now_iso(),
        };
        // Before it starts: a tab told its Run opened reads it whole.
        self.remember(&session, |record| {
            record.agent = Some(agent.clone());
            record.last_choice = Some(choice.clone());
            record.last_question = question.map(str::to_string);
            record.aside_after_secs = None;
        });
        let harness = resolved.harness.name.clone();
        let opened = self
            .sessions
            .runs
            .open(actor, &session, &opening_with(&resolved, question))
            .await;
        let run_id = opened.map_err(|refused| {
            self.remember(&session, |record| record.agent = None);
            match refused {
                NotOpened::Nowhere(refusal) => SupportError::Nowhere { harness, refusal },
                NotOpened::Failed(why) => SupportError::Failed(why),
            }
        })?;
        info!(
            "Opened support agent {session} on {} (run {run_id})",
            agent.harness
        );
        self.start_clock(&session);
        Ok(SupportOpened { session, agent })
    }

    /// The Operation `session` × `create` on the session of `actor`, which it
    /// answers.
    fn may_create(&self, actor: &Actor) -> Result<String, SupportError> {
        let session = support_session_name_of(actor);
        let operation = Operation::new(ResourceKind::Session, Verb::Create).on(session.clone());
        authorize(self.host.as_ref(), actor, &operation).map_err(SupportError::Refused)?;
        Ok(session)
    }

    /// The agent `choice` resolves to, and where it would run.
    async fn placed(
        &self,
        actor: &Actor,
        choice: &AgentChoice,
    ) -> Result<(ResolvedAgent, SupportPlace), SupportError> {
        let resolved = self
            .agents
            .resolve(choice)
            .await
            .map_err(SupportError::Choice)?;
        let opening = opening_with(&resolved, None);
        let place = self
            .sessions
            .runs
            .would_open(actor, &opening)
            .await
            .map_err(|refusal| SupportError::Nowhere {
                harness: resolved.harness.name.clone(),
                refusal,
            })?;
        if place == SupportPlace::Here && !self.agents.installed(&resolved.harness) {
            let name = resolved.harness.name;
            return Err(SupportError::Choice(ChoiceRefusal::NotInstalled(name)));
        }
        Ok((resolved, place))
    }

    fn opening_of(&self, session: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut opening = self.opening.lock().unwrap_or_else(PoisonError::into_inner);
        opening.entry(session.to_string()).or_default().clone()
    }
}

fn opening_with(agent: &ResolvedAgent, question: Option<&str>) -> SupportOpening {
    SupportOpening {
        harness: agent.harness.name.clone(),
        model: agent.model.clone(),
        effort: agent.effort.clone(),
        question: question.map(str::to_string),
    }
}
