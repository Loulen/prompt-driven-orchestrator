//! CORE-381: the coarse tiers of the agentic-profile chain — the Projet, the
//! Défaut d'un Acteur and the instance — as a spawn reads them.

use pdo_harness::agent_choice::{AgentChoice, Resolved, ResolvedCombo, Tier, Via};
use pdo_kernel::Actor;
use pdo_run::application::agent_chain::{author_of, CoarseTiers};
use pdo_run::application::ports::InstanceDefaults;
use pdo_run::domain::event::{Event, EventKind};
use pdo_run::domain::projection::project;
use pdo_run::domain::state::RunState;
use pdo_workspace::domain::project::{Project, StoredSetting};

use crate::fakes::*;

fn combo(harness: &str, model: &str, effort: &str) -> ResolvedCombo {
    ResolvedCombo {
        harness: harness.into(),
        model: Some(model.into()),
        effort: Some(effort.into()),
    }
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

fn seed_profiles(w: &World) {
    let mut profiles = w.settings.profiles.lock().unwrap();
    profiles.insert("cheap".into(), combo("claude", "claude-haiku-5-5", "high"));
    profiles.insert("all_purpose".into(), combo("claude", "opus", "medium"));
}

/// What the coarse tiers resolve to, without a Node nor a Run tier.
async fn resolve(w: &World, project: Option<&str>, actor: Option<&Actor>) -> Resolved {
    let coarse = CoarseTiers::read(&w.runs, project, actor).await;
    coarse.resolve(&coarse.tiers())
}

#[tokio::test]
async fn the_defaut_of_the_actor_supplies_harness_model_and_effort() {
    let w = world();
    seed_profiles(&w);
    w.settings
        .actor_defaults
        .lock()
        .unwrap()
        .push((alice(), "cheap".into()));
    let resolved = resolve(&w, None, Some(&alice())).await;
    assert_eq!(resolved.tier, Tier::Actor);
    assert_eq!(resolved.combo, combo("claude", "claude-haiku-5-5", "high"));
    assert_eq!(
        resolved.via,
        Via::Profile {
            profile_id: "cheap".into()
        }
    );
    // Another Actor, without a Défaut: today's behaviour, the floor.
    let resolved = resolve(&w, None, Some(&Actor::LocalOperator)).await;
    assert_eq!(resolved.tier, Tier::Default);
}

#[tokio::test]
async fn the_projet_profile_wins_over_the_defaut() {
    let w = world();
    seed_profiles(&w);
    w.settings
        .actor_defaults
        .lock()
        .unwrap()
        .push((alice(), "cheap".into()));
    let mut project = Project::named("p1", "Alpha");
    project.agent_choice = Some(StoredSetting(
        serde_json::to_string(&AgentChoice::Profile {
            profile_id: "all_purpose".into(),
        })
        .unwrap(),
    ));
    w.projects.0.lock().unwrap().push(project);
    let resolved = resolve(&w, Some("p1"), Some(&alice())).await;
    assert_eq!(resolved.tier, Tier::Project);
    assert_eq!(resolved.combo.model.as_deref(), Some("opus"));
}

#[tokio::test]
async fn a_deleted_defaut_resolves_at_the_instance() {
    let w = world();
    seed_profiles(&w);
    w.settings
        .actor_defaults
        .lock()
        .unwrap()
        .push((alice(), "gone".into()));
    *w.settings.defaults.lock().unwrap() = Some(InstanceDefaults {
        agent_choice: Some(AgentChoice::Profile {
            profile_id: "all_purpose".into(),
        }),
        ..Default::default()
    });
    let resolved = resolve(&w, None, Some(&alice())).await;
    assert_eq!(resolved.tier, Tier::Instance);
    assert_eq!(resolved.warnings.len(), 1);
    assert_eq!(resolved.warnings[0].tier, Tier::Actor);
}

/// A Run projected from its `RunStarted` carrying `payload`.
fn run_started(payload: serde_json::Value) -> RunState {
    project(&[Event {
        id: Some(1),
        run_id: "r1".into(),
        ts: "2026-11-30T00:00:00Z".into(),
        kind: EventKind::RunStarted,
        node_id: None,
        iter: None,
        payload: Some(payload),
    }])
    .expect("a projected Run")
}

#[test]
fn a_fired_run_takes_the_defaut_of_the_last_editor_else_its_creator() {
    // A Run older than both was recorded: no author, no Défaut.
    assert_eq!(author_of(&run_started(serde_json::json!({}))), None);
    let created = run_started(serde_json::json!({ "created_by": Actor::LocalOperator }));
    assert_eq!(author_of(&created), Some(&Actor::LocalOperator));
    let fired = run_started(serde_json::json!({
        "created_by": { "kind": "trigger", "trigger_id": "t1" },
        "trigger_editor": alice(),
    }));
    assert_eq!(author_of(&fired), Some(&alice()));
}
