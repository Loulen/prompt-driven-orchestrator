//! The extension's Host, over the channel: [`RemoteHost`] implements the
//! whole [`Host`] trait by asking the daemon (`HostCall`, one `POST` each), so
//! an extension written against the trait runs the same code compiled or
//! installed (CORE-455).
//!
//! Every call is a blocking round trip on the host socket, on the calling
//! thread, as a compiled host's synchronous methods are; the methods that
//! return futures run it on a blocking thread of the extension's runtime. A
//! daemon that cannot be reached (it stops, the extension is being removed)
//! fails cleanly: `authorize` refuses, the futures answer `503`, the reads
//! answer nothing.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use pdo_extension_api::channel::host::{decode_bytes, AuthorizationWire, HostCall, HOST_CALL_PATH};
use pdo_extension_api::channel::SECRET_HEADER;
use pdo_extension_api::{
    Actor, ActorDisplay, Attributes, Authorization, CallRefused, EntityRef, ExtensionCalling,
    ExtensionEvent, HarnessesQuery, HarnessesUnread, Host, HostedConfig, HostedGesture,
    HostedRefusal, HostedSession, LiveArtifact, NewRun, NodeNotWritten, NodeWrite, NodeWriting,
    OpenSession, Operation, OperationApplied, PipelineHarnessesRead, Presence, PublicUrlRead,
    Resource, RunCostRead, RunCreation, RunEventsRead, RunMergeStateRead, RunNames, RunNotCreated,
    RunPeriod, RunSteeringRead, RunWorktree, RunsRead, DEFAULT_PUBLIC_URL,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

/// How long a call to the daemon may wait for its answer: past it, the daemon
/// is taken for gone.
const PATIENCE: Duration = Duration::from_secs(600);

/// The Host of an installed extension.
#[derive(Clone)]
pub(crate) struct RemoteHost {
    socket: Arc<PathBuf>,
    secret: Arc<String>,
}

/// Why a call did not come back with an answer.
type Failure = String;

impl RemoteHost {
    pub(crate) fn new(socket: PathBuf, secret: String) -> Self {
        Self {
            socket: Arc::new(socket),
            secret: Arc::new(secret),
        }
    }

    /// One call, blocking.
    fn ask<T: DeserializeOwned>(&self, call: &HostCall) -> Result<T, Failure> {
        let body = serde_json::to_vec(call).map_err(|e| e.to_string())?;
        let (status, answer) = self.round_trip(&body).map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(format!(
                "the daemon answered {status} to a call to the host: {}",
                String::from_utf8_lossy(&answer)
            ));
        }
        serde_json::from_slice(&answer)
            .map_err(|e| format!("the daemon's answer is not as expected: {e}"))
    }

    fn round_trip(&self, body: &[u8]) -> std::io::Result<(u16, Vec<u8>)> {
        let mut stream = UnixStream::connect(self.socket.as_path())?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let head = format!(
            "POST {HOST_CALL_PATH} HTTP/1.1\r\nhost: pdo\r\n{SECRET_HEADER}: {}\r\n\
             content-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            self.secret,
            body.len()
        );
        stream.write_all(head.as_bytes())?;
        stream.write_all(body)?;
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw)?;
        parse_response(&raw)
    }

    /// `ask`, on a blocking thread, for the methods that return a future.
    fn ask_later<T, E>(
        &self,
        call: HostCall,
        unavailable: impl FnOnce(Failure) -> E + Send + 'static,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, E>> + Send>>
    where
        T: DeserializeOwned + Send + 'static,
        E: DeserializeOwned + Send + 'static,
    {
        let host = self.clone();
        Box::pin(async move {
            let answered = tokio::task::spawn_blocking(move || host.ask::<Result<T, E>>(&call))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
            match answered {
                Ok(answer) => answer,
                Err(why) => Err(unavailable(why)),
            }
        })
    }

    fn gesture(&self, call: HostCall) -> HostedGesture {
        self.ask_later::<HostedSession, HostedRefusal>(call, HostedRefusal::unavailable)
    }

    fn history<T>(&self, call: HostCall) -> pdo_extension_api::HistoryRead<T>
    where
        T: DeserializeOwned + Send + 'static,
    {
        self.ask_later::<T, pdo_extension_api::HistoryUnread>(
            call,
            pdo_extension_api::HistoryUnread::unavailable,
        )
    }

    /// A read that answers nothing when the daemon cannot be reached.
    fn read<T: DeserializeOwned + Default>(&self, call: HostCall) -> T {
        self.ask(&call).unwrap_or_else(|why| {
            tracing_free_log(&why);
            T::default()
        })
    }
}

/// The kit depends on no logger: a failure of a read shows on the standard
/// error, which the daemon keeps.
fn tracing_free_log(why: &str) {
    eprintln!("pdo extension: {why}");
}

