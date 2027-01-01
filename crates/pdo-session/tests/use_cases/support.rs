//! The Agent de support: open on a choice of agent, one per Actor, ask, read,
//! resume, close; a choice that resolves to nothing runnable, or that no
//! Runner carries, is refused with its reason.

use std::sync::Arc;

use pdo_extension_api::AssignmentRefusal;
use pdo_harness::domain::agent_choice::AgentChoice;
use pdo_harness::registry::HarnessDescriptor;
use pdo_kernel::{Actor, ResourceKind, Verb};
use pdo_session::application::ports::BoxFuture;
use pdo_session::application::support::{
    ChoiceRefusal, ResolvedAgent, Support, SupportAgents, SupportError, SupportPhase, SupportPlace,
};
use pdo_session::domain::names::support_session_name_of;

use crate::fake_support::Around;
use crate::fakes::Host;

/// Resolves the profile `deep` to `claude · opus · high`, a custom
/// combination on `claude` or `copilot` as given, and refuses the rest as a
/// real resolution would; `copilot` is not installed on this machine.
pub(crate) struct Agents;

impl SupportAgents for Agents {
    fn resolve<'a>(
        &'a self,
        choice: &'a AgentChoice,
    ) -> BoxFuture<'a, Result<ResolvedAgent, ChoiceRefusal>> {
        Box::pin(async move {
            let (label, harness, model, effort) = match choice {
                AgentChoice::Inherit => return Err(ChoiceRefusal::Inherit),
                AgentChoice::Profile { profile_id } if profile_id == "deep" => (
                    "Deep".to_string(),
                    "claude".to_string(),
                    Some("opus".to_string()),
                    Some("high".to_string()),
                ),
                AgentChoice::Profile { profile_id } => {
                    return Err(ChoiceRefusal::UnknownProfile(profile_id.clone()))
                }
                AgentChoice::Custom {
                    harness,
                    model,
                    effort,
                } => (
                    "Custom".to_string(),
                    harness.clone(),
                    model.clone(),
                    effort.clone(),
                ),
            };
            match harness.as_str() {
                "claude" => Ok(ResolvedAgent {
                    harness: pdo_harness::registry::claude(),
                    model,
                    effort,
                    label,
                }),
                "copilot" => Ok(ResolvedAgent {
                    harness: pdo_harness::registry::copilot(),
                    model,
                    effort,
                    label,
                }),
                other => Err(ChoiceRefusal::UnknownHarness(other.into())),
            }
        })
    }

    fn installed(&self, harness: &HarnessDescriptor) -> bool {
        harness.name != "copilot"
    }
}

pub(crate) fn deep() -> AgentChoice {
    AgentChoice::Profile {
        profile_id: "deep".into(),
    }
}

fn custom(harness: &str) -> AgentChoice {
    AgentChoice::Custom {
        harness: harness.into(),
        model: None,
        effort: None,
    }
}

pub(crate) fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

fn allowed() -> (Around, Support) {
    let around = Around::new(Host::allowing());
    let uc = around.support(Arc::new(Agents));
    (around, uc)
}

#[tokio::test]
async fn the_agent_opens_in_a_run_with_its_question_by_the_right_to_create_its_session() {
    let (around, uc) = allowed();
    let opened = uc
        .open(&alice(), &deep(), Some(" which Runs failed? "), false)
        .await
        .unwrap();
    let session = support_session_name_of(&alice());
    assert_eq!(opened.session, session);
    assert_eq!(opened.agent.label, "Deep");
    assert_eq!(opened.agent.harness, "claude");
    assert_eq!(opened.agent.model.as_deref(), Some("opus"));

    let record = around.registry.all().pop().unwrap();
    assert_eq!(record.session.key, session);
    let config = &record.session.config;
    assert_eq!(config.harness.as_deref(), Some("claude"));
    assert_eq!(config.model.as_deref(), Some("opus"));
    assert_eq!(config.effort.as_deref(), Some("high"));
    assert_eq!(config.prompt.as_deref(), Some("which Runs failed?"));

    let asked = around.host.asked();
    assert_eq!(asked[0].resource, ResourceKind::Session);
    assert_eq!(asked[0].verb, Verb::Create);
    assert_eq!(asked[0].target.as_deref(), Some(session.as_str()));
}

