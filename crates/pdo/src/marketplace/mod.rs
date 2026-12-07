//! The Marketplace (CORE-456): the Sources d'extensions an Administrator adds,
//! what their index publishes, whether each version fits this instance, and
//! the install of one.
//!
//! - `address.rs`: what a Source is (`owner/name` or an https address).
//! - `sources.rs`: the Sources and the tokens of the private ones.
//! - `client.rs`: reading an index, a README, a file; the token goes to the
//!   host of the index only.
//! - `index.rs`, `catalogue.rs`: the Index de Source, read and validated, and
//!   Compatibilité.
//! - `service.rs`, `listing.rs`, `install.rs`: [`Marketplace`], which the HTTP layer
//!   (`http.rs`) calls: the Sources, what they publish, the install through [`ExtensionSupervisor`](crate::installed::ExtensionSupervisor).

mod address;
mod catalogue;
mod client;
mod error;
mod index;
use std::path::PathBuf;

pub(crate) mod http;
mod install;
mod listing;
mod service;
mod sources;
mod switch;
pub mod view;

pub use service::Marketplace;

/// Where the Sources d'extensions and the tokens of the private ones are
/// kept: `.pdo/extension-sources`, apart from the executables and the data.
fn sources_root_of(home_root: Option<&std::path::Path>, repo_root: &std::path::Path) -> PathBuf {
    home_root
        .unwrap_or(repo_root)
        .join(".pdo")
        .join("extension-sources")
}
