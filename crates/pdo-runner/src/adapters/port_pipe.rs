//! One end of a port stream (revision 7): a byte stream (the app's TCP
//! connection on the Runner, the proxy's end in the daemon) pumped onto the
//! link in chunks, and the chunks of the far end written into it.
//!
//! Back-pressure both ways: a chunk goes out only with a credit, of which
//! there are [`PORT_WINDOW`], and the far end gives one back
//! ([`PortFrame::Ack`]) once it wrote that chunk. The chunks of the far end
//! wait in a channel of that same bound: a peer that sends past its credits
//! breaks its stream, never the link.

use std::sync::{Arc, Mutex};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot, Semaphore};
use tokio::task::AbortHandle;

use crate::domain::contract::wire::StreamId;
use crate::domain::contract::{PortFrame, PORT_CHUNK_BYTES, PORT_WINDOW};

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
    tasks: Mutex<Vec<AbortHandle>>,
    /// Released by [`Self::start`]: nothing is read off the stream before.
    start: Mutex<Option<oneshot::Sender<()>>>,
}

impl PortPipe {
    /// The end of `stream` over `io`: what the far end sends is written into
    /// `io` at once; what `io` reads goes out with `send` once
    /// [`Self::start`]ed. `closed` runs once `io` reads no more (its end, an
    /// error, the link down): the stream's [`PortFrame::Close`] is sent
    /// before it.
    pub(crate) fn spawn<S>(
        stream: StreamId,
        io: S,
        send: SendFrame,
        closed: Box<dyn FnOnce() + Send>,
    ) -> Arc<Self>
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (mut reader, mut writer) = tokio::io::split(io);
        let (inbound, mut queued) = mpsc::channel::<Inbound>(PORT_WINDOW + 1);
        let credit = Arc::new(Semaphore::new(PORT_WINDOW));
        let (start, started) = oneshot::channel::<()>();
        let pipe = Arc::new(Self {
            stream,
            inbound,
            credit: credit.clone(),
            tasks: Mutex::default(),
            start: Mutex::new(Some(start)),
        });