/// Status and body of an HTTP/1.1 response read to its end.
fn parse_response(raw: &[u8]) -> std::io::Result<(u16, Vec<u8>)> {
    let bad = |what: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_string());
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| bad("the daemon closed the connection without an answer"))?;
    let head = std::str::from_utf8(&raw[..split]).map_err(|_| bad("the answer is not HTTP"))?;
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| bad("the answer has no status"))?;
    let chunked = lines.any(|line| {
        let line = line.to_ascii_lowercase();
        line.starts_with("transfer-encoding:") && line.contains("chunked")
    });
    let body = &raw[split + 4..];
    Ok((
        status,
        if chunked {
            unchunk(body)?
        } else {
            body.to_vec()
        },
    ))
}

fn unchunk(mut body: &[u8]) -> std::io::Result<Vec<u8>> {
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "a chunk is malformed");
    let mut out = Vec::new();
    loop {
        let eol = body.windows(2).position(|w| w == b"\r\n").ok_or_else(bad)?;
        let size = std::str::from_utf8(&body[..eol])
            .ok()
            .and_then(|hex| usize::from_str_radix(hex.split(';').next()?.trim(), 16).ok())
            .ok_or_else(bad)?;
        body = &body[eol + 2..];
        if size == 0 {
            return Ok(out);
        }
        if body.len() < size + 2 {
            return Err(bad());
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

impl Host for RemoteHost {
    fn authorize(&self, actor: &Actor, operation: &Operation) -> Authorization {
        let call = HostCall::Authorize {
            actor: actor.clone(),
            operation: operation.clone(),
        };
        match self.ask::<AuthorizationWire>(&call) {
            Ok(wire) => wire.into(),
            Err(why) => Authorization::deny(format!("the host cannot be reached: {why}")),
        }
    }

    fn publish(&self, event: ExtensionEvent) {
        let guard = event.guard.clone();
        let _: Result<Value, _> = self.ask(&HostCall::Publish { event, guard });
    }

    fn applied(&self, applied: OperationApplied) {
        let _: Result<Value, _> = self.ask(&HostCall::Applied { applied });
    }

    fn on_create(&self, actor: &Actor, entity: &EntityRef) -> Attributes {
        self.read(HostCall::OnCreate {
            actor: actor.clone(),
            entity: entity.clone(),
        })
    }

    fn display_name(&self, actor: &Actor) -> Option<ActorDisplay> {
        self.read(HostCall::DisplayName {
            actor: actor.clone(),
        })
    }

    fn catalogue(&self) -> Vec<Resource> {
        self.ask(&HostCall::Catalogue)
            .unwrap_or_else(|_| pdo_extension_api::core_resources())
    }

    fn create_run(&self, actor: &Actor, run: NewRun) -> RunCreation {
        self.ask_later::<String, RunNotCreated>(
            HostCall::CreateRun {
                actor: actor.clone(),
                run,
            },
            RunNotCreated::unavailable,
        )
    }

    fn project_name(&self, project_id: &str) -> Option<String> {
        self.read(HostCall::ProjectName {
            project_id: project_id.into(),
        })
    }

    fn run_project(&self, run_id: &str) -> Option<String> {
        self.read(HostCall::RunProject {
            run_id: run_id.into(),
        })
    }

    fn triggers_changed(&self) {
        let _: Result<Value, _> = self.ask(&HostCall::TriggersChanged);
    }

    fn presences(&self, run_id: &str) -> Vec<Presence> {
        self.read(HostCall::Presences {
            run_id: run_id.into(),
        })
    }

    fn run_cost(&self, run_id: &str) -> RunCostRead {
        let (host, run_id) = (self.clone(), run_id.to_string());
        Box::pin(async move {
            tokio::task::spawn_blocking(move || host.read(HostCall::RunCost { run_id }))
                .await
                .unwrap_or(None)
        })
    }

    fn run_merge_state(&self, run_id: &str) -> RunMergeStateRead {
        let (host, run_id) = (self.clone(), run_id.to_string());
        Box::pin(async move {
            tokio::task::spawn_blocking(move || host.read(HostCall::RunMergeState { run_id }))
                .await
                .unwrap_or(None)
        })
    }

    fn run_names(&self, run_id: &str) -> Option<RunNames> {
        self.read(HostCall::RunNames {
            run_id: run_id.into(),
        })
    }

    fn runs(&self, actor: &Actor, period: RunPeriod) -> RunsRead {
        self.history(HostCall::Runs {
            actor: actor.clone(),
            period,
        })
    }

    fn run_events(&self, actor: &Actor, run_id: &str) -> RunEventsRead {
        self.history(HostCall::RunEvents {
            actor: actor.clone(),
            run_id: run_id.into(),
        })
    }

    fn run_steering(&self, actor: &Actor, run_id: &str) -> RunSteeringRead {
        self.history(HostCall::RunSteering {
            actor: actor.clone(),
            run_id: run_id.into(),
        })
    }

    fn pipeline_harnesses(&self, actor: &Actor, query: HarnessesQuery) -> PipelineHarnessesRead {
        self.ask_later(
            HostCall::PipelineHarnesses {
                actor: actor.clone(),
                query,
            },
            HarnessesUnread::unavailable,
        )
    }

    fn run_worktree(&self, run_id: &str) -> Option<RunWorktree> {
        self.read(HostCall::RunWorktree {
            run_id: run_id.into(),
        })
    }

    fn public_url(&self) -> PublicUrlRead {
        let host = self.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || host.ask::<String>(&HostCall::PublicUrl))
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_else(|| DEFAULT_PUBLIC_URL.to_string())
        })
    }

    fn open_session(&self, actor: &Actor, open: OpenSession) -> HostedGesture {
        self.gesture(HostCall::OpenSession {
            actor: actor.clone(),
            open,
        })
    }

    fn hosted_session(&self, key: &str) -> Option<HostedSession> {
        self.read(HostCall::HostedSession { key: key.into() })
    }

    fn hosted_sessions(&self) -> Vec<HostedSession> {
        self.read(HostCall::HostedSessions)
    }

    fn terminate_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        self.gesture(HostCall::TerminateSession {
            actor: actor.clone(),
            key: key.into(),
        })
    }

    fn relaunch_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        self.gesture(HostCall::RelaunchSession {
            actor: actor.clone(),
            key: key.into(),
        })
    }

    fn configure_session(&self, actor: &Actor, key: &str, config: HostedConfig) -> HostedGesture {
        self.gesture(HostCall::ConfigureSession {
            actor: actor.clone(),
            key: key.into(),
            config,
        })
    }

    fn zoom_session(&self, actor: &Actor, key: &str, zoom: u16) -> HostedGesture {
        self.gesture(HostCall::ZoomSession {
            actor: actor.clone(),
            key: key.into(),
            zoom,
        })
    }

    fn type_in_session(&self, actor: &Actor, key: &str, text: &str) -> HostedGesture {
        self.gesture(HostCall::TypeInSession {
            actor: actor.clone(),
            key: key.into(),
            text: text.into(),
        })
    }

    fn forget_session(&self, actor: &Actor, key: &str) -> HostedGesture {
        self.gesture(HostCall::ForgetSession {
            actor: actor.clone(),
            key: key.into(),
        })
    }

    fn live_artifacts(&self, key: &str) -> Result<Vec<LiveArtifact>, HostedRefusal> {
        self.ask(&HostCall::LiveArtifacts { key: key.into() })
            .unwrap_or_else(|why| Err(HostedRefusal::unavailable(why)))
    }

    fn live_artifact(&self, key: &str, path: &str) -> Result<Vec<u8>, HostedRefusal> {
        let call = HostCall::LiveArtifact {
            key: key.into(),
            path: path.into(),
        };
        let content: Result<String, HostedRefusal> = self
            .ask(&call)
            .unwrap_or_else(|why| Err(HostedRefusal::unavailable(why)));
        content.and_then(|text| {
            decode_bytes(&text)
                .ok_or_else(|| HostedRefusal::unavailable("the daemon's file is not base64"))
        })
    }

    fn write_to_node(&self, actor: &Actor, write: NodeWrite) -> NodeWriting {
        self.ask_later(
            HostCall::WriteToNode {
                actor: actor.clone(),
                write,
            },
            |why| NodeNotWritten::unavailable(why),
        )
    }

    fn call_extension(
        &self,
        actor: &Actor,
        callee: &str,
        name: &str,
        payload: Value,
    ) -> ExtensionCalling {
        self.ask_later::<Value, CallRefused>(
            HostCall::CallExtension {
                actor: actor.clone(),
                callee: callee.into(),
                name: name.into(),
                payload,
            },
            CallRefused::unavailable,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_response_is_read_with_or_without_chunks() {
        let plain = b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}";
        assert_eq!(parse_response(plain).unwrap(), (200, b"{}".to_vec()));
        let chunked =
            b"HTTP/1.1 403 Forbidden\r\ntransfer-encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked).unwrap(), (403, b"abcde".to_vec()));
        assert!(parse_response(b"HTTP/1.1 200").is_err());
    }

    #[test]
    fn a_daemon_that_cannot_be_reached_refuses_and_answers_nothing() {
        let host = RemoteHost::new("/nonexistent/host.sock".into(), "s".into());
        let refused = host.authorize(
            &Actor::LocalOperator,
            &Operation::new(
                pdo_extension_api::ResourceKind::Project,
                pdo_extension_api::Verb::Read,
            ),
        );
        assert!(!refused.is_allowed());
        assert_eq!(host.project_name("p"), None);
        assert!(host.hosted_sessions().is_empty());
        assert_eq!(host.live_artifacts("k").unwrap_err().status, 503);
    }

    #[tokio::test]
    async fn the_futures_of_a_gone_daemon_answer_503() {
        let host = RemoteHost::new("/nonexistent/host.sock".into(), "s".into());
        let refused = host
            .create_run(&Actor::LocalOperator, NewRun::new("p", "go"))
            .await
            .unwrap_err();
        assert_eq!(refused.status, 503);
        let refused = host
            .call_extension(&Actor::LocalOperator, "x", "n", Value::Null)
            .await
            .unwrap_err();
        assert_eq!(
            (refused.status, refused.reason.as_str()),
            (503, "unavailable")
        );
        assert_eq!(host.public_url().await, DEFAULT_PUBLIC_URL);
    }
}
