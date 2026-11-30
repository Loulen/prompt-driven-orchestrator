//! The contract's guarantees, as pure rules: a reliable event is applied once
//! per Tentative ([`DeliveryLedger`]), a Tentative is launched once
//! ([`LaunchRegistry`]), and a reliable event is resent until acknowledged
//! ([`Outbox`]).

mod launch_registry;
mod ledger;
mod outbox;

pub use launch_registry::{Claim, LaunchRegistry};
pub use ledger::{Admission, DeliveryLedger};
pub use outbox::Outbox;
