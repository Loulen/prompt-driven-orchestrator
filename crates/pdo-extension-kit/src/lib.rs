//! The kit of an installed extension (CORE-452).
//!
//! An extension written against the [`Extension`] trait becomes an executable
//! the daemon starts, with a one-line `main`:
//!
//! ```no_run
//! use pdo_extension_kit::{Extension, Manifest};
//!
//! struct Hello;
//! impl Extension for Hello {
//!     fn manifest(&self) -> Manifest {
//!         Manifest::new("hello", "Hello", "0.1.0")
//!     }
//! }
//!
//! fn main() -> std::process::ExitCode {
//!     pdo_extension_kit::run(Hello)
//! }
//! ```
//!
//! The crate of an extension is a library (its `Extension`) plus that
//! executable, so a Distribution may still compile it in
//! (`main_with(extensions)`).
//!
//! This crate re-exports the whole extension API: depend on it alone. What
//! the daemon and the process say to each other is the Canal d'extension
//! ([`channel`]): the kit listens on the socket the daemon handed over,
//! answers the handshake, and serves the extension's routes as a nested
//! router would see them. Every hook crosses it except `runner_provider` and
//! `runner_transport`: an installed extension cannot provide a Runner.
//!
//! Put [`extension`] on the `impl Extension` block: the extension then declares
//! exactly the hooks it overrides, and the daemon sends it no other. Without
//! it, the daemon sends every hook (correct, slower), and the kit says so on
//! the standard error when it starts.
//!
//! A process the daemon did not start refuses to run: it has no channel.

mod hooks;
mod serve;

/// The extension API under its own name, for the paths that spell it out.
pub use pdo_extension_api as extension_api;
pub use pdo_extension_api::*;

pub use pdo_extension_macros::extension;
pub use serve::run;
