//! The Marketplace (CORE-456): the Sources d'extensions an Administrator adds,
//! what their Releases publish, whether each version fits this instance, and
//! the install of one.
//!
//! - `sources.rs`: the Sources and the tokens of the private ones.
//! - `github.rs`: reading a repository's Releases and downloading assets.
//! - `manifest.rs`, `catalogue.rs`: what a Release publishes, and
//!   Compatibilité.
//! - `service.rs`: [`Marketplace`], which the HTTP layer (`http.rs`) calls; it
//!   installs through [`ExtensionSupervisor`](crate::installed::ExtensionSupervisor).

mod catalogue;
mod error;
mod github;
pub(crate) mod http;
mod manifest;
mod service;
mod sources;
pub mod view;

pub use github::GithubClient;
pub use service::Marketplace;
