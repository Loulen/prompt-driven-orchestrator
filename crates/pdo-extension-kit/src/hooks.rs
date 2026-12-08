//! The hooks of the extension, served on the paths of the channel: the
//! daemon posts a hook's request as JSON to `/_pdo/hook/<name>` and reads its
//! answer, only for the hooks the extension declared.
//!
//! A hook runs on a blocking thread, so one that is slow holds nothing else
//! of the process (the handshake, the routes, another hook). A hook that
//! panics answers `500`: the daemon takes the neutral answer, as for a
//! compiled extension (`authorize` refuses). `on_event` is accepted at once and
//! delivered on the extension's own thread, in order, like a compiled one.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::Arc;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use pdo_extension_api::channel::*;
use pdo_extension_api::{
    Authorization, BugReportDestination, BugReportSent, Extension, GitEnv, GitOperation, GuardEnd,
    NodeEnv, NodeLaunch, SessionLaunch, TriggerRef,
};
use serde::Serialize;

/// How many events may wait for `on_event` before the next ones are dropped:
/// the daemon's own bound (`pdo-kernel`'s delivery), so a slow extension loses
/// events the same way, installed or compiled.
const EVENT_QUEUE: usize = 1024;

/// Run `hook` on a blocking thread and answer its result as JSON; a panic
/// answers `500`.
async fn answer<R: Serialize + Send + 'static>(
    extension: &Arc<dyn Extension>,
    hook: impl FnOnce(&dyn Extension) -> R + Send + 'static,
) -> Response {
    let extension = extension.clone();
    match tokio::task::spawn_blocking(move || hook(extension.as_ref())).await {
        Ok(result) => Json(result).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "the hook panicked").into_response(),
    }
}

/// A hook route: `POST` of a `$request`, answered by `$run`.
macro_rules! hook {
    ($router:ident, $extension:ident, $declared:ident, $hook:expr, $request:ty, |$e:ident, $r:ident| $run:expr) => {
        if $declared.as_ref().is_none_or(|set| set.contains($hook)) {
            let extension = $extension.clone();
            $router = $router.route(
                &$hook.path(),
                post(move |Json($r): Json<$request>| {
                    let extension = extension.clone();
                    async move { answer(&extension, move |$e| $run).await }
                }),
            );
        }
    };
}

