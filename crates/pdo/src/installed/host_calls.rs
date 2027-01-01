//! The Host's methods as the daemon answers them over the channel: one
//! [`HostCall`] runs on the Host of the extension its secret names
//! (`Extensions::host_of`), so a method that depends on « the calling
//! extension » (the hosted sessions, the Appel entre Extensions) does the
//! same for an installed extension as for a compiled one.
//!
//! The synchronous methods run on a blocking thread: the hooks they ask of the
//! other extensions may wait for a process.

use std::sync::Arc;

use pdo_extension_api::channel::host::{encode_bytes, AuthorizationWire, HostCall};
use pdo_extension_api::{ExtensionEvent, Host};
use serde::Serialize;
use serde_json::Value;

/// Run `call` on `host`; the JSON the method's result is.
pub(super) async fn run(host: Arc<dyn Host>, call: HostCall) -> Result<Value, String> {
    match call {
        HostCall::RunCost { run_id } => json(host.run_cost(&run_id).await),
        HostCall::RunMergeState { run_id } => json(host.run_merge_state(&run_id).await),
        HostCall::Runs { actor, period } => json(host.runs(&actor, period).await),
        HostCall::RunEvents { actor, run_id } => json(host.run_events(&actor, &run_id).await),
        HostCall::RunSteering { actor, run_id } => json(host.run_steering(&actor, &run_id).await),
        HostCall::PipelineHarnesses { actor, query } => {
            json(host.pipeline_harnesses(&actor, query).await)
        }
        HostCall::PublicUrl => json(host.public_url().await),
        HostCall::CreateRun { actor, run } => json(host.create_run(&actor, run).await),
        HostCall::OpenSession { actor, open } => json(host.open_session(&actor, open).await),
        HostCall::TerminateSession { actor, key } => {
            json(host.terminate_session(&actor, &key).await)
        }
        HostCall::RelaunchSession { actor, key } => json(host.relaunch_session(&actor, &key).await),
        HostCall::ResumeSession { actor, key, answer } => {
            json(host.resume_session(&actor, &key, answer.as_deref()).await)
        }
        HostCall::ConfigureSession { actor, key, config } => {
            json(host.configure_session(&actor, &key, config).await)
        }
        HostCall::ZoomSession { actor, key, zoom } => {
            json(host.zoom_session(&actor, &key, zoom).await)
        }
        HostCall::TypeInSession { actor, key, text } => {
            json(host.type_in_session(&actor, &key, &text).await)
        }
        HostCall::ForgetSession { actor, key } => json(host.forget_session(&actor, &key).await),
        HostCall::WriteToNode { actor, write } => json(host.write_to_node(&actor, write).await),
        HostCall::CallExtension {
            actor,
            callee,
            name,
            payload,
        } => json(host.call_extension(&actor, &callee, &name, payload).await),
        // Synchronous: the other extensions' hooks may wait for a process.
        sync => tokio::task::spawn_blocking(move || run_sync(host.as_ref(), sync))
            .await
            .map_err(|e| format!("the host call panicked: {e}"))?,
    }
}

fn run_sync(host: &dyn Host, call: HostCall) -> Result<Value, String> {
    match call {
        HostCall::Authorize { actor, operation } => {
            json(AuthorizationWire::from(host.authorize(&actor, &operation)))
        }
        HostCall::Publish { mut event, guard } => {
            if let Some(read) = guard {
                event = ExtensionEvent::guarded_by(event, read);
            }
            host.publish(event);
            Ok(Value::Null)
        }
        HostCall::Applied { applied } => {
            host.applied(applied);
            Ok(Value::Null)
        }
        HostCall::OnCreate { actor, entity } => json(host.on_create(&actor, &entity)),
        HostCall::DisplayName { actor } => json(host.display_name(&actor)),
        HostCall::Catalogue => json(host.catalogue()),
        HostCall::ProjectName { project_id } => json(host.project_name(&project_id)),
        HostCall::RunProject { run_id } => json(host.run_project(&run_id)),
        HostCall::TriggersChanged => {
            host.triggers_changed();
            Ok(Value::Null)
        }
        HostCall::ImposeSandbox { floor } => {
            host.impose_sandbox(floor);
            Ok(Value::Null)
        }
        HostCall::Presences { run_id } => json(host.presences(&run_id)),
        HostCall::RunNames { run_id } => json(host.run_names(&run_id)),
        HostCall::RunWorktree { run_id } => json(host.run_worktree(&run_id)),
        HostCall::HostedSession { key } => json(host.hosted_session(&key)),
        HostCall::HostedPathRefused => json(host.hosted_path_refused()),
        HostCall::HostedSessions => json(host.hosted_sessions()),
        HostCall::LiveArtifacts { key } => json(host.live_artifacts(&key)),
        HostCall::LiveArtifact { key, path } => json(
            host.live_artifact(&key, &path)
                .map(|bytes| encode_bytes(&bytes)),
        ),
        other => Err(format!("{other:?} is not a synchronous call")),
    }
}

