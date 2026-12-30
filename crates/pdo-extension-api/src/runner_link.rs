//! The link between the core and a provided Runner (ADR-0114): the frames an
//! extension transports without reading them, and its two ends.

use serde::{Deserialize, Serialize};

/// One message of the runner contract, as an extension carries it: the
/// version of the contract it is written in and its body. The extension
/// transports it as is (serialize the whole struct as JSON, for instance) and
/// never reads the body.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunnerFrame {
    /// The version of the runner contract the body is written in.
    pub protocol: u32,
    /// The core's message.
    pub body: serde_json::Value,
}

/// Why a frame could not be sent: the link is down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkDown(pub String);

impl std::fmt::Display for LinkDown {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "runner link down: {}", self.0)
    }
}

impl std::error::Error for LinkDown {}

/// One end of a link, as the core sends through it.
pub trait FrameLink: Send + Sync {
    /// Send one frame to the other end. Must not block for long: queue it.
    /// `Err` when the link is down; the core resends what must arrive once it
    /// is back.
    ///
    /// The core may call it from any thread, and then wait for the reply on
    /// that same thread: never from a worker of the daemon's tokio runtime,
    /// so a link whose `send` wakes a task of that runtime (a writer task fed
    /// by a channel) gets its frame written while the core waits. A caller of
    /// the core that waits for a Runner's reply from async code moves off the
    /// runtime's workers first (`spawn_blocking`).
    ///
    /// The core never sends a frame larger than 16 MiB once serialized as
    /// JSON (a WebSocket transport's default frame limit): a transport
    /// carries at least that much.
    fn send(&self, frame: RunnerFrame) -> Result<(), LinkDown>;

    /// Close the link. Nothing by default.
    fn close(&self) {}
}

/// Where an end of a link hands what it receives: the core's.
pub trait FrameSink: Send + Sync {
    /// A frame from the other end, in the order it was sent. Hand it from a
    /// thread of the extension's own (a reader thread), never from the
    /// daemon's runtime: the core waits for some replies on that runtime's
    /// threads. The core never blocks in it.
    fn frame(&self, frame: RunnerFrame);

    /// The link closed (the other end went away). The core stops sending
    /// through it; in the daemon, it asks the provider for a new link at its
    /// next command.
    fn closed(&self, _detail: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_round_trips_as_json_untouched() {
        let frame = RunnerFrame {
            protocol: 2,
            body: serde_json::json!({ "anything": [1, 2] }),
        };
        let json = serde_json::to_string(&frame).unwrap();
        assert_eq!(serde_json::from_str::<RunnerFrame>(&json).unwrap(), frame);
    }
}
