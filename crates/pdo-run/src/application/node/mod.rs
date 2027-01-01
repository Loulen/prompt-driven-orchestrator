//! A node's lifecycle below the scheduler (ADR-0009, layer 2): its spawn, the
//! primitives, its prompt, its inputs and outputs, its transcript, its reap and
//! reattach.

pub mod declared_env;
pub mod extension_launch;
pub(crate) mod harness_binary;
pub mod io;
pub mod late_launch;
pub mod launch;
pub(crate) mod lives_on;
pub mod output_validation;
pub mod outputs;
pub mod primitives;
pub mod project_tiers;
pub mod prompt;
pub mod reap;
pub mod reattach;
pub mod reentry;
pub mod resumed_launch;
pub mod spawn;
pub mod stop_at_work;
pub(crate) mod support_folder;
pub mod transcript;
pub mod transcript_mirror;
pub mod unopened;
pub(crate) mod wait_again;
