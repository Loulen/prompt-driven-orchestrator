//! How a message of the runner contract becomes a frame an extension
//! carries, and back: JSON, its bytes in base64, its protocol version.

use serde::{Deserialize, Serialize};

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

/// A frame body for the extension to carry.
pub fn to_frame<T: Serialize>(message: &T) -> pdo_extension_api::RunnerFrame {
    pdo_extension_api::RunnerFrame {
        protocol: super::PROTOCOL_VERSION,
        body: serde_json::to_value(message).unwrap_or(serde_json::Value::Null),
    }
}

/// The message a frame carries, or why it cannot be read (a version this
/// build does not speak, a malformed body).
pub fn from_frame<T: for<'de> Deserialize<'de>>(
    frame: pdo_extension_api::RunnerFrame,
) -> Result<T, String> {
    if frame.protocol != super::PROTOCOL_VERSION {
        return Err(format!(
            "runner frame in protocol {}, this build speaks {}",
            frame.protocol,
            super::PROTOCOL_VERSION
        ));
    }
    serde_json::from_value(frame.body).map_err(|e| format!("malformed runner frame: {e}"))
}
