//! One end of a port stream (revision 7): a byte stream (the app's TCP
//! connection on the Runner, the proxy's end in the daemon) pumped onto the
//! link in chunks, and the chunks of the far end written into it; and the
//! streams of one link, by number ([`PortStreams`]).
//!
//! Back-pressure both ways: a chunk goes out only with a credit of its stream,
//! of which there are [`PORT_WINDOW`], and one of the link's budget
//! ([`LINK_BUDGET`] chunks for every stream of the link), and the far end
//! gives both back ([`PortFrame::Ack`]) once it wrote that chunk. The chunks
//! of the far end wait in a channel of the stream's bound: a peer that sends
//! past its credits breaks its stream, never the link.
//!
//! An end that stops, whatever the cause, says so once ([`PortFrame::Close`]):
//! the far end then stops reading its own side, writes what came before, and
//! closes in turn.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, Notify, Semaphore};
use tokio::task::AbortHandle;

use crate::domain::contract::wire::StreamId;
use crate::domain::contract::{PortFrame, PORT_CHUNK_BYTES, PORT_WINDOW};

/// How many chunks every port stream of one link may have on their way at
/// once, in one direction: what queues at most ahead of the Run's control
/// traffic on that link (about 2.7 MB once in base64).
pub const LINK_BUDGET: usize = 32;

/// What an end sends on the link: `false` when the link is down.
pub(crate) type SendFrame = Arc<dyn Fn(PortFrame) -> bool + Send + Sync>;

/// What reaches an end from the far one.
enum Inbound {
    Data(Vec<u8>),
    /// The far end closed its side: what came before is written, then the
    /// stream's write side shut.
    Close,
}

/// One end of a port stream.
pub(crate) struct PortPipe {
    stream: StreamId,
    inbound: mpsc::Sender<Inbound>,
    credit: Arc<Semaphore>,
    /// The link's budget, shared by its streams.
    budget: Arc<Semaphore>,
    /// The chunks sent and not acknowledged yet: what goes back to the
    /// budget once the stream ends.
    unacked: Arc<AtomicUsize>,
    /// Stops the reading of the stream (the far end closed, a write failed).
    cancel: Arc<Notify>,
    tasks: Mutex<Vec<AbortHandle>>,
    /// Released by [`Self::start`]: nothing is read off the stream before.
    start: Mutex<Option<oneshot::Sender<()>>>,
    end: Arc<End>,
}

/// The end of a stream, said once: its [`PortFrame::Close`] sent, its
/// owner told.
struct End {
    stream: StreamId,
    done: AtomicBool,
    send: SendFrame,
    closed: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

impl End {
    fn finish(&self) {
        if self.done.swap(true, Ordering::SeqCst) {
            return;
        }
        (self.send)(PortFrame::Close {
            stream: self.stream,
        });
        let closed = self.closed.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(closed) = closed {
            closed();
        }
    }
}

impl PortPipe {
    /// The end of `stream` over `io`: what the far end sends is written into
    /// `io` at once; what `io` reads goes out with `send` once
    /// [`Self::start`]ed, within the credits of the stream and `budget`.
    /// `closed` runs once the stream ended, after its Close went.
    fn spawn<S>(
        stream: StreamId,
        io: S,
        send: SendFrame,
        budget: Arc<Semaphore>,
        closed: Box<dyn FnOnce() + Send>,
    ) -> Arc<Self>
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (mut reader, mut writer) = tokio::io::split(io);
        let (inbound, mut queued) = mpsc::channel::<Inbound>(PORT_WINDOW + 1);
        let credit = Arc::new(Semaphore::new(PORT_WINDOW));
        let unacked = Arc::new(AtomicUsize::new(0));
        let cancel = Arc::new(Notify::new());
        let (start, started) = oneshot::channel::<()>();
        let end = Arc::new(End {
            stream,
            done: AtomicBool::new(false),
            send: send.clone(),
            closed: Mutex::new(Some(closed)),
        });

        let (acks, stop) = (send.clone(), cancel.clone());
        let write = tokio::spawn(async move {
            while let Some(next) = queued.recv().await {
                match next {
                    Inbound::Data(bytes) => {
                        let written =
                            writer.write_all(&bytes).await.is_ok() && writer.flush().await.is_ok();
                        if !written {
                            // Nobody reads what comes: stop the other way too.
                            stop.notify_one();
                            break;
                        }
                        if !acks(PortFrame::Ack { stream }) {
                            break;
                        }
                    }
                    Inbound::Close => {
                        let _ = writer.shutdown().await;
                        break;
                    }
                }
            }
        });

