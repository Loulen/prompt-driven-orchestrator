//! Each extension's [`Host`]: through it, an extension runs its own mutations
//! like the core's (amendment #34 of ADR-0081), and publishes to the others.

use std::sync::Weak;

use std::sync::Arc;

use pdo_extension_api::{
    ActorDisplay, Attributes, Authorization, CallRefused, DrainRequest, DrainingRunner, EntityRef,
    ExtensionCalling, ExtensionData, ExtensionEvent, HarnessesQuery, HarnessesUnread, Host,
    HostedConfig, HostedGesture, HostedRefusal, HostedSession, LiveArtifact, NewRun,
    NodeNotWritten, NodeRelaunch, NodeRelaunching, NodeWrite, NodeWriting, OpenSession,
    OperationApplied, PipelineHarnessesRead, Presence, PublicUrlRead, Resource, RunCostRead,
    RunCreation, RunEventsRead, RunMergeStateRead, RunNames, RunNotCreated, RunPeriod,
    RunSteeringRead, RunWorktree, RunsRead, SessionCapRead,
};

use super::{ExtensionHost, Extensions, HostedSessions, Registry};
use crate::event_bus::guarded;
use crate::{Actor, Operation};

/// The announcement of a change of the Triggers on `/ws`; without
/// `trigger_id`, it is about them all.
pub(super) const TRIGGER_UPDATED: &str = "trigger_updated";

/// The [`Host`] of one extension, `id`.
pub(super) struct ExtensionHostOf {
    pub(super) id: String,
    pub(super) registry: Weak<Registry>,
}

impl ExtensionHostOf {
    fn runner_signals(&self) -> Option<Arc<dyn super::runners::RunnerSignals>> {
        let registry = self.registry.upgrade()?;
        registry.runner_signals.get().cloned()
    }

    fn extensions(&self) -> Option<Extensions> {
        self.registry
            .upgrade()
            .map(|registry| Extensions { registry })
    }

    fn history(&self) -> Option<Arc<dyn super::RunHistory>> {
        self.registry
            .upgrade()
            .and_then(|registry| registry.run_history.get().cloned())
    }

    fn hosted(&self) -> Option<Arc<dyn HostedSessions>> {
        self.registry
            .upgrade()
            .and_then(|registry| registry.hosted.get().cloned())
    }
}

/// The answer of a gesture on a Session hébergée before the daemon plugged
/// what holds them.
fn not_hosted() -> HostedGesture {
    Box::pin(std::future::ready(Err(HostedRefusal::unavailable(
        NOT_HOSTED,
    ))))
}

/// The answer of a read of the history before the daemon plugged what reads
/// it.
fn no_history<T: Send + 'static>() -> pdo_extension_api::HistoryRead<T> {
    pdo_extension_api::HistoryUnread::unavailable(
        "the daemon reads no history yet (starting or stopping)",
    )
    .into_read()
}

const NOT_HOSTED: &str = "the daemon holds no hosted session yet (starting or stopping)";

