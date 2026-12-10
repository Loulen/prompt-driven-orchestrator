//! The port through which an extension's
//! [`Host::session_cap`](pdo_extension_api::Host::session_cap) reads the
//! instance's effective session cap.

use std::sync::Arc;

use pdo_extension_api::SessionCapRead;

use super::Extensions;

/// What resolves the effective session cap (a port: the run context in the
/// daemon), `stored → env → default`, fresh at each call: the value the
/// admission applies.
pub trait SessionCaps: Send + Sync {
    /// The session cap now.
    fn effective(&self) -> SessionCapRead;
}

impl Extensions {
    /// Plug in what resolves the session cap for the extensions'
    /// `Host::session_cap`, once the daemon wired its contexts. Until then
    /// the extensions read `None`.
    pub fn serve_session_cap(&self, caps: Arc<dyn SessionCaps>) {
        if self.registry.session_cap.set(caps).is_err() {
            tracing::warn!("the session cap was plugged twice; the second is ignored");
        }
    }
}

impl super::host_of::ExtensionHostOf {
    /// `Host::session_cap`: what the daemon plugged, else `None`.
    pub(super) fn read_session_cap(&self) -> SessionCapRead {
        match self
            .registry
            .upgrade()
            .and_then(|r| r.session_cap.get().cloned())
        {
            Some(caps) => caps.effective(),
            None => Box::pin(std::future::ready(None)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use pdo_extension_api::{Extension, Manifest};

    struct Quiet;
    impl Extension for Quiet {
        fn manifest(&self) -> Manifest {
            Manifest::new("quiet", "Quiet", "0.0.0")
        }
    }

    /// A setting a test changes between two reads.
    struct Setting(Arc<Mutex<u32>>);
    impl SessionCaps for Setting {
        fn effective(&self) -> SessionCapRead {
            Box::pin(std::future::ready(Some(*self.0.lock().unwrap())))
        }
    }

    #[tokio::test]
    async fn a_host_reads_the_session_cap_the_daemon_plugs_again_at_each_call() {
        let extensions = Extensions::register(vec![Box::new(Quiet)]).unwrap();
        let host = extensions.host_of("quiet");
        let setting = Arc::new(Mutex::new(8));
        extensions.serve_session_cap(Arc::new(Setting(setting.clone())));
        assert_eq!(host.session_cap().await, Some(8));

        *setting.lock().unwrap() = 1;
        assert_eq!(host.session_cap().await, Some(1));
    }

    #[tokio::test]
    async fn before_the_daemon_plugs_it_no_cap_is_known() {
        let extensions = Extensions::register(vec![Box::new(Quiet)]).unwrap();
        assert_eq!(extensions.host_of("quiet").session_cap().await, None);
    }
}
