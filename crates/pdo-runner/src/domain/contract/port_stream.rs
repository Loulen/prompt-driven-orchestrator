//! The port stream of the runner contract (revision 7): one TCP connection of
//! the daemon to the app of a mount de port, carried over the link a Runner
//! opened, to `127.0.0.1:<port>` of the Runner's machine.
//!
//! The daemon opens it ([`PortOpen`], answered ok or refused with its reason),
//! then both ends send its bytes in chunks of at most [`PORT_CHUNK_BYTES`].
//! Each chunk is acknowledged once written on the far end ([`PortFrame::Ack`]):
//! an end never has more than [`PORT_WINDOW`] chunks unacknowledged, so a
//! slow reader holds back its writer instead of filling the link that the
//! Run's control traffic shares.

use serde::{Deserialize, Serialize};

use super::wire::StreamId;

/// The largest chunk of a port stream.
pub const PORT_CHUNK_BYTES: usize = 64 * 1024;

/// How many chunks of one port stream may be on their way, unacknowledged.
pub const PORT_WINDOW: usize = 4;

/// Open port stream `stream` to `127.0.0.1:port` on the Runner: answered with
/// null once connected, or the reason it was refused (nothing listens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortOpen {
    pub stream: StreamId,
    pub port: u16,
}

/// What crosses an open port stream, either way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "port", rename_all = "snake_case")]
pub enum PortFrame {
    /// Bytes of the connection, at most [`PORT_CHUNK_BYTES`].
    Data {
        stream: StreamId,
        #[serde(with = "super::codec::b64")]
        bytes: Vec<u8>,
    },
    /// One chunk of the other end written: one more may come.
    Ack { stream: StreamId },
    /// The sender's end of the connection closed: nothing more comes from
    /// it. From the daemon, the browser's connection is done and the Runner
    /// closes the app's; from the Runner, the app closed its side.
    Close { stream: StreamId },
}

impl PortFrame {
    pub fn stream(&self) -> StreamId {
        match self {
            PortFrame::Data { stream, .. }
            | PortFrame::Ack { stream }
            | PortFrame::Close { stream } => *stream,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::contract::wire::{from_frame, to_frame};
    use crate::domain::contract::{FromRunner, RunnerRequest, ToRunner};

    #[test]
    fn the_port_stream_round_trips_both_ways() {
        let open = ToRunner::Request {
            id: 1,
            request: Box::new(RunnerRequest::PortOpen(PortOpen {
                stream: 7,
                port: 5150,
            })),
        };
        assert_eq!(from_frame::<ToRunner>(to_frame(&open)).unwrap(), open);
        for frame in [
            PortFrame::Data {
                stream: 7,
                bytes: vec![0, 255, 10],
            },
            PortFrame::Ack { stream: 7 },
            PortFrame::Close { stream: 7 },
        ] {
            let to = ToRunner::Port(frame.clone());
            assert_eq!(from_frame::<ToRunner>(to_frame(&to)).unwrap(), to);
            let from = FromRunner::Port(frame.clone());
            assert_eq!(from_frame::<FromRunner>(to_frame(&from)).unwrap(), from);
            assert_eq!(frame.stream(), 7);
        }
        let json = serde_json::to_value(FromRunner::Port(PortFrame::Data {
            stream: 1,
            bytes: b"hi".to_vec(),
        }))
        .unwrap();
        assert_eq!(json["from_runner"], "port");
        assert_eq!(json["port"], "data");
        assert_eq!(json["bytes"], "aGk=");
    }

    #[test]
    fn a_full_chunk_fits_a_frame() {
        let chunk = ToRunner::Port(PortFrame::Data {
            stream: u64::MAX,
            bytes: vec![255; PORT_CHUNK_BYTES],
        });
        assert!(crate::domain::contract::wire::check_message(&chunk).is_ok());
    }
}