        let (read_credit, read_budget, read_unacked) =
            (credit.clone(), budget.clone(), unacked.clone());
        let (read_end, stop) = (end.clone(), cancel.clone());
        let read = tokio::spawn(async move {
            if started.await.is_ok() {
                let mut buf = vec![0u8; PORT_CHUNK_BYTES];
                loop {
                    let n = tokio::select! {
                        _ = stop.notified() => break,
                        n = async {
                            let credit = read_credit.acquire().await.ok()?;
                            let budget = read_budget.acquire().await.ok()?;
                            let n = reader.read(&mut buf).await.ok().filter(|n| *n > 0)?;
                            credit.forget();
                            budget.forget();
                            read_unacked.fetch_add(1, Ordering::SeqCst);
                            Some(n)
                        } => n,
                    };
                    let Some(n) = n else { break };
                    let bytes = buf[..n].to_vec();
                    if !send(PortFrame::Data { stream, bytes }) {
                        break;
                    }
                }
            }
            read_end.finish();
        });
        Arc::new(Self {
            stream,
            inbound,
            credit,
            budget,
            unacked,
            cancel,
            tasks: Mutex::new(vec![write.abort_handle(), read.abort_handle()]),
            start: Mutex::new(Some(start)),
            end,
        })
    }

    /// Read off the stream from now on: once the far end knows the stream.
    pub(crate) fn start(&self) {
        let start = self.start.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(start) = start {
            let _ = start.send(());
        }
    }

    /// A frame of the far end.
    fn receive(&self, frame: PortFrame) {
        match frame {
            PortFrame::Data { bytes, .. } => match self.inbound.try_send(Inbound::Data(bytes)) {
                Ok(()) => {}
                // The writer stopped: what comes has nowhere to go.
                Err(mpsc::error::TrySendError::Closed(_)) => {}
                Err(mpsc::error::TrySendError::Full(_)) => {
                    tracing::warn!(
                        "port stream {}: more chunks than credits, closed",
                        self.stream
                    );
                    self.abort();
                }
            },
            PortFrame::Ack { .. } => {
                // An acknowledgement of nothing sent gives nothing back.
                let acked = self
                    .unacked
                    .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
                    .is_ok();
                if acked {
                    self.credit.add_permits(1);
                    self.budget.add_permits(1);
                }
            }
            PortFrame::Close { .. } => {
                // The far end reads no more: stop reading for it, write what
                // it sent before (queued ahead), then shut the write side.
                self.credit.close();
                self.cancel.notify_one();
                let _ = self.inbound.try_send(Inbound::Close);
            }
        }
    }

    /// End both ways now, the far end told: the stream is dropped.
    fn abort(&self) {
        self.credit.close();
        for task in self
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain(..)
        {
            task.abort();
        }
        self.end.finish();
    }
}

impl Drop for PortPipe {
    fn drop(&mut self) {
        // The writer drains what is queued, then ends; the budget the
        // stream still holds goes back to the link.
        self.cancel.notify_one();
        self.budget
            .add_permits(self.unacked.swap(0, Ordering::SeqCst));
    }
}

/// The port streams of one link, by number, within the link's budget.
pub(crate) struct PortStreams {
    open: Mutex<HashMap<StreamId, Arc<PortPipe>>>,
    budget: Arc<Semaphore>,
}

impl Default for PortStreams {
    fn default() -> Self {
        Self {
            open: Mutex::default(),
            budget: Arc::new(Semaphore::new(LINK_BUDGET)),
        }
    }
}

impl PortStreams {
    fn open_mut(&self) -> std::sync::MutexGuard<'_, HashMap<StreamId, Arc<PortPipe>>> {
        self.open.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The end of `stream` over `io`, kept until it ends; not
    /// [`PortPipe::start`]ed.
    pub(crate) fn attach<S>(
        self: &Arc<Self>,
        stream: StreamId,
        io: S,
        send: SendFrame,
    ) -> Arc<PortPipe>
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let me: Weak<Self> = Arc::downgrade(self);
        let pipe = PortPipe::spawn(
            stream,
            io,
            send,
            self.budget.clone(),
            Box::new(move || {
                if let Some(me) = me.upgrade() {
                    me.open_mut().remove(&stream);
                }
            }),
        );
        self.open_mut().insert(stream, pipe.clone());
        pipe
    }

    /// A frame of the far end; `false` when no such stream is open here.
    pub(crate) fn receive(&self, frame: PortFrame) -> bool {
        let pipe = self.open_mut().get(&frame.stream()).cloned();
        match pipe {
            Some(pipe) => {
                pipe.receive(frame);
                true
            }
            None => false,
        }
    }

    /// End `stream` now, the far end told.
    pub(crate) fn abort(&self, stream: StreamId) {
        let pipe = self.open_mut().remove(&stream);
        if let Some(pipe) = pipe {
            pipe.abort();
        }
    }

    /// The link closed or was replaced: every stream ends.
    pub(crate) fn close_all(&self) {
        let open: Vec<Arc<PortPipe>> = self.open_mut().drain().map(|(_, pipe)| pipe).collect();
        for pipe in open {
            pipe.abort();
        }
    }

    /// How many streams are open.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.open_mut().len()
    }
}

#[cfg(test)]
#[path = "port_pipe_tests.rs"]
mod tests;
