//! The composition root of PDO (ADR-0079).
//!
//! The one place that knows every context: it opens the database, wires the
//! adapters onto the ports (`contexts/`, and `ports/` for the ones no single
//! context can answer), assembles the router with the `identify` middleware at
//! its head and the embedded SPA behind it, registers the extensions, runs the
//! daemon's background loops, and carries the CLI. A third-party binary
//! depends on this crate by git tag and its `main` calls [`main_with`] with
//! its extensions: the whole `pdo` binary, CLI and daemon. [`serve`] starts the
//! daemon alone (ADR-0081).
//!
//! Only [`main_with`], [`main_with_config`], [`serve`], [`Config`], [`ReleaseChannel`], [`Brand`], [`Daemon`],
//! [`DEFAULT_EXTENSION_SOURCES`] and the re-exported [`extension_api`] are covered by semver. Everything else in
//! the workspace promises nothing.

mod actors;
mod attributes;
mod authorize;
mod brand;
#[doc(hidden)]
pub mod cli;
mod config;
mod contexts;
mod daemon;
mod entry;
mod extension_cli;
mod extensions;
mod identify;
mod installed;
mod marketplace;
mod ports;
mod release_channel;
mod serve;
mod shared_reads;
mod spa;

pub use brand::Brand;
#[doc(hidden)]
pub use daemon::router_layer::RouterLayer;
#[doc(hidden)]
pub use daemon::{serve_with_config, DaemonConfig, DaemonHandle, ExtensionHostHandle, UpdateSeams};
#[doc(hidden)]
pub use entry::{main_from, main_from_config};
pub use entry::{main_with, main_with_config};
#[doc(hidden)]
pub use serve::{compose, composed_router_layer};
pub use serve::{serve, Config, Daemon, ReleaseChannel};

/// The Sources par défaut of PDO, which a binary lists when it declares none
/// through [`Config::with_default_sources`].
pub use marketplace::DEFAULT_SOURCES as DEFAULT_EXTENSION_SOURCES;

/// The extension API this build of PDO implements.
pub use pdo_extension_api as extension_api;
