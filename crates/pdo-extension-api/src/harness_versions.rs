//! The versions of the harnesses (unversioned yet): what
//! [`Host::harness_versions`](crate::Host::harness_versions) answers, for an
//! extension that compares the harnesses of its Runners with the daemon's
//! machine's (a Runner left on an older harness than the one its Runs were
//! validated on).
//!
//! - [`host`](HarnessVersions::host): the harnesses installed on the
//!   daemon's machine, as the core probes them for the pickers (each binary's
//!   `--version`, checked again at most once a minute, in the background of
//!   a read): the embedded floor and the declared harnesses alike.
//! - [`runners`](HarnessVersions::runners): per provided Runner, the
//!   versions it last declared. A `pdo runner` declares them at the opening of
//!   its link, then each time they change: it probes its harnesses again
//!   every `--harness-probe-ms` (10 minutes by default) and before each launch
//!   of a node, so a harness updated on its machine is seen without restarting
//!   it. A declaration replaces the previous one whole; a lost Runner keeps
//!   its last one. A Runner that declares none (a `pdo runner` of an earlier
//!   build, or one whose first probe has not ended) is **absent**, never an
//!   error: [`HarnessVersions::runner`] answers `None` for it.
//!
//! Each version is the first line the binary printed (`2.1.355 (Claude
//! Code)`), as is: compare it as text, or parse it yourself. A harness whose
//! binary is not installed, or never answered, is absent from its map.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use serde::{Deserialize, Serialize};

use crate::RunnerId;

/// The versions of the harnesses, by harness name (`claude`, `pi`, …).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct HarnessVersions {
    /// The harnesses installed on the daemon's machine.
    #[serde(default)]
    pub host: BTreeMap<String, String>,
    /// Per provided Runner, by its id, the versions it last declared; a
    /// Runner that declares none is absent.
    #[serde(default)]
    pub runners: BTreeMap<RunnerId, BTreeMap<String, String>>,
}

impl HarnessVersions {
    /// The versions of the daemon's machine and of each Runner.
    pub fn new(
        host: BTreeMap<String, String>,
        runners: BTreeMap<RunnerId, BTreeMap<String, String>>,
    ) -> Self {
        Self { host, runners }
    }

    /// What `runner` last declared; `None` for a Runner that declares none,
    /// or one the daemon has not reached since it started.
    pub fn runner(&self, runner: &RunnerId) -> Option<&BTreeMap<String, String>> {
        self.runners.get(runner)
    }
}

/// What [`Host::harness_versions`](crate::Host::harness_versions) answers.
pub type HarnessVersionsRead = Pin<Box<dyn Future<Output = HarnessVersions> + Send>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_runner_that_declares_nothing_reads_as_absent() {
        let r1 = RunnerId::new("r1");
        let versions = HarnessVersions::new(
            [("claude".into(), "2.1.355".into())].into(),
            [(r1.clone(), [("claude".into(), "2.1.333".into())].into())].into(),
        );
        assert_eq!(
            versions.runner(&r1).and_then(|v| v.get("claude")),
            Some(&"2.1.333".to_string())
        );
        assert_eq!(versions.runner(&RunnerId::new("r2")), None);
    }

    #[test]
    fn the_versions_round_trip_as_json_keyed_by_runner_id() {
        let versions = HarnessVersions::new(
            [("pi".into(), "0.85.1".into())].into(),
            [(RunnerId::new("r1"), BTreeMap::new())].into(),
        );
        let json = serde_json::to_value(&versions).unwrap();
        assert_eq!(json["host"]["pi"], "0.85.1");
        assert_eq!(json["runners"]["r1"], serde_json::json!({}));
        assert_eq!(
            serde_json::from_value::<HarnessVersions>(json).unwrap(),
            versions
        );
        assert_eq!(
            serde_json::from_str::<HarnessVersions>("{}").unwrap(),
            HarnessVersions::default()
        );
    }
}
