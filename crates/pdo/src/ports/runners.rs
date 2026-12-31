//! What a Runner an extension provides needs from the daemon (CORE-388): its
//! own API, answering the calls the agents make on the Runner, and the
//! extensions' credentials for the git operations of a cloned workspace; and
//! what learns that such a Runner is lost (the Runs).

use std::sync::Arc;

use pdo_extension_api::{
    Actor, DrainCause, DrainRefusal, DrainRequest, DrainingRunner, GitOperation, GitOperationKind,
    NodeRelaunch, NodeRelaunching, RunnerId, SetAsideRefusal, SetAsideRequest, SettingAside,
    RELAUNCH_REFUSED, SET_ASIDE_FAILED,
};
use pdo_kernel::extension_host::{ExtensionHost, GitAddress, GitCredentials, RunnerSignals};
use pdo_run::Runs;
use pdo_runner::application::relay::{AgentApi, NetworkGit, RunOwner};
use pdo_runner::application::BoxFuture;
use pdo_runner::domain::contract::{AgentCall, AgentReply};

use super::Late;

/// The daemon's API, called on its own loopback: the call goes through the
/// whole router (identification, admission, authorization), as if the agent
/// had made it here.
pub(crate) struct LoopbackApi {
    pub(crate) base: String,
    pub(crate) client: reqwest::Client,
}

impl LoopbackApi {
    pub(crate) fn on_port(port: u16) -> Self {
        Self {
            base: format!("http://127.0.0.1:{port}"),
            client: reqwest::Client::new(),
        }
    }
}

impl AgentApi for LoopbackApi {
    fn call(&self, call: AgentCall) -> BoxFuture<'static, AgentReply> {
        let client = self.client.clone();
        let url = format!("{}{}", self.base, call.path);
        Box::pin(async move {
            let id = call.id;
            let failed = |status: u16, message: String| AgentReply {
                id,
                status,
                headers: vec![("content-type".into(), "text/plain".into())],
                body: message.into_bytes(),
            };
            let Ok(method) = reqwest::Method::from_bytes(call.method.as_bytes()) else {
                return failed(400, format!("unknown method {}", call.method));
            };
            let mut request = client.request(method, &url).body(call.body);
            for (name, value) in &call.headers {
                if name.eq_ignore_ascii_case("host") || name.eq_ignore_ascii_case("content-length")
                {
                    continue;
                }
                request = request.header(name, value);
            }
            match request.send().await {
                Ok(response) => {
                    let status = response.status().as_u16();
                    let headers = response
                        .headers()
                        .iter()
                        .filter_map(|(n, v)| {
                            v.to_str()
                                .ok()
                                .map(|v| (n.as_str().to_string(), v.to_string()))
                        })
                        .collect();
                    let body = response
                        .bytes()
                        .await
                        .map(|b| b.to_vec())
                        .unwrap_or_default();
                    AgentReply {
                        id,
                        status,
                        headers,
                        body,
                    }
                }
                Err(e) => failed(502, format!("the daemon did not answer its own API: {e}")),
            }
        })
    }
}

/// The extensions' credentials for a network git operation, for the Run's
/// creator (the local operator for a Run nobody is known to have created), in
/// its Projet if any.
pub(crate) struct ExtensionGit(pub(crate) Arc<dyn ExtensionHost>);

impl NetworkGit for ExtensionGit {
    fn credentials(&self, address: &GitAddress, owner: &RunOwner, clone: bool) -> GitCredentials {
        // The Runner's git is given the written address; the settings of the
        // daemon's machine only apply to what the daemon's git does.
        let (kind, url) = if clone {
            (GitOperationKind::Clone, address.written.as_str())
        } else {
            (GitOperationKind::Fetch, address.reached())
        };
        let actor = owner.actor.clone().unwrap_or(Actor::LocalOperator);
        let mut operation = GitOperation::new(actor, url, kind).at(address.clone());
        if let Some(project) = &owner.project {
            operation = operation.in_project(project);
        }
        self.0.git_credentials(&operation)
    }
}

