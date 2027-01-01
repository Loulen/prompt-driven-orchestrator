//! Writing a guard: `trigger` × `write_guard`, asked only when a gesture sets,
//! changes, removes or tries one, and journaled for each.

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_platform::domain::audit::ActorHint;
use pdo_trigger::application::test_guard::GuardTestRequest;
use pdo_trigger::application::TriggerError;
use serde_json::{json, Value};

use crate::fakes::{request, world, World, REPO};

fn write_guard() -> Verb {
    Verb::Action("write_guard".into())
}

/// The guard questions asked so far, then forgotten.
fn guard_questions(w: &World) -> Vec<Operation> {
    std::mem::take(&mut *w.host.asked.lock().unwrap())
        .into_iter()
        .map(|(_, operation)| operation)
        .filter(|operation| operation.verb == write_guard())
        .collect()
}

/// A row of the audit journal: action, target, before, after.
type Row = (String, Option<String>, Option<Value>, Option<Value>);

/// The guard rows of the audit journal.
fn guard_rows(w: &World) -> Vec<Row> {
    w.audit
        .entries
        .lock()
        .unwrap()
        .iter()
        .filter(|row| row.action.starts_with("trigger.guard"))
        .map(|row| {
            (
                row.action.clone(),
                row.target_id.clone(),
                row.before.clone(),
                row.after.clone(),
            )
        })
        .collect()
}

async fn update(w: &World, id: &str, body: Value) -> Result<Option<String>, TriggerError> {
    w.triggers
        .update(
            &Actor::LocalOperator,
            ActorHint::Ui,
            id,
            serde_json::from_value(body).unwrap(),
        )
        .await
        .map(|trigger| trigger.guard_command)
}

#[tokio::test]
async fn a_trigger_is_created_with_a_guard_only_by_who_may_write_one() {
    let w = world();
    w.refuse_verb(write_guard());
    let refused = w
        .triggers
        .create(
            &Actor::LocalOperator,
            ActorHint::Ui,
            request(json!({ "guard_command": "exit 0" })),
        )
        .await
        .unwrap_err();
    assert!(matches!(refused, TriggerError::Refused(_)), "{refused:?}");
    assert!(w.store.all().is_empty());
    assert!(w.audit.entries.lock().unwrap().is_empty());

    // Without one, or with a blank one, there is nothing to ask.
    guard_questions(&w);
    w.create_standard().await;
    w.create(request(json!({ "guard_command": "  " }))).await;
    assert!(guard_questions(&w).is_empty());
    assert!(guard_rows(&w).is_empty());
}

#[tokio::test]
async fn a_guard_left_as_it_is_is_neither_asked_nor_touched() {
    let w = world();
    let guard = "test -f go &&\n  echo \"a  b\"\n";
    let id = w.create(request(json!({ "guard_command": guard }))).await;
    let stored = w.store.one(&id).unwrap().guard_command;
    w.refuse_verb(write_guard());
    guard_questions(&w);

    for body in [
        json!({ "name": "Renamed", "cron": "0 5 * * *" }),
        json!({ "name": "Again", "guard_command": stored }),
        json!({ "name": "And again", "guard_command": null }),
    ] {
        assert_eq!(update(&w, &id, body).await.unwrap(), stored);
    }
    assert!(guard_questions(&w).is_empty());
    assert_eq!(w.store.one(&id).unwrap().guard_command, stored);
}

#[tokio::test]
async fn setting_changing_and_removing_a_guard_each_asks_and_leaves_its_row() {
    let w = world();
    let id = w.create_standard().await;
    guard_questions(&w);
    let asked = Operation::new(ResourceKind::Trigger, write_guard()).on(id.clone());
    let guard = |command: &str| Some(json!({ "guard_command": command }));

    for command in ["exit 0", "exit 1", ""] {
        let after = update(&w, &id, json!({ "guard_command": command }))
            .await
            .unwrap();
        assert_eq!(after.unwrap_or_default(), command);
        assert_eq!(guard_questions(&w), vec![asked.clone()]);
    }
    let row = |action: &str, before, after| (action.to_string(), Some(id.clone()), before, after);
    assert_eq!(
        guard_rows(&w),
        vec![
            row("trigger.guard_set", None, guard("exit 0")),
            row("trigger.guard_changed", guard("exit 0"), guard("exit 1")),
            row("trigger.guard_removed", guard("exit 1"), None),
        ]
    );
}

#[tokio::test]
async fn a_refused_guard_write_changes_nothing_of_the_trigger() {
    let w = world();
    let id = w
        .create(request(json!({ "guard_command": "exit 0" })))
        .await;
    let before = w.store.one(&id).unwrap();
    w.refuse_verb(write_guard());
    for command in ["exit 1", ""] {
        let body = json!({ "name": "Renamed", "guard_command": command });
        let refused = update(&w, &id, body).await.unwrap_err();
        assert!(matches!(refused, TriggerError::Refused(_)), "{refused:?}");
    }
    assert_eq!(w.store.one(&id).unwrap(), before);
}

/// Another repository than the fixtures' own.
const ELSEWHERE: &str = "/repos/elsewhere";

