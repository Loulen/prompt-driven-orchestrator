//! How a message of the runner contract becomes a frame an extension
//! carries, and back: JSON, its bytes in base64, its protocol version.

use serde::{Deserialize, Serialize};

/// What a Commande de nœud says in place of the daemon's URL: the Runner
/// writes its own relay of the daemon's API there.
pub const DAEMON_URL: &str = "@@PDO_RUNNER_DAEMON_URL@@";

/// `text` with the daemon's own URL (`http://localhost:<port>`,
/// `http://127.0.0.1:<port>`) written as [`DAEMON_URL`].
pub fn mark_daemon_url(text: &str, daemon_port: u16) -> String {
    text.replace(&format!("http://localhost:{daemon_port}"), DAEMON_URL)
        .replace(&format!("http://127.0.0.1:{daemon_port}"), DAEMON_URL)
}

/// Bytes as base64 on the wire: a JSON array of numbers is four times larger.
pub mod b64 {
    use base64::Engine;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        base64::engine::general_purpose::STANDARD
            .decode(text)
            .map_err(serde::de::Error::custom)
    }
}

/// A frame body for the extension to carry, in this build's newest version.
pub fn to_frame<T: Serialize>(message: &T) -> pdo_extension_api::RunnerFrame {
    to_frame_in(super::PROTOCOL_VERSION, message)
}

/// A frame body for the extension to carry, in the version its link settled
/// on ([`super::OLDEST_PROTOCOL`] before it did): a peer of an older spoken
/// version reads it.
pub fn to_frame_in<T: Serialize>(protocol: u32, message: &T) -> pdo_extension_api::RunnerFrame {
    pdo_extension_api::RunnerFrame {
        protocol,
        body: serde_json::to_value(message).unwrap_or(serde_json::Value::Null),
    }
}

/// The message a frame carries, or why it cannot be read (a version this
/// build does not speak, a malformed body).
pub fn from_frame<T: for<'de> Deserialize<'de>>(
    frame: pdo_extension_api::RunnerFrame,
) -> Result<T, String> {
    if !super::SPOKEN_PROTOCOLS.contains(&frame.protocol) {
        return Err(format!(
            "runner frame in protocol {}, this build speaks {:?}",
            frame.protocol,
            super::SPOKEN_PROTOCOLS
        ));
    }
    serde_json::from_value(frame.body).map_err(|e| format!("malformed runner frame: {e}"))
}

/// The largest frame the core sends (ADR-0114 §29): what a WebSocket
/// transport carries in one frame by default (tungstenite's
/// `max_frame_size`). A transport must carry at least this much.
pub const MAX_FRAME_BYTES: u64 = 16 * 1024 * 1024;

/// What the core keeps free in a frame for the transport's own envelope
/// (its routing, the frame's JSON around the body).
const ENVELOPE_HEADROOM_BYTES: u64 = 64 * 1024;

/// The largest message the core puts in a frame: [`MAX_FRAME_BYTES`], its
/// envelope aside.
pub const MAX_MESSAGE_BYTES: u64 = MAX_FRAME_BYTES - ENVELOPE_HEADROOM_BYTES;

/// A frame the core refuses to send: past [`MAX_FRAME_BYTES`], the transport
/// would break the whole link of the Runner, every Run on it with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameTooLarge {
    pub len: u64,
    pub limit: u64,
}

impl std::fmt::Display for FrameTooLarge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "a runner frame of {} bytes exceeds the {} bytes a link carries: not sent",
            self.len, self.limit
        )
    }
}

impl std::error::Error for FrameTooLarge {}

/// `frame`, once serialized, within what a link carries (its envelope
/// aside), or why it is refused.
pub fn check_frame(frame: &pdo_extension_api::RunnerFrame) -> Result<(), FrameTooLarge> {
    check_message(frame)
}

