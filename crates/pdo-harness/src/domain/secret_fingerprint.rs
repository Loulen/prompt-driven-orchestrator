//! The **fingerprint** of a Secret confié (CONTEXT.md): enough to find a
//! value in a text, never the value. A secret is erased when its Run ends,
//! its Transcript is masked when the Run is archived: the daemon keeps this
//! in between. Pure.
//!
//! A cheap rolling hash of every window of the secret's length picks the
//! candidates, a salted SHA-256 confirms one. Whoever reads a fingerprint can
//! still try guesses against it: it protects a token, not a guessable word.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::secret_mask::SHORTEST_DECLARED;

/// The shortest line of a value of several lines found on its own: a shorter
/// one would mask ordinary text.
const SHORTEST_LINE: usize = 16;

/// How many lines of a value are found on their own (a key file has fifty).
const MOST_LINES: usize = 200;

/// What finds one text without holding it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretFingerprint {
    salt: String,
    len: usize,
    roll: u32,
    digest: String,
}

/// The secrets a masking knows: by their value (the declared variables), or
/// by their fingerprint (the secrets given to the Run).
#[derive(Debug, Clone, Default)]
pub struct KnownSecrets {
    pub values: Vec<String>,
    pub fingerprints: Vec<SecretFingerprint>,
}

impl SecretFingerprint {
    /// The fingerprints of `value` as a transcript may show it: as it is,
    /// without the blanks around it, escaped in a JSON string, and each long
    /// line of it. `salt`: random, never used for another secret.
    pub fn all_of(value: &str, salt: &str) -> Vec<Self> {
        let mut texts = vec![value.to_string(), value.trim().to_string()];
        let escaped = serde_json::Value::from(value).to_string();
        texts.push(escaped[1..escaped.len() - 1].to_string());
        texts.extend(
            value
                .lines()
                .map(str::trim)
                .filter(|line| line.len() >= SHORTEST_LINE)
                .take(MOST_LINES)
                .map(str::to_string),
        );
        texts.retain(|text| text.len() >= SHORTEST_DECLARED);
        texts.sort();
        texts.dedup();
        texts.iter().map(|text| Self::of(text, salt)).collect()
    }

    fn of(text: &str, salt: &str) -> Self {
        let bytes = text.as_bytes();
        let base = base_of(salt);
        Self {
            salt: salt.to_string(),
            len: bytes.len(),
            roll: kept(bytes.iter().fold(0, |hash, byte| push(hash, *byte, base))),
            digest: digest(salt, bytes),
        }
    }

    /// Add to `spans` the byte ranges of `text` that hold the secret.
    pub(super) fn spans(&self, text: &str, spans: &mut Vec<(usize, usize)>) {
        let bytes = text.as_bytes();
        if self.len == 0 || bytes.len() < self.len {
            return;
        }
        let base = base_of(&self.salt);
        // What the byte leaving the window weighs once the next one is in.
        let leaving = (0..self.len).fold(1u64, |weight, _| weight.wrapping_mul(base));
        let mut hash = 0;
        for (at, byte) in bytes.iter().enumerate() {
            hash = push(hash, *byte, base);
            if at >= self.len {
                hash = hash.wrapping_sub(weigh(bytes[at - self.len]).wrapping_mul(leaving));
            }
            let end = at + 1;
            if end < self.len || kept(hash) != self.roll {
                continue;
            }
            let start = end - self.len;
            if digest(&self.salt, &bytes[start..end]) == self.digest {
                spans.push((start, end));
            }
        }
    }
}

fn weigh(byte: u8) -> u64 {
    u64::from(byte) + 1
}

fn push(hash: u64, byte: u8, base: u64) -> u64 {
    hash.wrapping_mul(base).wrapping_add(weigh(byte))
}

/// The half of a rolling hash its bytes are best mixed in.
fn kept(hash: u64) -> u32 {
    (hash >> 32) as u32
}