/// What a provider signals about its Runners, as the extensions' `Host` says
/// it: a Runner lost (`runner_lost`), the Runs interrupt the nodes it held; a
/// place freed (`runner_place_freed`), the waiting Runs are asked again, and
/// the Runners declared lost are reached again (a Runner that links again
/// brings its places, CORE-502); a Run to set aside (`set_aside_run`,
/// ADR-0133), the Runs set it aside.
/// Called from whatever thread the extension signals on: the work runs on the
/// daemon's runtime.
pub(crate) struct RunsRunnerSignals {
    pub(crate) runs: Late<Runs>,
    pub(crate) runtime: Option<tokio::runtime::Handle>,
}

impl RunsRunnerSignals {
    fn runtime(&self) -> Option<tokio::runtime::Handle> {
        self.runtime
            .clone()
            .or_else(|| tokio::runtime::Handle::try_current().ok())
    }
}

impl RunnerSignals for RunsRunnerSignals {
    fn lost(&self, runner: &RunnerId, detail: &str) {
        let Ok(runs) = self.runs.get() else {
            return;
        };
        let (runner, detail) = (runner.clone(), detail.to_string());
        match self.runtime() {
            Some(handle) => {
                handle.spawn(async move { runs.runner_lost(&runner, &detail).await });
            }
            None => tracing::warn!("Runner `{runner}` lost outside the daemon's runtime"),
        }
    }

    fn place_freed(&self) {
        let Ok(runs) = self.runs.get() else {
            return;
        };
        match self.runtime() {
            Some(handle) => {
                handle.spawn(async move {
                    runs.walk_waiting_runs().await;
                    runs.reach_lost_runners().await;
                });
            }
            None => tracing::warn!("a Runner place freed outside the daemon's runtime"),
        }
    }

    fn set_aside(&self, request: SetAsideRequest) -> SettingAside {
        let refused = |why: &str| SetAsideRefusal::new(SET_ASIDE_FAILED, why);
        let Ok(runs) = self.runs.get() else {
            return Box::pin(std::future::ready(Err(refused(
                "the daemon is starting: nothing is set aside",
            ))));
        };
        let Some(handle) = self.runtime() else {
            return Box::pin(std::future::ready(Err(refused(
                "asked outside the daemon's runtime: nothing is set aside",
            ))));
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        handle.spawn(async move {
            let _ = tx.send(runs.set_aside(&request).await.map(|_| ()));
        });
        Box::pin(async move {
            rx.await
                .unwrap_or_else(|_| Err(refused("the daemon stopped before it was set aside")))
        })
    }

    fn drain(&self, request: DrainRequest) -> DrainingRunner {
        let (Ok(runs), Some(handle)) = (self.runs.get(), self.runtime()) else {
            return Box::pin(std::future::ready(Err(DrainRefusal::new(
                "the daemon is starting: no Runner is drained",
            ))));
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        handle.spawn(async move {
            let report = runs
                .drain_runner(&request.runner, request.turn_delay, DrainCause::Asked)
                .await;
            let _ = tx.send(report);
        });
        Box::pin(async move {
            rx.await
                .map_err(|_| DrainRefusal::new("the daemon stopped before the Runner was drained"))
        })
    }

    fn relaunch(&self, request: NodeRelaunch) -> NodeRelaunching {
        let refused = |why: &str| SetAsideRefusal::new(RELAUNCH_REFUSED, why);
        let (Ok(runs), Some(handle)) = (self.runs.get(), self.runtime()) else {
            return Box::pin(std::future::ready(Err(refused(
                "the daemon is starting: no node is relaunched",
            ))));
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        handle.spawn(async move {
            let _ = tx.send(runs.relaunch_node(&request).await);
        });
        Box::pin(async move {
            rx.await
                .unwrap_or_else(|_| Err(refused("the daemon stopped before it was relaunched")))
        })
    }
}
