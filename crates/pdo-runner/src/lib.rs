//! The `runner` bounded context (ADR-0079): the runner contract between the
//! decision side of a Run and its execution.
//!
//! - [`domain`]: the contract's messages — the Commande de nœud, the events and
//!   the Fin de nœud, the opening handshake and its protocol version — and its
//!   guarantees as pure rules: a reliable event resent until acknowledged and
//!   applied once per Tentative, a Tentative never launched twice. Pure.
//! - [`application`]: the [`application::Runner`] port the decision side speaks
//!   through, the link that opens it and rules on what it reports, and the
//!   transport port the events travel by.
//! - [`adapters`]: the in-memory transport and the embedded Runner — the
//!   execution inside the daemon (tmux, git worktrees and merges, Docker).
//!
//! Upstream of it: the session, workspace, sandbox and harness contexts, whose
//! mechanics the embedded Runner drives. The run context depends on this one,
//! never the reverse.

pub mod adapters;
pub mod application;
pub mod domain;

pub use application::{Runner, RunnerLink};
pub use domain::contract::{AttemptKey, PROTOCOL_VERSION};
