//! The port through which an extension's
//! [`Host::harness_versions`](pdo_extension_api::Host::harness_versions)
//! reads the versions of the harnesses: the daemon's machine's and those each
//! provided Runner declared.

use std::sync::Arc;

use pdo_extension_api::{HarnessVersions, HarnessVersionsRead};

use super::Extensions;

/// What reads the versions of the harnesses (a port: the settings context
/// for the daemon's machine, the Runners for theirs), fresh at each call.
pub trait HarnessVersionSource: Send + Sync {
    /// The versions now.
    fn read(&self) -> HarnessVersionsRead;
}

impl Extensions {
    /// Plug in what reads the versions of the harnesses for the extensions'
    /// `Host::harness_versions`, once the daemon wired its contexts. Until
    /// then the extensions read none.
    pub fn serve_harness_versions(&self, source: Arc<dyn HarnessVersionSource>) {
        if self.registry.harness_versions.set(source).is_err() {
            tracing::warn!("the harness versions were plugged twice; the second is ignored");
        }
    }
}

impl super::host_of::ExtensionHostOf {
    /// `Host::harness_versions`: what the daemon plugged, else none.
    pub(super) fn read_harness_versions(&self) -> HarnessVersionsRead {
        match self
            .registry
            .upgrade()
            .and_then(|r| r.harness_versions.get().cloned())
        {
            Some(source) => source.read(),
            None => Box::pin(std::future::ready(HarnessVersions::default())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdo_extension_api::{Extension, Manifest, RunnerId};

    struct Quiet;
    impl Extension for Quiet {
        fn manifest(&self) -> Manifest {
            Manifest::new("quiet", "Quiet", "0.0.0")
        }
    }

    struct Fixed;
    impl HarnessVersionSource for Fixed {
        fn read(&self) -> HarnessVersionsRead {
            Box::pin(std::future::ready(HarnessVersions::new(
                [("claude".into(), "2.1.355".into())].into(),
                [(RunnerId::new("r1"), [("pi".into(), "0.85.1".into())].into())].into(),
            )))
        }
    }

    #[tokio::test]
    async fn an_extension_reads_none_until_the_daemon_plugs_the_versions_then_them() {
        let extensions = Extensions::register(vec![Box::new(Quiet)]).unwrap();
        let host = extensions.host_of("quiet");
        assert_eq!(host.harness_versions().await, HarnessVersions::default());
        extensions.serve_harness_versions(Arc::new(Fixed));
        let versions = host.harness_versions().await;
        assert_eq!(
            versions.host.get("claude").map(String::as_str),
            Some("2.1.355")
        );
        assert_eq!(
            versions
                .runner(&RunnerId::new("r1"))
                .and_then(|v| v.get("pi"))
                .map(String::as_str),
            Some("0.85.1")
        );
        assert_eq!(versions.runner(&RunnerId::new("r2")), None);
    }
}