#[tokio::test]
async fn an_empty_question_is_none() {
    let (around, uc) = allowed();
    uc.open(&alice(), &deep(), Some("  "), false).await.unwrap();
    let record = around.registry.all().pop().unwrap();
    assert_eq!(record.session.config.prompt, None);
    assert_eq!(uc.status(&alice()).await.last_question, None);
}

#[tokio::test]
async fn one_agent_per_actor_and_another_one_replaces_it_only_when_asked() {
    let (around, uc) = allowed();
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    let (first, _) = around.last();
    uc.open(&Actor::LocalOperator, &deep(), None, false)
        .await
        .unwrap();

    let again = uc.open(&alice(), &custom("claude"), None, false).await;
    match again {
        Err(SupportError::AlreadyOpen(Some(agent))) => assert_eq!(agent.label, "Deep"),
        other => panic!("{other:?}"),
    }
    // A replacement refused closes nothing.
    assert_eq!(
        uc.open(&alice(), &custom("copilot"), None, true).await,
        Err(SupportError::Choice(ChoiceRefusal::NotInstalled(
            "copilot".into()
        )))
    );
    assert!(!around
        .runs
        .gestures()
        .iter()
        .any(|g| g.starts_with("terminate")));
    let replaced = uc
        .open(&alice(), &custom("claude"), None, true)
        .await
        .unwrap();
    assert_eq!(replaced.agent.label, "Custom");
    let gestures = around.runs.gestures();
    let ended = format!("terminate {first}");
    assert_eq!(
        gestures
            .iter()
            .filter(|g| g.starts_with("terminate"))
            .count(),
        1
    );
    assert!(gestures.contains(&ended), "{gestures:?}");
    let live = |actor: &Actor| {
        let key = support_session_name_of(actor);
        let all = around.registry.all();
        all.iter()
            .filter(|r| r.is_live() && r.session.key == key)
            .count()
    };
    assert_eq!((live(&alice()), live(&Actor::LocalOperator)), (1, 1));
}

#[tokio::test]
async fn two_openings_at_once_leave_one_agent() {
    let (around, uc) = allowed();
    let (actor, choice) = (alice(), deep());
    let (one, two) = tokio::join!(
        uc.open(&actor, &choice, None, false),
        uc.open(&actor, &choice, None, false)
    );
    assert!(one.is_ok() != two.is_ok(), "{one:?} {two:?}");
    assert_eq!(around.registry.all().len(), 1);
}

#[tokio::test]
async fn an_agent_gone_with_its_runner_is_ended_for_good_when_another_opens() {
    let (around, uc) = allowed();
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    let (first, _) = around.last();
    around.runs.gone(&first);
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    assert!(
        around
            .runs
            .gestures()
            .contains(&format!("terminate {first}")),
        "back with its Runner, it would be a second one"
    );
}

#[tokio::test]
async fn a_choice_that_resolves_to_no_agent_is_refused_with_its_reason() {
    let (around, uc) = allowed();
    for (choice, refusal) in [
        (
            custom("copilot"),
            ChoiceRefusal::NotInstalled("copilot".into()),
        ),
        (
            custom("ghost"),
            ChoiceRefusal::UnknownHarness("ghost".into()),
        ),
        (
            AgentChoice::Profile {
                profile_id: "gone".into(),
            },
            ChoiceRefusal::UnknownProfile("gone".into()),
        ),
        (AgentChoice::Inherit, ChoiceRefusal::Inherit),
    ] {
        let refused = Err(SupportError::Choice(refusal));
        assert_eq!(uc.would_open(&alice(), &choice).await.map(drop), refused);
        let opened = uc.open(&alice(), &choice, Some("hi"), false).await;
        assert_eq!(opened.map(drop), refused);
    }
    assert!(around.registry.all().is_empty());
}

