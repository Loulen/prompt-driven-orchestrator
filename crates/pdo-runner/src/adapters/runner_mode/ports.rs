//! The port streams of the daemon on this Runner (revision 7): each one a TCP
//! connection to `127.0.0.1:<port>` of this machine, never another host, its
//! bytes on the link ([`PortPipe`]).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use super::RunnerSide;
use crate::adapters::port_pipe::PortPipe;
use crate::domain::contract::wire::{RequestId, StreamId};
use crate::domain::contract::{FromRunner, PortFrame, PortOpen, Reply};

/// How long the connection to the app may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// How long an app may keep its side open once the daemon closed the stream.
const LINGER: Duration = Duration::from_secs(10);

/// The port streams open here, by stream.
#[derive(Default)]
pub(crate) struct Ports {
    open: Mutex<HashMap<StreamId, Arc<PortPipe>>>,
}

impl Ports {
    fn open_mut(&self) -> std::sync::MutexGuard<'_, HashMap<StreamId, Arc<PortPipe>>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Connect `open.port` in loopback and answer request `id`: ok once
    /// connected, the reason otherwise. The answer goes before any byte of
    /// the stream.
    pub(crate) fn open(side: &Arc<RunnerSide>, id: RequestId, open: PortOpen) {
        let side = side.clone();
        tokio::spawn(async move {
            let PortOpen { stream, port } = open;
            let connect = tokio::net::TcpStream::connect(("127.0.0.1", port));
            let reply = match tokio::time::timeout(CONNECT_TIMEOUT, connect).await {
                Ok(Ok(tcp)) => {
                    let _ = tcp.set_nodelay(true);
                    let pipe = side.ports.pipe(&side, stream, tcp);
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
            side.send(&FromRunner::Reply {
                id,
                reply: Reply::err(reply),
            });
        });
    }

    fn pipe(
        &self,
        side: &Arc<RunnerSide>,
        stream: StreamId,
        tcp: tokio::net::TcpStream,
    ) -> Arc<PortPipe> {
        let sender: Weak<RunnerSide> = Arc::downgrade(side);
        let closer = sender.clone();
        let pipe = PortPipe::spawn(
            stream,
            tcp,
            Arc::new(move |frame| {
                sender
                    .upgrade()
                    .is_some_and(|side| side.send(&FromRunner::Port(frame)))
            }),
            Box::new(move || {
                if let Some(side) = closer.upgrade() {
                    side.ports.open_mut().remove(&stream);
                }
            }),
        );
        self.open_mut().insert(stream, pipe.clone());
        pipe
    }

    /// A frame of the daemon on one of the streams.
    pub(crate) fn receive(side: &Arc<RunnerSide>, frame: PortFrame) {
        let stream = frame.stream();
        let Some(pipe) = side.ports.open_mut().get(&stream).cloned() else {
            return;
        };
        let close = matches!(frame, PortFrame::Close { .. });
        if !pipe.receive(frame) {
            side.ports.open_mut().remove(&stream);
            return;
        }
        if close {
            // What came before is written and the app told; an app that
            // keeps its side open is closed after a while.
            let side = Arc::downgrade(side);
            tokio::spawn(async move {
                tokio::time::sleep(LINGER).await;
                let Some(side) = side.upgrade() else { return };
                let mut open = side.ports.open_mut();
                if open.get(&stream).is_some_and(|p| Arc::ptr_eq(p, &pipe)) {
                    open.remove(&stream);
                }
            });
        }
    }

    /// The link closed: every stream ends.
    pub(crate) fn close_all(&self) {
        let open: Vec<Arc<PortPipe>> = self.open_mut().drain().map(|(_, pipe)| pipe).collect();
        for pipe in open {
            pipe.abort();
        }
    }
}