/// `message`, once in a frame, within what a link carries, or why it is
/// refused: checked before the frame is built (and the message kept), its
/// envelope in the headroom.
pub fn check_message<T: Serialize>(message: &T) -> Result<(), FrameTooLarge> {
    let limit = MAX_MESSAGE_BYTES;
    let len = serialized_len(message);
    if len > limit {
        return Err(FrameTooLarge { len, limit });
    }
    Ok(())
}

/// How many bytes `value` takes as JSON, counted without building them.
fn serialized_len<T: Serialize + ?Sized>(value: &T) -> u64 {
    struct Counter(u64);
    impl std::io::Write for Counter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 += buf.len() as u64;
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut counter = Counter(0);
    let _ = serde_json::to_writer(&mut counter, value);
    counter.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::contract::{FileBlob, RunnerRequest, ToRunner};

    fn seed_of(len: u64) -> pdo_extension_api::RunnerFrame {
        to_frame(&ToRunner::Request {
            id: u64::MAX,
            request: Box::new(RunnerRequest::Seed {
                run_id: "20261209-000001-abc0504".into(),
                skills: None,
                files: vec![FileBlob {
                    path: ".pdo/runs/20261209-000001-abc0504/worktree/.pdo/artifacts/A/iter-1/out/capture.bin".into(),
                    bytes: vec![0xAB; len as usize],
                    gzip: false,
                    link: None,
                    overwrite: true,
                    dir: false,
                }],
            }),
        })
    }

    #[test]
    fn the_largest_shipped_file_fits_in_one_frame() {
        let largest = crate::domain::seed_batches::MAX_SHIPPED_BYTES;
        let frame = seed_of(largest);
        assert_eq!(check_frame(&frame), Ok(()));
        // And a whole batch of the seed's budget beside it would still fit.
        assert!(
            serialized_len(&frame) + crate::domain::seed_batches::SEED_BATCH_BUDGET_BYTES
                < MAX_FRAME_BYTES,
        );
    }

    #[test]
    fn a_completion_full_to_its_budget_fits_in_one_frame() {
        use crate::domain::contract::{AttemptKey, FromRunner, RunnerEvent, Sequenced};
        use crate::domain::seed_batches::{encoded_len, SHIPPED_TOTAL_BUDGET_BYTES};
        // Files of 1 MiB up to the budget, and a call of 1 MiB around them.
        let file = |i: u32| FileBlob {
            path: format!(".pdo/runs/r/worktree/.pdo/artifacts/A/iter-1/live/f{i}.bin"),
            bytes: vec![0xAB; 1024 * 1024],
            gzip: false,
            link: None,
            overwrite: true,
            dir: false,
        };
        let mut files = Vec::new();
        while files.iter().map(encoded_len).sum::<u64>() + encoded_len(&file(0))
            <= SHIPPED_TOTAL_BUDGET_BYTES
        {
            files.push(file(files.len() as u32));
        }
        let event = RunnerEvent::CompletionRequested {
            key: AttemptKey::new("r", "A", 1, 1),
            call: Some(crate::domain::contract::AgentCall {
                id: u64::MAX,
                method: "POST".into(),
                path: "/runs/r/nodes/A/done".into(),
                headers: Vec::new(),
                body: vec![b'x'; 1024 * 1024],
            }),
            files,
        };
        assert_eq!(check_message(&event), Ok(()));
        let frame = to_frame(&FromRunner::Event(Sequenced {
            seq: u64::MAX,
            event,
        }));
        assert_eq!(check_frame(&frame), Ok(()));
    }

    #[test]
    fn a_frame_past_the_limit_is_refused_naming_both_sizes() {
        let err = check_frame(&seed_of(13 * 1024 * 1024)).unwrap_err();
        assert!(err.len > MAX_FRAME_BYTES, "{err}");
        assert!(err.limit < MAX_FRAME_BYTES);
        let text = err.to_string();
        assert!(text.contains(&err.len.to_string()) && text.contains(&err.limit.to_string()));
    }

    #[test]
    fn the_counted_length_is_the_serialized_one() {
        let frame = seed_of(1000);
        assert_eq!(
            serialized_len(&frame),
            serde_json::to_vec(&frame).unwrap().len() as u64
        );
    }
}