#[tokio::test]
async fn without_a_runner_to_carry_it_it_does_not_open_and_says_why() {
    let (around, uc) = allowed();
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    let why = AssignmentRefusal::new("no_runner", "No Runner is connected");
    *around.runs.nowhere.lock().unwrap() = Some(why.clone());
    let refused = SupportError::Nowhere {
        harness: "claude".into(),
        refusal: why,
    };
    assert_eq!(uc.would_open(&alice(), &deep()).await, Err(refused.clone()));
    assert_eq!(
        uc.open(&alice(), &deep(), None, true).await.map(drop),
        Err(refused)
    );
    assert!(uc.status(&alice()).await.alive, "the open one stays");
    assert_eq!(around.runs.gestures().len(), 1, "nothing else happened");
}

#[tokio::test]
async fn on_a_provided_runner_what_this_machine_lacks_refuses_nothing() {
    let (around, uc) = allowed();
    *around.runs.runner.lock().unwrap() = Some("far-1".into());
    let place = uc.would_open(&alice(), &custom("copilot")).await;
    assert_eq!(place, Ok(SupportPlace::On("far-1".into())));
    uc.open(&alice(), &custom("copilot"), None, false)
        .await
        .unwrap();
    assert_eq!(uc.status(&alice()).await.runner.as_deref(), Some("far-1"));
}

#[tokio::test]
async fn an_agent_in_preparation_shows_its_question_and_is_asked_nothing() {
    let (around, uc) = allowed();
    *around.runs.preparing.lock().unwrap() = true;
    uc.open(&alice(), &deep(), Some("which Runs wait?"), false)
        .await
        .unwrap();
    let (run_id, terminal) = around.last();
    let status = uc.status(&alice()).await;
    assert_eq!(status.phase, Some(SupportPhase::Preparing));
    assert_eq!(status.last_question.as_deref(), Some("which Runs wait?"));
    assert_eq!(status.run_id.as_deref(), Some(run_id.as_str()));
    assert_eq!(status.terminal.as_deref(), Some(terminal.as_str()));
    assert_eq!(
        uc.ask(&alice(), "and now?").await,
        Err(SupportError::Preparing)
    );
    around.runs.prepared(&run_id);
    assert_eq!(uc.status(&alice()).await.phase, Some(SupportPhase::Ready));
}

#[tokio::test]
async fn a_question_goes_into_the_live_agent_as_the_person_types_it() {
    let (around, uc) = allowed();
    assert_eq!(uc.ask(&alice(), "hi").await, Err(SupportError::NotOpen));
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    assert_eq!(
        uc.ask(&alice(), "  \n").await,
        Err(SupportError::EmptyQuestion)
    );

    let (run_id, terminal) = around.last();
    around.runs.awaits(&run_id);
    let session = uc.ask(&alice(), " how many Pipelines? ").await.unwrap();
    assert_eq!(
        around.tmux.pasted_without_enter.lock().unwrap().as_slice(),
        [(terminal.clone(), "how many Pipelines?".to_string())]
    );
    assert_eq!(
        around.tmux.entered.lock().unwrap().as_slice(),
        std::slice::from_ref(&terminal)
    );
    assert_eq!(
        uc.status(&alice()).await.last_question.as_deref(),
        Some("how many Pipelines?")
    );
    let lifted = around.waits.resumed.lock().unwrap().clone();
    assert_eq!(lifted.len(), 1, "it no longer waits for its person");
    assert_eq!(lifted[0].0, run_id);
    // A paste tmux refuses is said, not taken for asked.
    *around.tmux.refuse_paste.lock().unwrap() = true;
    assert_eq!(
        uc.ask(&alice(), "again?").await,
        Err(SupportError::NotDelivered)
    );
    let asked = around.host.asked();
    let ask = asked
        .iter()
        .find(|o| o.verb == Verb::Action("ask".into()))
        .unwrap();
    assert_eq!(ask.target.as_deref(), Some(session.as_str()));
}