#[tokio::test]
async fn a_trigger_with_a_guard_changes_repository_only_by_who_may_write_it() {
    let w = world();
    let id = w
        .create(request(json!({ "guard_command": "exit 0" })))
        .await;
    let before = w.store.one(&id).unwrap();
    w.refuse_verb(write_guard());
    guard_questions(&w);
    let asked = Operation::new(ResourceKind::Trigger, write_guard()).on(id.clone());
    for body in [
        json!({ "target_repo": ELSEWHERE }),
        json!({ "name": "Renamed", "target_repo": ELSEWHERE, "guard_command": "exit 0" }),
    ] {
        let refused = update(&w, &id, body).await.unwrap_err();
        assert!(matches!(refused, TriggerError::Refused(_)), "{refused:?}");
        assert_eq!(guard_questions(&w), vec![asked.clone()]);
    }
    assert_eq!(w.store.one(&id).unwrap(), before);

    *w.host.refuse_verb.lock().unwrap() = None;
    let body = json!({ "target_repo": ELSEWHERE });
    update(&w, &id, body).await.unwrap();
    let after = w.store.one(&id).unwrap();
    assert_eq!(after.target_repo.as_deref(), Some(ELSEWHERE));
}

#[tokio::test]
async fn a_repository_sent_back_as_it_is_or_with_no_guard_is_not_asked() {
    let w = world();
    let guarded = w
        .create(request(json!({ "guard_command": "exit 0" })))
        .await;
    let plain = w.create_standard().await;
    w.refuse_verb(write_guard());
    guard_questions(&w);
    for repo in [REPO.to_string(), format!(" {REPO}/ ")] {
        let body = json!({ "name": "Renamed", "cron": "0 5 * * *", "target_repo": repo });
        update(&w, &guarded, body).await.unwrap();
    }
    let body = json!({ "target_repo": ELSEWHERE });
    update(&w, &plain, body).await.unwrap();
    assert!(guard_questions(&w).is_empty());
}

#[tokio::test]
async fn a_guard_follows_its_repository_not_its_projet() {
    let w = world();
    w.projets.members.lock().unwrap().extend([
        (REPO.to_string(), "p1".to_string()),
        (REPO.to_string(), "p2".to_string()),
        (ELSEWHERE.to_string(), "p2".to_string()),
    ]);
    let guard = json!({ "project_id": "p1", "guard_command": "exit 0" });
    let id = w.create(request(guard)).await;
    guard_questions(&w);

    // Another Projet with another repository: asked in both.
    let both = json!({ "project_id": "p2", "target_repo": ELSEWHERE });
    update(&w, &id, both).await.unwrap();
    let places: Vec<_> = guard_questions(&w)
        .into_iter()
        .map(|q| q.projects)
        .collect();
    assert_eq!(places, vec![vec!["p1".to_string()], vec!["p2".to_string()]]);

    // The Projet alone: the guard still runs where it did.
    update(&w, &id, json!({ "project_id": null }))
        .await
        .unwrap();
    assert!(guard_questions(&w).is_empty());
    let after = w.store.one(&id).unwrap();
    assert_eq!(after.target_repo.as_deref(), Some(ELSEWHERE));
}

async fn attempt(w: &World) -> Result<(), TriggerError> {
    let req = GuardTestRequest {
        guard_command: " echo hi ".into(),
        target_repo: Some(REPO.into()),
        project_id: None,
    };
    w.triggers
        .test_guard(&Actor::LocalOperator, ActorHint::Cli, req)
        .await
        .map(|_| ())
}

#[tokio::test]
async fn a_try_is_refused_with_the_writing_and_journaled_when_it_runs() {
    let w = world();
    w.refuse_verb(write_guard());
    let refused = attempt(&w).await.unwrap_err();
    assert!(matches!(refused, TriggerError::Refused(_)), "{refused:?}");
    assert!(w.guard.ran.lock().unwrap().is_empty());
    assert!(guard_rows(&w).is_empty());

    *w.host.refuse_verb.lock().unwrap() = None;
    attempt(&w).await.unwrap();
    assert_eq!(
        guard_rows(&w),
        vec![(
            "trigger.guard_tested".into(),
            None,
            None,
            Some(json!({ "guard_command": "echo hi", "target_repo": REPO, "project_id": null })),
        )]
    );
}

#[tokio::test]
async fn a_guard_moved_and_changed_is_asked_in_both_projets() {
    let w = world();
    w.projets.members.lock().unwrap().extend([
        (REPO.to_string(), "p1".to_string()),
        (REPO.to_string(), "p2".to_string()),
    ]);
    let id = w.create(request(json!({ "project_id": "p1" }))).await;
    guard_questions(&w);
    update(
        &w,
        &id,
        json!({ "project_id": "p2", "guard_command": "exit 0" }),
    )
    .await
    .unwrap();
    let places: Vec<_> = guard_questions(&w)
        .into_iter()
        .map(|q| q.projects)
        .collect();
    assert_eq!(places, vec![vec!["p1".to_string()], vec!["p2".to_string()]]);
}
