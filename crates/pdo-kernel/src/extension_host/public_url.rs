//! The port through which an extension's [`Host`](pdo_extension_api::Host)
//! reads the instance's Public URL (API 0.40).

use std::sync::Arc;

use pdo_extension_api::{PublicUrlRead, DEFAULT_PUBLIC_URL};

use super::Extensions;

/// What resolves the instance's Public URL (a port: the platform context in
/// the daemon), `stored → env → default`, fresh at each call.
pub trait PublicUrls: Send + Sync {
    /// The Public URL now.
    fn resolve(&self) -> PublicUrlRead;
}

impl Extensions {
    /// Plug in what resolves the Public URL for the extensions'
    /// `Host::public_url`, once the daemon wired its contexts. Until then the
    /// stored setting is not read: `PDO_PUBLIC_URL`, else
    /// [`DEFAULT_PUBLIC_URL`].
    pub fn serve_public_url(&self, urls: Arc<dyn PublicUrls>) {
        if self.registry.public_url.set(urls).is_err() {
            tracing::warn!("the Public URL was plugged twice; the second is ignored");
        }
    }
}

impl super::host_of::ExtensionHostOf {
    /// `Host::public_url`: what the daemon plugged, else the unplugged
    /// answer.
    pub(super) fn read_public_url(&self) -> PublicUrlRead {
        match self
            .registry
            .upgrade()
            .and_then(|r| r.public_url.get().cloned())
        {
            Some(urls) => urls.resolve(),
            None => unplugged_public_url(),
        }
    }
}

/// The Public URL while the daemon does not read its setting (before it
/// plugged it, or once it stops): the environment tier, else the API's
/// default.
pub fn unplugged_public_url() -> PublicUrlRead {
    let url = crate::public_url::resolve(
        None,
        crate::public_url::env_public_url(),
        DEFAULT_PUBLIC_URL,
    );
    Box::pin(std::future::ready(url))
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
    struct Setting(Arc<Mutex<String>>);
    impl PublicUrls for Setting {
        fn resolve(&self) -> PublicUrlRead {
            Box::pin(std::future::ready(self.0.lock().unwrap().clone()))
        }
    }

    #[tokio::test]
    async fn a_host_reads_the_public_url_the_daemon_plugs_again_at_each_call() {
        let extensions = Extensions::register(vec![Box::new(Quiet)]).unwrap();
        let host = extensions.host_of("quiet");
        let setting = Arc::new(Mutex::new("https://pdo.example.net".to_string()));
        extensions.serve_public_url(Arc::new(Setting(setting.clone())));
        assert_eq!(host.public_url().await, "https://pdo.example.net");

        *setting.lock().unwrap() = "http://10.0.0.4:5272".into();
        assert_eq!(host.public_url().await, "http://10.0.0.4:5272");
    }

    #[tokio::test]
    async fn before_the_daemon_plugs_it_the_environment_or_the_default_answers() {
        let extensions = Extensions::register(vec![Box::new(Quiet)]).unwrap();
        let expected =
            crate::public_url::env_public_url().unwrap_or_else(|| DEFAULT_PUBLIC_URL.into());
        assert_eq!(extensions.host_of("quiet").public_url().await, expected);
    }
}
