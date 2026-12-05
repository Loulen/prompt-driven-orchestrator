//! The Marketplace (CORE-456): the Sources d'extensions an Administrator adds,
//! what their Releases publish, whether each version fits this instance, and
//! the install of one.
//!
//! - `sources.rs`: the Sources and the tokens of the private ones.
//! - `github.rs`: reading a repository's Releases and downloading assets.
//! - `manifest.rs`, `catalogue.rs`: what a Release publishes, and
//!   Compatibilité.
//! - `service.rs`, `listing.rs`, `install.rs`: [`Marketplace`], which the HTTP layer
//!   (`http.rs`) calls: the Sources, what they publish, the install through [`ExtensionSupervisor`](crate::installed::ExtensionSupervisor).

mod catalogue;
mod error;
use std::path::PathBuf;

mod github;
pub(crate) mod http;
mod install;
mod listing;
mod manifest;
mod service;
mod sources;
pub mod view;

pub use github::GithubClient;
pub use service::Marketplace;

/// Where the Sources d'extensions and the tokens of the private ones are
/// kept: `.pdo/extension-sources`, apart from the executables and the data.
fn sources_root_of(home_root: Option<&std::path::Path>, repo_root: &std::path::Path) -> PathBuf {
    home_root
        .unwrap_or(repo_root)
        .join(".pdo")
        .join("extension-sources")
}