        let acks = send.clone();
        let write = tokio::spawn(async move {
            while let Some(next) = queued.recv().await {
                match next {
                    Inbound::Data(bytes) => {
                        if writer.write_all(&bytes).await.is_err() {
                            break;
                        }
                        let _ = writer.flush().await;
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

        let read = tokio::spawn(async move {
            if started.await.is_ok() {
                let mut buf = vec![0u8; PORT_CHUNK_BYTES];
                loop {
                    let Ok(permit) = credit.acquire().await else {
                        break;
                    };
                    let n = match reader.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    permit.forget();
                    let bytes = buf[..n].to_vec();
                    if !send(PortFrame::Data { stream, bytes }) {
                        break;
                    }
                }
                send(PortFrame::Close { stream });
            }
            closed();
        });
        pipe.tasks_mut()
            .extend([write.abort_handle(), read.abort_handle()]);
        pipe
    }

    fn tasks_mut(&self) -> std::sync::MutexGuard<'_, Vec<AbortHandle>> {
        self.tasks.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Read off the stream from now on: once the far end knows the stream.
    pub(crate) fn start(&self) {
        let start = self.start.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(start) = start {
            let _ = start.send(());
        }
    }

    /// A frame of the far end. `false` when it broke the stream: more
    /// chunks than its credits.
    pub(crate) fn receive(&self, frame: PortFrame) -> bool {
        match frame {
            PortFrame::Data { bytes, .. } => {
                if self.inbound.try_send(Inbound::Data(bytes)).is_err() {
                    tracing::warn!(
                        "port stream {}: more chunks than credits, closed",
                        self.stream
                    );
                    self.abort();
                    return false;
                }
                true
            }
            PortFrame::Ack { .. } => {
                if self.credit.available_permits() < PORT_WINDOW {
                    self.credit.add_permits(1);
                }
                true
            }
            PortFrame::Close { .. } => {
                // Queued behind the data: a full queue means the peer broke
                // its credits, a closed one that the writer is done.
                let _ = self.inbound.try_send(Inbound::Close);
                true
            }
        }
    }

    /// End both ways now: the stream is dropped, nothing more is sent.
    pub(crate) fn abort(&self) {
        self.credit.close();
        for task in self.tasks_mut().drain(..) {
            task.abort();
        }
    }
}

impl Drop for PortPipe {
    fn drop(&mut self) {
        self.abort();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// Two ends joined as a link joins them: each frame of one reaches the
    /// other, through a channel.
    async fn joined() -> (tokio::io::DuplexStream, tokio::io::DuplexStream) {
        let (a_app, a_io) = tokio::io::duplex(1024);
        let (b_app, b_io) = tokio::io::duplex(1024);
        let (to_b, mut at_b) = mpsc::unbounded_channel::<PortFrame>();
        let (to_a, mut at_a) = mpsc::unbounded_channel::<PortFrame>();
        let a = PortPipe::spawn(
            1,
            a_io,
            Arc::new(move |f| to_b.send(f).is_ok()),
            Box::new(|| {}),
        );
        let b = PortPipe::spawn(
            1,
            b_io,
            Arc::new(move |f| to_a.send(f).is_ok()),
            Box::new(|| {}),
        );
        a.start();
        b.start();
        let (a2, b2) = (a.clone(), b.clone());
        tokio::spawn(async move {
            while let Some(f) = at_b.recv().await {
                b2.receive(f);
            }
        });
        tokio::spawn(async move {
            while let Some(f) = at_a.recv().await {
                a2.receive(f);
            }
        });
        // Kept alive by the forwarding tasks.
        std::mem::forget((a, b));
        (a_app, b_app)
    }

    #[tokio::test]
    async fn several_mib_cross_whole_both_ways_and_a_close_ends_the_far_read() {
        let (mut a, mut b) = joined().await;
        let sent: Vec<u8> = (0..5 * 1024 * 1024u32).map(|i| (i % 251) as u8).collect();
        let expected = sent.clone();
        let writer = tokio::spawn(async move {
            a.write_all(&sent).await.unwrap();
            a.shutdown().await.unwrap();
            a
        });
        let mut got = Vec::new();
        tokio::time::timeout(Duration::from_secs(20), b.read_to_end(&mut got))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(got.len(), expected.len());
        assert!(got == expected);
        b.write_all(b"back").await.unwrap();
        let mut a = writer.await.unwrap();
        let mut back = [0u8; 4];
        a.read_exact(&mut back).await.unwrap();
        assert_eq!(&back, b"back");
    }

    #[tokio::test]
    async fn no_chunk_goes_out_without_a_credit_nor_before_the_start() {
        let (mut app, io) = tokio::io::duplex(PORT_CHUNK_BYTES * 16);
        let (tx, mut out) = mpsc::unbounded_channel::<PortFrame>();
        let pipe = PortPipe::spawn(
            9,
            io,
            Arc::new(move |f| tx.send(f).is_ok()),
            Box::new(|| {}),
        );
        app.write_all(&vec![1u8; PORT_CHUNK_BYTES * 10])
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(out.try_recv().is_err(), "nothing before the start");
        pipe.start();
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut chunks = 0;
        while let Ok(frame) = out.try_recv() {
            match frame {
                PortFrame::Data { bytes, .. } => {
                    assert!(bytes.len() <= PORT_CHUNK_BYTES);
                    chunks += 1;
                }
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(chunks, PORT_WINDOW, "the window, no more");
        pipe.receive(PortFrame::Ack { stream: 9 });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(matches!(out.try_recv(), Ok(PortFrame::Data { .. })));
        assert!(out.try_recv().is_err(), "one credit, one chunk");
    }

    #[tokio::test]
    async fn a_peer_past_its_credits_breaks_its_stream() {
        let (_app, io) = tokio::io::duplex(16);
        let pipe = PortPipe::spawn(3, io, Arc::new(|_| true), Box::new(|| {}));
        let mut broke = false;
        for _ in 0..(PORT_WINDOW + 8) {
            if !pipe.receive(PortFrame::Data {
                stream: 3,
                bytes: vec![0; 64],
            }) {
                broke = true;
                break;
            }
        }
        assert!(broke);
    }
}
