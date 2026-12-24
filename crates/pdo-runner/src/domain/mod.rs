//! The runner contract and its guarantees. Pure: no process, no file, no
//! network.

pub mod build_cache;
pub mod contract;
pub mod disk;
pub mod end_of_run;
pub mod folder_relay;
pub mod guarantees;
pub mod harness_missing;
pub mod harness_versions;
pub mod host_diagnostics;
pub mod placement;
pub mod push_failure;
pub mod resume_point;
pub mod seed_batches;
pub mod session_end;