#[tokio::test]
async fn set_aside_it_resumes_with_the_question_or_without_one() {
    let (around, uc) = allowed();
    *around.runs.runner.lock().unwrap() = Some("far-1".into());
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    let (run_id, _) = around.last();
    around.runs.set_aside(&run_id);
    let status = uc.status(&alice()).await;
    assert_eq!(status.phase, Some(SupportPhase::SetAside));
    assert!(!status.set_aside.unwrap().resuming);

    uc.ask(&alice(), "still there?").await.unwrap();
    let gestures = around.runs.gestures();
    assert_eq!(
        gestures.last().unwrap(),
        &format!("resume `still there?` {run_id}")
    );
    assert!(around.tmux.pasted_without_enter.lock().unwrap().is_empty());
    let status = uc.status(&alice()).await;
    assert_eq!(status.phase, Some(SupportPhase::Ready));
    assert_eq!(status.last_question.as_deref(), Some("still there?"));

    around.runs.set_aside(&run_id);
    uc.resume(&alice()).await.unwrap();
    let gestures = around.runs.gestures();
    assert_eq!(gestures.last().unwrap(), &format!("resume {run_id}"));
    // Nothing to resume: left as it is.
    uc.resume(&alice()).await.unwrap();
    assert_eq!(around.runs.gestures().len(), gestures.len());
}

#[tokio::test]
async fn a_resume_refused_says_why_and_keeps_it_set_aside() {
    let (around, uc) = allowed();
    uc.open(&alice(), &deep(), None, false).await.unwrap();
    let (run_id, _) = around.last();
    around.runs.set_aside(&run_id);
    *around.runs.refuse_next.lock().unwrap() = Some(pdo_extension_api::HostedRefusal::new(
        409,
        "No Runner is connected",
    ));
    assert_eq!(
        uc.ask(&alice(), "hello?").await,
        Err(SupportError::NotResumed("No Runner is connected".into()))
    );
    let status = uc.status(&alice()).await;
    assert_eq!(status.phase, Some(SupportPhase::SetAside));
    assert_eq!(status.last_question, None, "it was not asked");
}

#[tokio::test]
async fn the_status_says_the_agent_while_it_lives_and_remembers_the_last_choice() {
    let (around, uc) = allowed();
    let before = uc.status(&alice()).await;
    assert!(!before.alive);
    assert_eq!(before.agent, None);
    assert_eq!(before.last_choice, None);

    uc.open(&alice(), &deep(), Some("one?"), false)
        .await
        .unwrap();
    let open = uc.status(&alice()).await;
    assert!(open.alive);
    assert_eq!(open.agent.unwrap().label, "Deep");
    assert_eq!(open.last_choice, Some(deep()));

    // A daemon restarted reads the same record.
    let reread = around.support(Arc::new(Agents)).status(&alice()).await;
    assert!(reread.alive);
    assert_eq!(reread.last_choice, Some(deep()));

    assert_eq!(uc.close(&alice()).await, Ok(true));
    let closed = uc.status(&alice()).await;
    assert!(!closed.alive);
    assert_eq!(closed.agent, None);
    assert_eq!(closed.phase, None);
    assert_eq!(closed.last_choice, Some(deep()), "the last choice stays");
    assert_eq!(closed.last_question.as_deref(), Some("one?"));
    assert_eq!(
        uc.close(&alice()).await,
        Ok(false),
        "closing none is no error"
    );
}

#[tokio::test]
async fn an_agent_that_did_not_start_leaves_none_open() {
    let (around, uc) = allowed();
    *around.runs.refuse_next.lock().unwrap() =
        Some(pdo_extension_api::HostedRefusal::new(500, "tmux is gone"));
    assert_eq!(
        uc.open(&alice(), &deep(), Some("one?"), false)
            .await
            .map(drop),
        Err(SupportError::Failed("tmux is gone".into()))
    );
    let status = uc.status(&alice()).await;
    assert!(!status.alive);
    assert_eq!(status.agent, None);
    assert_eq!(
        status.last_question.as_deref(),
        Some("one?"),
        "what was written is proposed again"
    );
}

#[tokio::test]
async fn a_refusing_extension_stops_every_gesture() {
    let around = Around::new(Host::refusing());
    let uc = around.support(Arc::new(Agents));
    let refused = |gesture: Result<(), SupportError>| {
        assert!(
            matches!(gesture, Err(SupportError::Refused(_))),
            "{gesture:?}"
        )
    };
    refused(uc.would_open(&alice(), &deep()).await.map(drop));
    refused(uc.open(&alice(), &deep(), None, false).await.map(drop));
    refused(uc.ask(&alice(), "hi").await.map(drop));
    refused(uc.resume(&alice()).await.map(drop));
    refused(uc.close(&alice()).await.map(drop));
    assert!(around.registry.all().is_empty());
}
