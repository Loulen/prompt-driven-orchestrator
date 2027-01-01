//! Opening the Run of an Agent de support: a Run de session the core opens for
//! a person, in no Projet and without a repository, which holds no place. And
//! where it would run if it opened now.

use std::sync::Arc;

use pdo_extension_api::{
    AssignmentRefusal, HostedConfig, HostedFolder, OpenSession, SessionOrigin,
};
use pdo_harness::agent_choice::AgentChoice;
use pdo_kernel::Actor;
use pdo_session::domain::support::{first_message, SUPPORT_OPENER, SUPPORT_TITLE};
use pdo_session::domain::support_run::{NotOpened, SupportOpening, SupportPlace};

use super::request::CreateRunRequest;
use super::target::{self, Refusal};
use crate::application::affectation::{would_assign_new_run, NewRun};
use crate::application::run_id::generate_run_id;
use crate::domain::session_run::SessionRun;
use crate::domain::state::SandboxMode;
use crate::Runs;

/// The Run of the Agent de support of `actor`, known by `session`.
fn request(actor: &Actor, session: &str, opening: &SupportOpening) -> CreateRunRequest {
    let mut config = HostedConfig::default().on_harness(&opening.harness);
    config.model = opening.model.clone();
    config.effort = opening.effort.clone();
    config.prompt = opening.question.as_deref().map(first_message);
    let open = OpenSession::agent(session)
        .titled(SUPPORT_TITLE)
        .opened_from(SessionOrigin::new(SUPPORT_TITLE))
        .in_folder(HostedFolder::Empty)
        .with_config(config);
    let run = SessionRun::new(SUPPORT_OPENER, &open, None);
    let mut req = CreateRunRequest::empty();
    req.created_by = Some(actor.clone());
    req.auto_name = Some(false);
    req.no_repo = true;
    // It works for its person on what the instance holds, not on a
    // repository: no Sandbox, unless one is imposed.
    req.sandbox = Some(SandboxMode::Off);
    req.sandbox_unchosen = true;
    req.agent_choice = Some(AgentChoice::Custom {
        harness: opening.harness.clone(),
        model: opening.model.clone(),
        effort: opening.effort.clone(),
    });
    req.name = Some(run.run_name());
    req.session = Some(run);
    req
}

/// Why a creation is refused: no Runner for it, or the failure it says.
fn not_opened((_, body): Refusal) -> NotOpened {
    let text = |value: &serde_json::Value| value.as_str().map(str::to_string);
    let refusal = &body["refusal"];
    if let (Some(code), Some(reason)) = (text(&refusal["code"]), text(&refusal["reason"])) {
        let mut why = AssignmentRefusal::new(code, reason);
        why.remedy = text(&refusal["remedy"]);
        return NotOpened::Nowhere(why);
    }
    let said = text(&body["error"]).or_else(|| text(&body["message"]));
    NotOpened::Failed(said.unwrap_or_else(|| "the agent could not be opened".into()))
}

impl Runs {
    /// Create the Run of the Agent de support of `actor`, known by `session`,
    /// and start it; its id. On a provided Runner it is still being prepared.
    /// No Operation is asked: the session context did.
    pub(crate) async fn create_support_run(
        self: &Arc<Self>,
        actor: &Actor,
        session: &str,
        opening: &SupportOpening,
    ) -> Result<String, NotOpened> {
        let req = request(actor, session, opening);
        Box::pin(self.start_run(req, Vec::new(), None))
            .await
            .map_err(not_opened)
    }

    /// Where the Agent de support of `actor` would run if it opened now.
    pub async fn would_open_support(
        &self,
        actor: &Actor,
        opening: &SupportOpening,
    ) -> Result<SupportPlace, AssignmentRefusal> {
        let req = request(actor, "", opening);
        let not_asked = || AssignmentRefusal::new("not_asked", "its Run could not be described");
        let pipeline = target::load_pipeline(self, &req).map_err(|_| not_asked())?;
        let run_id = generate_run_id();
        let floor = self.floor_of_new(&SandboxMode::Off, false);
        let new = NewRun {
            run_id: &run_id,
            root: target::mirrored_root(self, None, &run_id),
            project: None,
            req: &req,
            pipeline: &pipeline.pipeline,
            sandboxed: false,
        };
        let assigned = would_assign_new_run(self, new, &floor).await?;
        Ok(match assigned.runner {
            Some(runner) => SupportPlace::On(assigned.name.unwrap_or_else(|| runner.to_string())),
            None => SupportPlace::Here,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::run_queue::refusal_answer;

    #[test]
    fn a_refused_affectation_keeps_its_code_reason_and_remedy() {
        let refusal = AssignmentRefusal::new("no_runner", "No Runner is connected")
            .with_remedy("Connect one");
        assert_eq!(
            not_opened(refusal_answer(&refusal)),
            NotOpened::Nowhere(refusal)
        );
        let failed = not_opened(target::bad_request("no such thing"));
        assert_eq!(failed, NotOpened::Failed("no such thing".into()));
    }

    #[test]
    fn its_run_is_in_no_projet_without_repository_and_holds_no_place() {
        let opening = SupportOpening {
            harness: "claude".into(),
            model: Some("sonnet".into()),
            effort: None,
            question: Some("which Runs wait?".into()),
        };
        let req = request(&Actor::LocalOperator, "pdo-support-operator", &opening);
        assert!(req.no_repo && req.project_id.is_none());
        assert_eq!(req.name.as_deref(), Some(SUPPORT_TITLE));
        let session = req.session.unwrap();
        assert!(session.is_support());
        assert_eq!(session.open.key, "pdo-support-operator");
        assert_eq!(
            session.open.config.prompt.as_deref(),
            Some("which Runs wait?\n")
        );
    }
}