fn json<T: Serialize>(answer: T) -> Result<Value, String> {
    serde_json::to_value(answer).map_err(|e| format!("the answer cannot be written: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_api::{
        Actor, EntityRef, ExtensionEvent, HarnessesQuery, HostedConfig, NeutralHost, NewRun,
        NodeWrite, OpenSession, Operation, OperationApplied, ResourceKind, RunPeriod, Verb,
    };
    use serde_json::json;

    /// One call of every kind: a new method of the Host that is not routed
    /// shows here (it answers « not a synchronous call »).
    fn every_call() -> Vec<HostCall> {
        let actor = Actor::LocalOperator;
        let read = Operation::new(ResourceKind::Run, Verb::Read);
        let entity = EntityRef::new(ResourceKind::Run, "r1");
        let (key, run_id) = ("k".to_string(), "r1".to_string());
        vec![
            HostCall::Authorize {
                actor: actor.clone(),
                operation: read.clone(),
            },
            HostCall::Publish {
                event: ExtensionEvent::new("e", json!(1)),
                guard: Some(read.clone()),
            },
            HostCall::Applied {
                applied: OperationApplied::new(actor.clone(), read, None),
            },
            HostCall::OnCreate {
                actor: actor.clone(),
                entity,
            },
            HostCall::DisplayName {
                actor: actor.clone(),
            },
            HostCall::Catalogue,
            HostCall::CreateRun {
                actor: actor.clone(),
                run: NewRun::new("p", "go"),
            },
            HostCall::ProjectName {
                project_id: "p".into(),
            },
            HostCall::RunProject {
                run_id: run_id.clone(),
            },
            HostCall::TriggersChanged,
            HostCall::ImposeSandbox { floor: None },
            HostCall::Presences {
                run_id: run_id.clone(),
            },
            HostCall::RunCost {
                run_id: run_id.clone(),
            },
            HostCall::RunMergeState {
                run_id: run_id.clone(),
            },
            HostCall::RunNames {
                run_id: run_id.clone(),
            },
            HostCall::Runs {
                actor: actor.clone(),
                period: RunPeriod::new("a", "b"),
            },
            HostCall::RunEvents {
                actor: actor.clone(),
                run_id: run_id.clone(),
            },
            HostCall::RunSteering {
                actor: actor.clone(),
                run_id: run_id.clone(),
            },
            HostCall::PipelineHarnesses {
                actor: actor.clone(),
                query: HarnessesQuery::new("p"),
            },
            HostCall::RunWorktree {
                run_id: run_id.clone(),
            },
            HostCall::PublicUrl,
            HostCall::OpenSession {
                actor: actor.clone(),
                open: OpenSession::shell("s"),
            },
            HostCall::HostedSession { key: key.clone() },
            HostCall::HostedSessions,
            HostCall::TerminateSession {
                actor: actor.clone(),
                key: key.clone(),
            },
            HostCall::RelaunchSession {
                actor: actor.clone(),
                key: key.clone(),
            },
            HostCall::ConfigureSession {
                actor: actor.clone(),
                key: key.clone(),
                config: HostedConfig::default(),
            },
            HostCall::ZoomSession {
                actor: actor.clone(),
                key: key.clone(),
                zoom: 100,
            },
            HostCall::TypeInSession {
                actor: actor.clone(),
                key: key.clone(),
                text: "t".into(),
            },
            HostCall::ForgetSession {
                actor: actor.clone(),
                key: key.clone(),
            },
            HostCall::LiveArtifacts { key: key.clone() },
            HostCall::LiveArtifact {
                key,
                path: "a".into(),
            },
            HostCall::WriteToNode {
                actor: actor.clone(),
                write: NodeWrite::new("r1", "n", "go"),
            },
            HostCall::CallExtension {
                actor,
                callee: "x".into(),
                name: "n".into(),
                payload: json!(null),
            },
        ]
    }

    #[tokio::test]
    async fn every_method_of_the_host_is_routed() {
        for call in every_call() {
            let shown = format!("{call:?}");
            let answer = run(Arc::new(NeutralHost), call).await;
            assert!(answer.is_ok(), "{shown}: {answer:?}");
        }
    }

    #[tokio::test]
    async fn a_result_travels_as_its_serialized_form() {
        let refused = run(
            Arc::new(NeutralHost),
            HostCall::CreateRun {
                actor: Actor::LocalOperator,
                run: NewRun::new("p", "go"),
            },
        )
        .await
        .unwrap();
        assert_eq!(refused["Err"]["status"], 503);
        let bytes = run(
            Arc::new(NeutralHost),
            HostCall::LiveArtifact {
                key: "k".into(),
                path: "a".into(),
            },
        )
        .await
        .unwrap();
        assert_eq!(bytes["Err"]["status"], 503);
    }
}