/// The routes of the declared hooks (all of them when `declared` is `None`).
pub(crate) fn router(extension: &Arc<dyn Extension>, declared: &Option<HookSet>) -> Router {
    let mut router = Router::new();
    hook!(
        router,
        extension,
        declared,
        Hook::Identify,
        RequestHead,
        |e, head| { head.parts().and_then(|parts| e.identify(&parts)) }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::Admit,
        RequestHead,
        |e, head| { head.parts().map(|parts| e.admit(&parts)) }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::DisplayName,
        ActorRequest,
        |e, request| {
            DisplayAnswer {
                display: e.display_name(&request.actor),
            }
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::Authorize,
        AuthorizeRequest,
        |e, request| {
            let answer: Authorization = e.authorize(&request.actor, &request.operation);
            answer
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::OnCreate,
        CreateRequest,
        |e, request| {
            e.on_create_with_data(&request.actor, &request.entity, request.data.as_ref())
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::ValidateCreate,
        ValidateRequest,
        |e, request| {
            ValidateAnswer {
                refused: e
                    .validate_create(&request.actor, &request.kind, &request.value)
                    .err(),
            }
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::NodeEnv,
        NodeLaunch,
        |e, launch| {
            let env: NodeEnv = e.node_env(&launch);
            env
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::NodePreamble,
        NodeLaunch,
        |e, launch| {
            TextAnswer {
                text: e.node_preamble(&launch),
            }
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::SessionEnv,
        SessionLaunch,
        |e, launch| {
            let env: NodeEnv = e.session_env(&launch);
            env
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::SessionPreamble,
        SessionLaunch,
        |e, launch| {
            TextAnswer {
                text: e.session_preamble(&launch),
            }
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::TriggerSuspension,
        TriggerRef,
        |e, trigger| {
            TextAnswer {
                text: e.trigger_suspension(&trigger),
            }
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::GitEnv,
        GitOperation,
        |e, operation| {
            let env: GitEnv = e.git_env(&operation);
            env
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::BugReportDestinations,
        ActorRequest,
        |e, request| {
            let destinations: Vec<BugReportDestination> = e.bug_report_destinations(&request.actor);
            destinations
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::ReceiveBugReport,
        BugReportRequest,
        |e, request| {
            let sent: Result<BugReportSent, String> =
                e.receive_bug_report(&request.actor, &request.report);
            sent
        }
    );
    hook!(
        router,
        extension,
        declared,
        Hook::GuardEnded,
        GuardEnd,
        |e, end| {
            e.guard_ended(&end);
        }
    );
    if declared
        .as_ref()
        .is_none_or(|set| set.contains(Hook::OnEvent))
    {
        let queue = event_thread(extension.clone());
        router = router.route(
            &Hook::OnEvent.path(),
            post(move |Json(request): Json<EventRequest>| {
                let queue = queue.clone();
                async move {
                    match queue.try_send(request.event) {
                        Ok(()) | Err(TrySendError::Disconnected(_)) => {}
                        Err(TrySendError::Full(_)) => {
                            eprintln!("pdo extension: on_event lags {EVENT_QUEUE} events behind: event dropped");
                        }
                    }
                    StatusCode::NO_CONTENT
                }
            }),
        );
    }
    router
}

/// The thread `on_event` runs on: events in the order they came, a panic
/// logged and the next event delivered.
fn event_thread(extension: Arc<dyn Extension>) -> SyncSender<serde_json::Value> {
    let (queue, events) = sync_channel::<serde_json::Value>(EVENT_QUEUE);
    std::thread::Builder::new()
        .name("pdo-ext-events".into())
        .spawn(move || {
            for event in events {
                if catch_unwind(AssertUnwindSafe(|| extension.on_event(&event))).is_err() {
                    eprintln!("pdo extension: on_event panicked");
                }
            }
        })
        .expect("the thread of on_event starts");
    queue
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use pdo_extension_api::{Actor, Manifest, Operation, ResourceKind, Verb};
    use serde_json::{json, Value};
    use std::sync::Mutex;
    use std::time::Duration;
    use tower_service::Service;

    #[derive(Default)]
    struct Probe {
        events: Arc<Mutex<Vec<Value>>>,
        declared: Option<HookSet>,
    }

    impl Extension for Probe {
        fn manifest(&self) -> Manifest {
            Manifest::new("probe", "Probe", "0.1.0")
        }
        fn hooks(&self) -> Option<HookSet> {
            self.declared.clone()
        }
        fn authorize(&self, _: &Actor, operation: &Operation) -> Authorization {
            match operation.target.as_deref() {
                Some("boom") => panic!("asked to"),
                Some("no") => Authorization::deny("no for you").saying("Not today."),
                _ => Authorization::Allow,
            }
        }
        fn on_event(&self, event: &Value) {
            std::thread::sleep(Duration::from_millis(30));
            self.events.lock().unwrap().push(event.clone());
        }
    }

    async fn post_json(router: &mut Router, hook: Hook, body: Value) -> (StatusCode, Value) {
        let request = axum::http::Request::builder()
            .method("POST")
            .uri(hook.path())
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = router.call(request).await.unwrap();
        let status = response.status();
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    fn authorize_request(target: &str) -> Value {
        serde_json::to_value(AuthorizeRequest {
            actor: Actor::LocalOperator,
            operation: Operation::new(ResourceKind::Run, Verb::Create).on(target),
        })
        .unwrap()
    }

    #[tokio::test]
    async fn a_declared_hook_answers_what_the_extension_answers() {
        let extension: Arc<dyn Extension> = Arc::new(Probe::default());
        let mut router = router(&extension, &None);
        let (status, answer) =
            post_json(&mut router, Hook::Authorize, authorize_request("ok")).await;
        assert_eq!(
            (status, answer),
            (StatusCode::OK, json!({ "decision": "allow" }))
        );
        let (_, answer) = post_json(&mut router, Hook::Authorize, authorize_request("no")).await;
        assert_eq!(answer["decision"], json!("deny"));
        assert_eq!(answer["sentence"], json!("Not today."));
    }

    #[tokio::test]
    async fn a_hook_that_panics_answers_an_error_not_a_decision() {
        let extension: Arc<dyn Extension> = Arc::new(Probe::default());
        let mut router = router(&extension, &None);
        let (status, _) = post_json(&mut router, Hook::Authorize, authorize_request("boom")).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        // The process serves the next one.
        let (status, _) = post_json(&mut router, Hook::Authorize, authorize_request("ok")).await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn a_hook_the_extension_did_not_declare_has_no_route() {
        let probe = Probe {
            declared: Some(HookSet::of([Hook::OnEvent])),
            ..Probe::default()
        };
        let extension: Arc<dyn Extension> = Arc::new(probe);
        let mut router = router(&extension, &extension.hooks());
        let (status, _) = post_json(&mut router, Hook::Authorize, authorize_request("ok")).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _) = post_json(&mut router, Hook::OnEvent, json!({ "event": {} })).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }

    #[tokio::test]
    async fn events_are_accepted_at_once_and_delivered_in_order() {
        let probe = Probe::default();
        let seen = probe.events.clone();
        let extension: Arc<dyn Extension> = Arc::new(probe);
        let mut router = router(&extension, &None);
        let started = std::time::Instant::now();
        for n in 0..5 {
            let (status, _) =
                post_json(&mut router, Hook::OnEvent, json!({ "event": { "n": n } })).await;
            assert_eq!(status, StatusCode::NO_CONTENT);
        }
        assert!(
            started.elapsed() < Duration::from_millis(100),
            "the answers do not wait for the handler"
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while seen.lock().unwrap().len() < 5 {
            assert!(std::time::Instant::now() < deadline);
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let order: Vec<Value> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|e| e["n"].clone())
            .collect();
        assert_eq!(order, (0..5).map(|n| json!(n)).collect::<Vec<_>>());
    }
}
