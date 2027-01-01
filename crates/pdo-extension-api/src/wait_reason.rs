//! Why a Run waits for a place, as a provider of Runners says it
//! ([`RunnerProvider::wait_reason`](crate::RunnerProvider::wait_reason)): the
//! core shows it where the Run was created (`POST /runs`, `pdo run create`) and on
//! the Run while it waits (`GET /runs/{id}`).

use serde::{Deserialize, Serialize};

/// Why a Run waits for a place, beyond « every Runner that can carry it is
/// full »: the reason a person reads, what they can do about it, and a link
/// where they do it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[non_exhaustive]
pub struct WaitReason {
    /// Why, in a sentence a person reads.
    pub reason: String,
    /// What to do so that the Run waits less, if anything can be done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub remedy: Option<String>,
    /// Where to do it: a URL the person opens, or a link of the interface
    /// (`#/…` or `/…`), which the core puts under the instance's Public URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub link: Option<String>,
    /// What the button toward `link` says on the Run's page (contract 1.10),
    /// « Open Runners »; « Open » without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub link_label: Option<String>,
}

impl WaitReason {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
            remedy: None,
            link: None,
            link_label: None,
        }
    }

    pub fn with_remedy(mut self, remedy: impl Into<String>) -> Self {
        self.remedy = Some(remedy.into());
        self
    }

    pub fn with_link(mut self, link: impl Into<String>) -> Self {
        self.link = Some(link.into());
        self
    }

    /// What the button toward the link says ([`Self::link_label`]).
    pub fn with_link_label(mut self, label: impl Into<String>) -> Self {
        self.link_label = Some(label.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_reason_serializes_only_what_it_says() {
        assert_eq!(
            serde_json::to_value(WaitReason::new("full")).unwrap(),
            serde_json::json!({"reason": "full"})
        );
        assert_eq!(
            serde_json::to_value(
                WaitReason::new("full")
                    .with_remedy("add a Runner")
                    .with_link("https://pdo/#/profile")
                    .with_link_label("Open Profile")
            )
            .unwrap(),
            serde_json::json!({
                "reason": "full",
                "remedy": "add a Runner",
                "link": "https://pdo/#/profile",
                "link_label": "Open Profile"
            })
        );
    }
}