/// The multiplier of the rolling hash, `salt`'s own; odd, or the first bytes
/// of a long window would be multiplied away.
fn base_of(salt: &str) -> u64 {
    let hash = Sha256::digest(salt.as_bytes());
    let mut first = [0; 8];
    first.copy_from_slice(&hash[..8]);
    u64::from_le_bytes(first) | 1
}

fn digest(salt: &str, bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.update(salt.as_bytes());
    hash.update([0]);
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}

#[cfg(test)]
mod tests {
    use super::super::secret_mask::{mask_line, mask_text, MARKER};
    use super::*;

    fn known(value: &str) -> KnownSecrets {
        KnownSecrets {
            fingerprints: SecretFingerprint::all_of(value, "a-salt"),
            ..KnownSecrets::default()
        }
    }

    #[test]
    fn every_occurrence_of_the_value_is_masked_and_nothing_else() {
        let secrets = known("blue-Horse-42");
        assert_eq!(
            mask_text(
                "blue-Horse-42, then «blue-Horse-42»: blue-Horse-4",
                &secrets
            ),
            format!("{MARKER}, then «{MARKER}»: blue-Horse-4")
        );
        assert_eq!(mask_text("blue", &secrets), "blue", "shorter than it");
        assert_eq!(mask_text("", &secrets), "");
        let long = "x".repeat(5000) + "blue-Horse-42" + &"é".repeat(300);
        assert_eq!(
            mask_text(&long, &secrets),
            "x".repeat(5000) + MARKER + &"é".repeat(300)
        );
    }

    #[test]
    fn a_value_is_found_whatever_its_first_and_last_bytes() {
        for value in ["aaaa", "ab ab ab", "é-accentué-é", "0000000000000001"] {
            let text = format!("zz{value}zz");
            assert_eq!(
                mask_text(&text, &known(value)),
                format!("zz{MARKER}zz"),
                "{value}"
            );
        }
    }

    #[test]
    fn a_line_of_a_transcript_stays_json_once_its_secret_is_masked() {
        let value = "with \"quotes\" and \\ in it";
        let line = serde_json::json!({ "text": format!("got {value}.") }).to_string();
        let masked = mask_line(&line, &known(value)).into_owned();
        let read: serde_json::Value = serde_json::from_str(&masked).unwrap();
        assert_eq!(read["text"], format!("got {MARKER}."));
        // A tool's output that is JSON itself holds it escaped.
        let nested = serde_json::json!({ "text": line }).to_string();
        let masked = mask_line(&nested, &known(value)).into_owned();
        assert!(!masked.contains("quotes"), "{masked}");
    }

    #[test]
    fn a_value_of_several_lines_is_found_whole_and_line_by_line() {
        let value = "first line of a long key\nsecond line of the same\nend\n";
        let secrets = known(value);
        assert_eq!(mask_text(value, &secrets), MARKER);
        assert_eq!(
            mask_text("  2  second line of the same", &secrets),
            format!("  2  {MARKER}")
        );
        assert_eq!(mask_text("the end", &secrets), "the end");
    }

    #[test]
    fn a_fingerprint_says_neither_the_value_nor_that_two_are_equal() {
        let value = "blue-Horse-42";
        let one = serde_json::to_string(&SecretFingerprint::all_of(value, "one")).unwrap();
        let two = serde_json::to_string(&SecretFingerprint::all_of(value, "two")).unwrap();
        assert!(!one.contains("Horse"), "{one}");
        let read: Vec<SecretFingerprint> = serde_json::from_str(&one).unwrap();
        assert_eq!(read, SecretFingerprint::all_of(value, "one"));
        let digests = |json: &str| {
            let read: Vec<SecretFingerprint> = serde_json::from_str(json).unwrap();
            read[0].digest.clone()
        };
        assert_ne!(digests(&one), digests(&two));
    }

    #[test]
    fn a_value_too_short_to_mask_has_no_fingerprint() {
        assert!(SecretFingerprint::all_of("abc", "s").is_empty());
    }
}
