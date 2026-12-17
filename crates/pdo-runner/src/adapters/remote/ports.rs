//! The daemon's end of the port streams of a provided Runner (revision 7):
//! one connection of the proxy of a mount de port to the app on the Runner's
//! loopback, over the link the Runner opened.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Instant;

use super::{Pending, RemoteRunner};
use crate::application::registry::{PortConnection, PortRefused};
use crate::domain::contract::wire::StreamId;
use crate::domain::contract::{
    PortFrame, PortOpen, Reply, RunnerRequest, ToRunner, PORT_CHUNK_BYTES, PORT_STREAM_REVISION,
};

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

        // Registered before the request goes: the Runner's first bytes may
        // follow its answer at once.
        let (proxy_end, runner_end) = tokio::io::duplex(2 * PORT_CHUNK_BYTES);
        let stream = self.next_port_stream();
        let sender = self.me.clone();
        let pipe = self.ports.attach(
            stream,
            runner_end,
            Arc::new(move |frame| {
                sender
                    .upgrade()
                    .is_some_and(|runner| runner.send(&ToRunner::Port(frame)))
            }),
        );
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
        // Given up: the Runner is told (a Close), so a connection it makes
        // late is dropped there.
        let fail = |refused: PortRefused| {
            self.state().pending.remove(&id);
            self.ports.abort(stream);
            Err(refused)
        };
        if let Err(e) = self.send_on(&link, &request) {
            return fail(disconnected(format!("{e:#}")));
        }
        let heard = self.heard.load(Ordering::SeqCst);
        let silent = self.silent_at.load(Ordering::SeqCst) == heard + 1;
        let wait = if silent {
            self.wiring.timeouts.port_open_silent
        } else {
            self.wiring.timeouts.port_open
        };
        match tokio::time::timeout(wait, rx).await {
            Ok(Ok(Reply::Ok { .. })) => {
                pipe.start();
                Ok(proxy_end)
            }
            // The link closed or the Runner was lost meanwhile: the answer is
            // the daemon's, not the Runner's.
            Ok(Ok(Reply::Err { message })) if !self.still_linked(&link) => {
                fail(disconnected(message))
            }
            Ok(Ok(Reply::Err { message })) => fail(PortRefused::Refused {
                runner: runner.clone(),
                reason: self.as_shown(&message),
            }),
            Ok(Err(_)) => fail(disconnected("its link closed".into())),
            Err(_) => {
                // Silent only when nothing came during the whole wait: a
                // frame meanwhile, even one racing this line, keeps the
                // next wait full.
                self.silent_at.store(heard + 1, Ordering::SeqCst);
                let before = if silent {
                    ", nor the opening before"
                } else {
                    ""
                };
                fail(disconnected(format!(
                    "it did not answer within {}{before}",
                    said(wait)
                )))
            }
        }
    }

    /// Whether `link` is still the Runner's current one, the Runner not lost.
    fn still_linked(&self, link: &Arc<dyn pdo_extension_api::FrameLink>) -> bool {
        let state = self.state();
        state.lost.is_none() && state.link.as_ref().is_some_and(|l| Arc::ptr_eq(l, link))
    }

    fn next_port_stream(&self) -> StreamId {
        let mut state = self.state();
        let stream = state.next_stream;
        state.next_stream += 1;
        stream
    }

    /// A frame of the Runner on one of the streams.
    pub(super) fn on_port_frame(&self, frame: PortFrame) {
        self.ports.receive(frame);
    }

    /// The link closed or the Runner is lost: every stream ends, its
    /// connection with it.
    pub(super) fn close_port_streams(&self) {
        self.ports.close_all();
    }
}

/// `5 s` for whole seconds, `300 ms` or `1500 ms` otherwise.
fn said(wait: std::time::Duration) -> String {
    match wait.subsec_millis() {
        0 => format!("{} s", wait.as_secs()),
        _ => format!("{} ms", wait.as_millis()),
    }
}
