//! CORE-381: the caller's Défaut d'un Acteur — each Actor reads the profile it
//! chose, never another's; it names one of the instance's profiles or none;
//! only a person keeps one; no Operation is asked.

use pdo_kernel::Actor;
use pdo_settings::application::SettingsError;
use pdo_settings::domain::agent_default::ActorAgentDefault;

use crate::fakes::{profile, world};

fn identified(id: &str) -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: id.into(),
    }
}

fn naming(id: Option<&str>) -> ActorAgentDefault {
    ActorAgentDefault {
        profile_id: id.map(String::from),
    }
}

#[tokio::test]
async fn an_actor_reads_back_its_own_default_only() {
    let w = world();
    w.profiles
        .profiles
        .lock()
        .unwrap()
        .push(profile("cheap", "cheap", "claude"));
    let (alice, bob) = (identified("alice"), identified("bob"));
    assert_eq!(
        w.settings.agent_default(&alice).await.unwrap(),
        naming(None)
    );

    let kept = w
        .settings
        .set_agent_default(&alice, naming(Some(" cheap ")))
        .await
        .unwrap();
    assert_eq!(kept, naming(Some("cheap")));
    assert_eq!(w.settings.agent_default(&alice).await.unwrap(), kept);
    assert_eq!(w.settings.agent_default(&bob).await.unwrap(), naming(None));
    assert!(w.asked().is_empty(), "{:?}", w.asked());

    // None clears it: the instance applies again.
    w.settings
        .set_agent_default(&alice, naming(None))
        .await
        .unwrap();
    assert_eq!(
        w.settings.agent_default(&alice).await.unwrap(),
        naming(None)
    );
    assert!(w.actor_defaults.chosen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_unknown_profile_is_refused_and_stores_nothing() {
    let w = world();
    let me = Actor::LocalOperator;
    let err = w
        .settings
        .set_agent_default(&me, naming(Some("nope")))
        .await
        .unwrap_err();
    assert!(
        matches!(&err, SettingsError::Invalid(m) if m.contains("nope")),
        "{err:?}"
    );
    assert_eq!(w.settings.agent_default(&me).await.unwrap(), naming(None));
}

#[tokio::test]
async fn a_deleted_profile_stays_named_until_the_actor_changes_it() {
    let w = world();
    w.profiles
        .profiles
        .lock()
        .unwrap()
        .push(profile("cheap", "cheap", "claude"));
    let me = Actor::LocalOperator;
    w.settings
        .set_agent_default(&me, naming(Some("cheap")))
        .await
        .unwrap();
    w.profiles
        .profiles
        .lock()
        .unwrap()
        .retain(|p| p.id != "cheap");
    // The reference is live: the interface says `deleted`, the resolution
    // continues at the next tier.
    assert_eq!(
        w.settings.agent_default(&me).await.unwrap(),
        naming(Some("cheap"))
    );
}

#[tokio::test]
async fn only_a_person_keeps_a_default() {
    let w = world();
    let agent = Actor::Agent {
        run_id: "r1".into(),
        node_id: "n1".into(),
    };
    let err = w
        .settings
        .set_agent_default(&agent, naming(Some("default")))
        .await
        .unwrap_err();
    assert!(matches!(err, SettingsError::Invalid(_)), "{err:?}");
}

#[tokio::test]
async fn the_referents_of_a_profile_count_the_actors_who_chose_it() {
    let w = world();
    w.profiles
        .profiles
        .lock()
        .unwrap()
        .push(profile("cheap", "cheap", "claude"));
    for actor in [identified("alice"), identified("bob")] {
        w.settings
            .set_agent_default(&actor, naming(Some("cheap")))
            .await
            .unwrap();
    }
    let referents = w.settings.agent_profile_referents("cheap").await.unwrap();
    assert_eq!(referents.actor_defaults, 2);
}
