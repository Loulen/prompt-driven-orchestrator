//! The port streams of the daemon on this Runner (revision 7): each one a TCP
//! connection to `127.0.0.1:<port>` of this machine, never another host, its
//! bytes on the link ([`PortStreams`]).

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::RunnerSide;
use crate::adapters::port_pipe::PortStreams;
use crate::domain::contract::wire::{RequestId, StreamId};
use crate::domain::contract::{FromRunner, PortFrame, PortOpen, Reply};

/// How long the connection to the app may take: on the loopback, a
/// connection is made or refused at once; a full backlog is waited on a little.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);

/// The port streams of this Runner.
#[derive(Default)]
pub(crate) struct Ports {
    streams: Arc<PortStreams>,
    /// The streams being opened: a Close of the daemon meanwhile (it gave up
    /// waiting) takes one out, and its connection is dropped once made.
    opening: Mutex<HashSet<StreamId>>,
}

impl Ports {
    fn opening(&self) -> std::sync::MutexGuard<'_, HashSet<StreamId>> {
        self.opening.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Connect `open.port` in loopback and answer request `id`: ok once
    /// connected, the reason otherwise. The answer goes before any byte of
    /// the stream.
    pub(crate) fn open(side: &Arc<RunnerSide>, id: RequestId, open: PortOpen) {
        let PortOpen { stream, port } = open;
        side.ports.opening().insert(stream);
        let side = side.clone();
        tokio::spawn(async move {
            let connect = tokio::net::TcpStream::connect(("127.0.0.1", port));
            let reply = match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
                Ok(Ok(tcp)) => {
                    if !side.ports.opening().remove(&stream) {
                        return;
                    }
                    let _ = tcp.set_nodelay(true);
                    let sender = Arc::downgrade(&side);
                    let pipe = side.ports.streams.attach(
                        stream,
                        tcp,
                        Arc::new(move |frame| {
                            sender
                                .upgrade()
                                .is_some_and(|side| side.send(&FromRunner::Port(frame)))
                        }),
                    );
                    side.send(&FromRunner::Reply {
                        id,
                        reply: Reply::ok(()),
                    });
                    pipe.start();
                    return;
                }
                Ok(Err(e)) => format!("nothing listens on 127.0.0.1:{port} ({e})"),
                Err(_) => format!(
                    "127.0.0.1:{port} took no connection within {} s",
                    CONNECT_TIMEOUT.as_secs()
                ),
            };
            side.ports.opening().remove(&stream);
            side.send(&FromRunner::Reply {
                id,
                reply: Reply::err(reply),
            });
        });
    }

    /// A frame of the daemon on one of the streams.
    pub(crate) fn receive(&self, frame: PortFrame) {
        let stream = frame.stream();
        let close = matches!(frame, PortFrame::Close { .. });
        if !self.streams.receive(frame) && close {
            self.opening().remove(&stream);
        }
    }

    /// The link closed: every stream ends.
    pub(crate) fn close_all(&self) {
        self.opening().clear();
        self.streams.close_all();
    }
}
