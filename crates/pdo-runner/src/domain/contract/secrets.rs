//! The Secrets confiés of a Run (CONTEXT.md) on the link (revision 11). Their
//! erasure is not asked here: a Runner told that a Run ended erases them
//! (the Ménage de fin de Run), the daemon reachable at that moment or not.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::wire::b64;

/// The value of a secret: whatever prints the message that carries it prints
/// nothing of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretValue(#[serde(with = "b64")] Vec<u8>);

impl SecretValue {
    pub fn new(value: impl Into<Vec<u8>>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(…)")
    }
}

/// A gesture on the secrets of one Run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SecretOp {
    /// Write one, over the one of that name.
    Put { name: String, value: SecretValue },
    /// The names of those its nodes can use; answered with a list.
    Names,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_printed_with_its_message_shows_its_name_alone() {
        let op = SecretOp::Put {
            name: "DEMO".into(),
            value: SecretValue::new("blue-horse"),
        };
        let printed = format!("{op:?}");
        assert!(printed.contains("DEMO"), "{printed}");
        assert!(
            !printed.contains("blue") && !printed.contains("98"),
            "{printed}"
        );
        let sent = serde_json::to_string(&op).unwrap();
        assert_eq!(serde_json::from_str::<SecretOp>(&sent).unwrap(), op);
    }
}
