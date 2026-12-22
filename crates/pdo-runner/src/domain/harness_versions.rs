//! The versions of the harnesses a Runner carries (runner contract revision
//! 10): what `<binary> --version` answers on its machine, harness by harness.
//! The Runner declares them at the opening of its link
//! ([`Welcome::harnesses`](super::contract::Welcome::harnesses)) and again
//! each time they change ([`RunnerEvent::HarnessVersions`](super::contract::RunnerEvent::HarnessVersions)),
//! so a harness updated on its machine is seen without restarting it. A
//! declaration replaces the previous one whole; an unchanged one is not sent.

use std::collections::BTreeMap;

/// Harness name → the first line its binary printed for `--version`
/// (`claude` → `2.1.355 (Claude Code)`). A harness whose binary is not
/// installed is absent.
pub type HarnessVersions = BTreeMap<String, String>;

/// One probe of the installed harnesses: each harness whose binary is
/// installed, with what its `--version` answered (`None`: no answer, a
/// binary that timed out or printed nothing).
pub type Probed = Vec<(String, Option<String>)>;

/// What a Runner declares, from probe to probe: the versions it knows and
/// the ones its current link was last told.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarnessDeclaration {
    /// `None` until the first probe ended.
    known: Option<HarnessVersions>,
    /// What the current link was told (its `Welcome`, then each event).
    sent: Option<HarnessVersions>,
}

impl HarnessDeclaration {
    /// A probe ended: the versions it read replace the known ones. A harness
    /// installed whose binary did not answer keeps the version it last
    /// answered (a slow `--version` is no uninstall); one no longer
    /// installed is dropped.
    pub fn probed(&mut self, probed: Probed) {
        let previous = self.known.take().unwrap_or_default();
        let known = probed
            .into_iter()
            .filter_map(|(harness, version)| {
                let version = version.or_else(|| previous.get(&harness).cloned())?;
                Some((harness, version))
            })
            .collect();
        self.known = Some(known);
    }

    /// What a new link's `Welcome` declares: the known versions, `None`
    /// before the first probe ended. The link is told them.
    pub fn welcome(&mut self) -> Option<HarnessVersions> {
        self.sent = self.known.clone();
        self.known.clone()
    }

    /// What to send the current link: the known versions when they differ
    /// from what it was told, `None` when nothing changed. Taken as told.
    pub fn to_send(&mut self) -> Option<HarnessVersions> {
        if self.known.is_none() || self.known == self.sent {
            return None;
        }
        self.sent = self.known.clone();
        self.known.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(pairs: &[(&str, Option<&str>)]) -> Probed {
        pairs
            .iter()
            .map(|(h, v)| (h.to_string(), v.map(String::from)))
            .collect()
    }

    fn versions(pairs: &[(&str, &str)]) -> HarnessVersions {
        pairs
            .iter()
            .map(|(h, v)| (h.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn before_the_first_probe_nothing_is_declared() {
        let mut declaration = HarnessDeclaration::default();
        assert_eq!(declaration.welcome(), None);
        assert_eq!(declaration.to_send(), None);
    }

    #[test]
    fn the_welcome_declares_the_known_versions_and_an_unchanged_probe_sends_nothing() {
        let mut declaration = HarnessDeclaration::default();
        declaration.probed(probe(&[
            ("claude", Some("2.1.355")),
            ("pi", Some("0.85.1")),
        ]));
        let declared = versions(&[("claude", "2.1.355"), ("pi", "0.85.1")]);
        assert_eq!(declaration.welcome(), Some(declared));
        declaration.probed(probe(&[
            ("claude", Some("2.1.355")),
            ("pi", Some("0.85.1")),
        ]));
        assert_eq!(
            declaration.to_send(),
            None,
            "an unchanged version sends nothing"
        );
    }

    #[test]
    fn a_changed_version_is_sent_once_whole() {
        let mut declaration = HarnessDeclaration::default();
        declaration.probed(probe(&[
            ("claude", Some("2.1.333")),
            ("pi", Some("0.85.1")),
        ]));
        declaration.welcome();
        declaration.probed(probe(&[
            ("claude", Some("2.1.355")),
            ("pi", Some("0.85.1")),
        ]));
        assert_eq!(
            declaration.to_send(),
            Some(versions(&[("claude", "2.1.355"), ("pi", "0.85.1")])),
            "the new declaration replaces the old one whole"
        );
        assert_eq!(declaration.to_send(), None, "sent once");
    }

    #[test]
    fn a_first_probe_after_the_welcome_is_sent() {
        let mut declaration = HarnessDeclaration::default();
        assert_eq!(declaration.welcome(), None);
        declaration.probed(probe(&[]));
        assert_eq!(declaration.to_send(), Some(HarnessVersions::new()));
    }

    #[test]
    fn a_binary_that_does_not_answer_keeps_its_version_and_an_uninstalled_one_goes() {
        let mut declaration = HarnessDeclaration::default();
        declaration.probed(probe(&[
            ("claude", Some("2.1.355")),
            ("pi", Some("0.85.1")),
        ]));
        declaration.welcome();
        declaration.probed(probe(&[("claude", None)]));
        assert_eq!(
            declaration.to_send(),
            Some(versions(&[("claude", "2.1.355")])),
            "claude kept, pi uninstalled"
        );
        declaration.probed(probe(&[("copilot", None)]));
        assert_eq!(
            declaration.to_send(),
            Some(HarnessVersions::new()),
            "a harness never answered is not declared"
        );
    }

    #[test]
    fn a_new_link_is_told_again_what_the_previous_one_was() {
        let mut declaration = HarnessDeclaration::default();
        declaration.probed(probe(&[("claude", Some("2.1.355"))]));
        declaration.welcome();
        assert_eq!(
            declaration.welcome(),
            Some(versions(&[("claude", "2.1.355")]))
        );
    }
}
