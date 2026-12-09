//! Files a command sends the daemon with its call, instead of a path the
//! daemon would read on its own disk: what a node on a Runner whose disk the
//! daemon does not share joins to `pdo page mount` (the page's folder) and to
//! `pdo ext <id>` (the files its arguments name). Shared by the Runner's relay,
//! which reads and sends them, and the daemon, which writes them on its side.

use std::path::{Component, Path, PathBuf};

use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// How many bytes one command may send, all its files together.
pub const MAX_SENT_BYTES: u64 = 50 * 1024 * 1024;

/// The largest body of a call that sends files: [`MAX_SENT_BYTES`] in
/// base64, and room for the rest of the call.
pub const MAX_SENT_BODY_BYTES: usize = (MAX_SENT_BYTES as usize).div_ceil(3) * 4 + 8 * 1024 * 1024;

/// One file sent: its path (relative to the folder sent, or the absolute
/// path on the caller's disk an argument names) and its content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentFile {
    pub path: String,
    #[serde(serialize_with = "to_b64", deserialize_with = "from_b64")]
    pub content: Vec<u8>,
}

/// How many bytes `files` hold together.
pub fn total(files: &[SentFile]) -> u64 {
    files.iter().map(|f| f.content.len() as u64).sum()
}

/// Why a command cannot send `what` (`bytes` long): the sentence its caller
/// reads.
pub fn too_large(what: &str, bytes: u64) -> String {
    format!(
        "{what} holds {}, more than the {} a command can send the daemon from a Runner",
        megabytes(bytes),
        megabytes(MAX_SENT_BYTES)
    )
}

/// `path` with its `.` and `..` resolved without the disk (a `..` above the
/// root stays at the root): the same file on the caller's side and on the
/// daemon's, whatever exists where.
pub fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb.fract() == 0.0 {
        format!("{mb:.0} MB")
    } else {
        format!("{mb:.1} MB")
    }
}

fn to_b64<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn from_b64<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
    let text = String::deserialize(d)?;
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .map_err(serde::de::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sent_file_travels_in_base64() {
        let file = SentFile {
            path: "shot.png".into(),
            content: vec![0, 159, 255],
        };
        let json = serde_json::to_value(&file).unwrap();
        assert_eq!(json["content"], "AJ//");
        assert_eq!(serde_json::from_value::<SentFile>(json).unwrap(), file);
    }

    #[test]
    fn the_refusal_names_what_and_both_sizes() {
        let message = too_large("`site/`", 62 * 1024 * 1024 + 300 * 1024);
        assert_eq!(
            message,
            "`site/` holds 62.3 MB, more than the 50 MB a command can send the daemon from a Runner"
        );
    }

    #[test]
    fn a_path_is_normalized_without_the_disk() {
        assert_eq!(
            normalized(Path::new("/w/node/./../shots/a.png")),
            PathBuf::from("/w/shots/a.png")
        );
        assert_eq!(normalized(Path::new("/../a")), PathBuf::from("/a"));
    }

    #[test]
    fn the_total_adds_every_file() {
        let file = |n: usize| SentFile {
            path: "f".into(),
            content: vec![0; n],
        };
        assert_eq!(total(&[file(3), file(4)]), 7);
    }
}