impl Host for ExtensionHostOf {
    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
        let Some(extensions) = self.extensions() else {
            return Authorization::deny("the daemon is stopping");
        };
        let authorization = ExtensionHost::authorize(&extensions, actor, operation);
        match crate::authorization::decide(authorization, actor, operation) {
            Ok(()) => Authorization::Allow,
            Err(denied) => denied.into(),
        }
    }

    /// A guarded event rides the bus with its guard ([`guarded`]): `/ws`
    /// judges each connection by it, the extensions receive it without.
    fn publish(&self, event: ExtensionEvent) {
        if let Some(extensions) = self.extensions() {
            let message = event.to_event(&self.id);
            extensions.broadcast(match &event.guard {
                Some(read) => guarded(message, read),
                None => message,
            });
        }
    }

    fn applied(&self, applied: OperationApplied) {
        if let Some(extensions) = self.extensions() {
            extensions.broadcast(applied.to_event());
        }
    }

    fn on_create(&self, actor: &Actor, entity: &EntityRef) -> Attributes {
        self.extensions()
            .map(|extensions| {
                extensions.stamps(actor, entity, &ExtensionData::new(), Some(&self.id))
            })
            .unwrap_or_default()
    }

    fn display_name(&self, actor: &Actor) -> Option<ActorDisplay> {
        self.extensions()
            .and_then(|extensions| ExtensionHost::display_name(&extensions, actor))
    }

    fn catalogue(&self) -> Vec<Resource> {
        match self.extensions() {
            Some(extensions) => ExtensionHost::catalogue(&extensions),
            None => pdo_extension_api::core_resources(),
        }
    }

    fn project_name(&self, project_id: &str) -> Option<String> {
        self.registry
            .upgrade()?
            .project_names
            .get()?
            .name(project_id)
    }

    fn triggers_changed(&self) {
        if let Some(extensions) = self.extensions() {
            extensions.broadcast(serde_json::json!({ "type": TRIGGER_UPDATED }));
        }
    }

    fn presences(&self, run_id: &str) -> Vec<Presence> {
        self.registry
            .upgrade()
            .and_then(|registry| registry.run_views.get().cloned())
            .map(|views| views.presences(run_id))
            .unwrap_or_default()
    }

    fn run_cost(&self, run_id: &str) -> RunCostRead {
        let views = self
            .registry
            .upgrade()
            .and_then(|registry| registry.run_views.get().cloned());
        match views {
            Some(views) => views.run_cost(run_id),
            None => Box::pin(std::future::ready(None)),
        }
    }

    fn run_merge_state(&self, run_id: &str) -> RunMergeStateRead {
        let views = self
            .registry
            .upgrade()
            .and_then(|registry| registry.run_views.get().cloned());
        match views {
            Some(views) => views.run_merge_state(run_id),
            None => Box::pin(std::future::ready(None)),
        }
    }

    fn run_names(&self, run_id: &str) -> Option<RunNames> {
        self.registry
            .upgrade()
            .and_then(|registry| registry.run_views.get().cloned())
            .and_then(|views| views.run_names(run_id))
    }

    fn run_project(&self, run_id: &str) -> Option<String> {
        self.registry
            .upgrade()
            .and_then(|registry| registry.run_views.get().cloned())
            .and_then(|views| views.run_project(run_id))
    }

    fn run_worktree(&self, run_id: &str) -> Option<RunWorktree> {
        self.registry
            .upgrade()
            .and_then(|registry| registry.run_views.get().cloned())
            .and_then(|views| views.run_worktree(run_id))
    }

    fn pipeline_harnesses(&self, actor: &Actor, query: HarnessesQuery) -> PipelineHarnessesRead {
        let views = self
            .registry
            .upgrade()
            .and_then(|registry| registry.run_views.get().cloned());
        match views {
            Some(views) => views.pipeline_harnesses(actor.clone(), query),
            None => HarnessesUnread::unavailable(
                "the daemon resolves no pipeline yet (starting or stopping)",
            )
            .into_read(),
        }
    }

    fn runs(&self, actor: &Actor, period: RunPeriod) -> RunsRead {
        match self.history() {
            Some(history) => history.runs(actor, period),
            None => no_history(),
        }
    }

    fn run_events(&self, actor: &Actor, run_id: &str) -> RunEventsRead {
        match self.history() {
            Some(history) => history.run_events(actor, run_id),
            None => no_history(),
        }
    }

    fn run_steering(&self, actor: &Actor, run_id: &str) -> RunSteeringRead {
        match self.history() {
            Some(history) => history.run_steering(actor, run_id),
            None => no_history(),
        }
    }

    fn create_run(&self, actor: &Actor, run: NewRun) -> RunCreation {
        let runs = self
            .registry
            .upgrade()
            .and_then(|registry| registry.runs.get().cloned());
        match runs {
            Some(runs) => runs.create_run(&self.id, actor.clone(), run),
            None => Box::pin(std::future::ready(Err(RunNotCreated::unavailable(
                "the daemon creates no Run yet (starting or stopping)",
            )))),
        }
    }

    fn open_session(&self, actor: &Actor, open: OpenSession) -> HostedGesture {
        match self.hosted() {
            Some(hosted) => hosted.open(&self.id, actor.clone(), open),
            None => not_hosted(),
        }
    }

    fn hosted_session(&self, key: &str) -> Option<HostedSession> {
        self.hosted()?.read(&self.id, key)
    }

    fn hosted_sessions(&self) -> Vec<HostedSession> {
        self.hosted()
            .map(|hosted| hosted.list(&self.id))
            .unwrap_or_default()
    }

    fn terminate_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        match self.hosted() {
            Some(hosted) => hosted.terminate(&self.id, actor.clone(), key),
            None => not_hosted(),
        }
    }

    fn relaunch_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        match self.hosted() {
            Some(hosted) => hosted.relaunch(&self.id, actor.clone(), key),
            None => not_hosted(),
        }
    }

    fn configure_session(&self, actor: &Actor, key: &str, config: HostedConfig) -> HostedGesture {
        match self.hosted() {
            Some(hosted) => hosted.configure(&self.id, actor.clone(), key, config),
            None => not_hosted(),
        }
    }

    fn zoom_session(&self, actor: &Actor, key: &str, zoom: u16) -> HostedGesture {
        match self.hosted() {
            Some(hosted) => hosted.zoom(&self.id, actor.clone(), key, zoom),
            None => not_hosted(),
        }
    }

    fn type_in_session(&self, actor: &Actor, key: &str, text: &str) -> HostedGesture {
        match self.hosted() {
            Some(hosted) => hosted.type_text(&self.id, actor.clone(), key, text),
            None => not_hosted(),
        }
    }

    fn forget_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        match self.hosted() {
            Some(hosted) => hosted.forget(&self.id, actor.clone(), key),
            None => not_hosted(),
        }
    }

    fn live_artifacts(&self, key: &str) -> Result<Vec<LiveArtifact>, HostedRefusal> {
        match self.hosted() {
            Some(hosted) => hosted.live_artifacts(&self.id, key),
            None => Err(HostedRefusal::unavailable(NOT_HOSTED)),
        }
    }

    fn live_artifact(&self, key: &str, path: &str) -> Result<Vec<u8>, HostedRefusal> {
        match self.hosted() {
            Some(hosted) => hosted.live_artifact(&self.id, key, path),
            None => Err(HostedRefusal::unavailable(NOT_HOSTED)),
        }
    }

    fn write_to_node(&self, actor: &Actor, write: NodeWrite) -> NodeWriting {
        let writes = self
            .registry
            .upgrade()
            .and_then(|registry| registry.node_writes.get().cloned());
        match writes {
            Some(writes) => writes.write(actor.clone(), write),
            None => Box::pin(std::future::ready(Err(NodeNotWritten::unavailable(
                "the daemon writes into no Node session yet (starting or stopping)",
            )))),
        }
    }

    fn public_url(&self) -> PublicUrlRead {
        let urls = self
            .registry
            .upgrade()
            .and_then(|registry| registry.public_url.get().cloned());
        match urls {
            Some(urls) => urls.resolve(),
            None => super::unplugged_public_url(),
        }
    }

    fn session_cap(&self) -> SessionCapRead {
        let caps = self
            .registry
            .upgrade()
            .and_then(|registry| registry.session_cap.get().cloned());
        match caps {
            Some(caps) => caps.effective(),
            None => Box::pin(std::future::ready(None)),
        }
    }

    fn call_extension(
        &self,
        actor: &Actor,
        callee: &str,
        name: &str,
        payload: serde_json::Value,
    ) -> ExtensionCalling {
        match self.extensions() {
            Some(extensions) => {
                super::call::relay(&extensions, &self.id, actor, callee, name, payload)
            }
            None => Box::pin(std::future::ready(Err(CallRefused::unavailable(
                "the daemon is stopping",
            )))),
        }
    }

    fn runner_lost(&self, runner: &pdo_extension_api::RunnerId, detail: &str) {
        match self.runner_signals() {
            Some(losses) => losses.lost(runner, detail),
            None => tracing::warn!(
                "extension `{}` declared Runner `{runner}` lost ({detail}) before the daemon \
                 wired its Runs: nothing to interrupt",
                self.id
            ),
        }
    }

    fn runner_place_freed(&self) {
        // Before the daemon wired its Runs, nothing waits yet: its start
        // walks the waiting Runs anyway.
        if let Some(signals) = self.runner_signals() {
            signals.place_freed();
        }
    }

    fn set_aside_run(
        &self,
        request: pdo_extension_api::SetAsideRequest,
    ) -> pdo_extension_api::SettingAside {
        match self.runner_signals() {
            Some(signals) => signals.set_aside(request),
            None => super::runners::not_wired(),
        }
    }

    fn drain_runner(&self, request: DrainRequest) -> DrainingRunner {
        let signals = self.runner_signals();
        signals.map_or_else(super::runners::not_wired_drain, |s| s.drain(request))
    }

    fn relaunch_node(&self, request: NodeRelaunch) -> NodeRelaunching {
        let signals = self.runner_signals();
        signals.map_or_else(super::runners::not_wired_relaunch, |s| s.relaunch(request))
    }
}

/// What a panic said, when it said it with a string.
pub(super) fn panic_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("no message")
}
