//! The contract's guarantees, as pure rules: a reliable event is applied once
//! per Tentative ([`DeliveryLedger`]), a Tentative is launched once
//! ([`LaunchRegistry`]), a session in launch is alive for the sweep until
//! its launch answers ([`SessionsInLaunch`]), a reliable event is resent
//! until acknowledged ([`Outbox`]), and a relayed completion completes its
//! own Tentative ([`CompletionTargets`]).

mod completion_targets;
mod in_launch;
mod launch_registry;
mod ledger;
mod outbox;
mod probe_cache;

pub use completion_targets::{CompletionTargets, Replaced};
pub use in_launch::SessionsInLaunch;
pub use launch_registry::{Claim, LaunchRegistry};
pub use ledger::{Admission, DeliveryLedger};
pub use outbox::Outbox;
pub use probe_cache::{from_epoch_ms, to_epoch_ms, ProbeCache};
