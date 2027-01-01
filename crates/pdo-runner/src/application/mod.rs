//! The runner port and what the decision side builds on it.
//!
//! - [`Runner`]: what the decision side asks a Runner — open the link,
//!   launch, resume and end a Tentative, and the session, workspace, secret,
//!   sandbox and read operations it is made of ([`sessions`], [`workspaces`],
//!   [`secrets`], [`sandboxes`], [`reads`]).
//! - [`RunnerLink`]: the decision side's end of the link — the handshake, the
//!   ruling on each reliable event (applied once per Tentative), the
//!   acknowledgement.
//! - [`transport::EventSink`]: how a Runner's events travel to the decision
//!   side.

pub mod disk;
pub mod launch_gate;
pub mod link;
pub mod reads;
pub mod registry;
pub mod relay;
pub mod runner;
pub mod sandboxes;
pub mod secrets;
pub mod sessions;
pub mod transport;
pub mod workspaces;

pub use disk::{ProvidedDisk, RunnerPurge};
pub use launch_gate::{LaunchGate, Moment, Stopping};
pub use link::RunnerLink;
pub use registry::{ProvidedRunner, RunnerConnector, RunnerRegistry};
pub use runner::{LaunchError, Runner, RunnerUnreachable};

/// A future a port returns: boxed, so the port stays object-safe behind an
/// `Arc<dyn …>` (ADR-0079).
pub type BoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;
