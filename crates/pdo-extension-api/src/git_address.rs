use serde::{Deserialize, Serialize};

/// The address of a remote repository (contract 1.14): as it is written, and
/// what the git settings of the daemon's machine turn it into.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub struct GitAddress {
    /// As the repository's configuration has it (`remote.<name>.url`, or
    /// `pushurl` for a push), or as a person typed it: no `url.<base>.insteadOf`
    /// nor `pushInsteadOf` applied.
    pub written: String,
    /// Where those settings send the operation, when that is elsewhere:
    /// another host, another protocol. `None`: git reaches it as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective: Option<String>,
}

impl GitAddress {
    /// An address git reaches as it is written.
    pub fn new(written: impl Into<String>) -> Self {
        Self {
            written: written.into(),
            effective: None,
        }
    }

    /// The same address, which the machine's settings turn into `effective`
    /// (nothing to say when that is the written one).
    pub fn rewritten_to(mut self, effective: impl Into<String>) -> Self {
        self.effective = Some(effective.into()).filter(|url| *url != self.written);
        self
    }

    /// Where git goes with the machine's settings: [`Self::effective`], else
    /// [`Self::written`].
    pub fn reached(&self) -> &str {
        self.effective.as_deref().unwrap_or(&self.written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_effective_address_is_said_only_when_it_differs() {
        let same = GitAddress::new("https://a/x.git").rewritten_to("https://a/x.git");
        assert_eq!(same, GitAddress::new("https://a/x.git"));
        assert_eq!(same.reached(), "https://a/x.git");
        assert_eq!(
            serde_json::to_value(&same).unwrap(),
            serde_json::json!({ "written": "https://a/x.git" })
        );
        let other = GitAddress::new("git@a:x.git").rewritten_to("https://b/x.git");
        assert_eq!(other.reached(), "https://b/x.git");
        assert_eq!(
            serde_json::to_value(&other).unwrap(),
            serde_json::json!({ "written": "git@a:x.git", "effective": "https://b/x.git" })
        );
    }
}
