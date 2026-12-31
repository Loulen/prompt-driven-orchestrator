//! The harness domain: pure rules and parsers, no I/O.

pub mod agent_choice;
pub mod argv;
pub mod background_work;
pub mod catalogue;
pub(crate) mod claude_background;
pub mod claude_transcript;
pub mod context_peak;
pub(crate) mod copilot_background;
pub mod copilot_journal;
pub mod pi_session;
pub mod probes;
pub mod registry;
pub mod resolver;
pub mod secret_fingerprint;
pub mod secret_mask;
pub mod steering;
pub mod support;
pub mod transcript;
