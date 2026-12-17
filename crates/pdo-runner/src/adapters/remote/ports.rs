//! The daemon's end of the port streams of a provided Runner (revision 7):
//! one connection of the proxy of a mount de port to the app on the Runner's
//! loopback, over the link the Runner opened.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{Pending, RemoteRunner};
use crate::adapters::port_pipe::PortPipe;
use crate::application::registry::{PortConnection, PortRefused};
use crate::domain::contract::wire::StreamId;
use crate::domain::contract::{
    PortFrame, PortOpen, Reply, RunnerRequest, ToRunner, PORT_CHUNK_BYTES, PORT_STREAM_REVISION,
};

/// How long the Runner may take to answer the opening of a stream: its own
/// connection to the app takes at most 5 s.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);

impl RemoteRunner {
    /// One connection to `port` on the Runner's loopback.
    pub(super) async fn open_port_stream(&self, port: u16) -> Result<PortConnection, PortRefused> {
        let runner = self.name.clone();
        let disconnected = |reason: String| PortRefused::Disconnected {
            runner: runner.clone(),
            reason,
        };
        let me = self
            .me
            .upgrade()
            .ok_or_else(|| disconnected("gone".into()))?;
        let link = tokio::task::spawn_blocking(move || me.link())
            .await
            .map_err(|e| disconnected(e.to_string()))?
            .map_err(|e| disconnected(format!("{e:#}")))?;
        let (revision, fresh) = {
            let state = self.state();
            (state.revision, state.probes.fresh(Instant::now()))
        };
        if revision < PORT_STREAM_REVISION {
            return Err(PortRefused::TooOld { runner, revision });
        }
        if !fresh {
            return Err(disconnected(format!(
                "no heartbeat for {} s",
                self.wiring.timeouts.heartbeat.as_secs()
            )));
        }

        let (proxy_end, runner_end) = tokio::io::duplex(2 * PORT_CHUNK_BYTES);
        let stream = self.next_port_stream();
        let pipe = self.port_pipe(stream, runner_end);
        let id = {
            let mut state = self.state();
            let id = state.next_id;
            state.next_id += 1;
            id
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.state().pending.insert(id, Pending::Async(tx));
        let request = ToRunner::Request {
            id,
            request: Box::new(RunnerRequest::PortOpen(PortOpen { stream, port })),
        };
        let fail = |refused: PortRefused| {
            self.state().pending.remove(&id);
            self.state().ports.remove(&stream);
            pipe.abort();
            Err(refused)
        };
        if let Err(e) = self.send_on(&link, &request) {
            return fail(disconnected(format!("{e:#}")));
        }
        match tokio::time::timeout(OPEN_TIMEOUT, rx).await {
            Ok(Ok(Reply::Ok { .. })) => {
                pipe.start();
                Ok(proxy_end)
            }
            Ok(Ok(Reply::Err { message })) => fail(PortRefused::Refused {
                runner: runner.clone(),
                reason: self.as_shown(&message),
            }),
            Ok(Err(_)) => fail(disconnected("its link closed".into())),
            Err(_) => fail(disconnected(format!(
                "it did not answer within {} s",
                OPEN_TIMEOUT.as_secs()
            ))),
        }
    }

    fn next_port_stream(&self) -> StreamId {
        let mut state = self.state();
        let stream = state.next_stream;
        state.next_stream += 1;
        stream
    }

    /// The daemon's end of `stream`, kept until the proxy is done with it.
    fn port_pipe(&self, stream: StreamId, io: tokio::io::DuplexStream) -> Arc<PortPipe> {
        let (sender, closer) = (self.me.clone(), self.me.clone());
        let pipe = PortPipe::spawn(
            stream,
            io,
            Arc::new(move |frame| {
                sender
                    .upgrade()
                    .is_some_and(|runner| runner.send(&ToRunner::Port(frame)))
            }),
            Box::new(move || {
                if let Some(runner) = closer.upgrade() {
                    runner.state().ports.remove(&stream);
                }
            }),
        );
        self.state().ports.insert(stream, pipe.clone());
        pipe
    }

    /// A frame of the Runner on one of the streams.
    pub(super) fn on_port_frame(&self, frame: PortFrame) {
        let stream = frame.stream();
        let pipe = self.state().ports.get(&stream).cloned();
        if let Some(pipe) = pipe {
            if !pipe.receive(frame) {
                self.state().ports.remove(&stream);
            }
        }
    }

    /// The link closed or the Runner is lost: every stream ends, its
    /// connection with it.
    pub(super) fn close_port_streams(&self) {
        let open: Vec<Arc<PortPipe>> = self.state().ports.drain().map(|(_, p)| p).collect();
        for pipe in open {
            pipe.abort();
        }
    }
}
