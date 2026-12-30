//! Stage 2 of the test pyramid (ADR-0080): the run context's use cases
//! against in-memory adapters of every port.
//!
//! One binary for every use case, so the crate links its tests once.

mod affectation;
mod affectation_actor;
mod agent_chain;
mod append_event;
mod at_rest;
mod commands;
mod disk_health;
mod end_by_node;
mod end_race;
mod fakes;
mod gestures;
mod halt_at_end;
mod import_files;
mod late_verdicts;
mod manual_start;
mod on_demand;
mod operation_projects;
mod ports;
mod project_tiers;
mod projections;
mod provider_relaunch;
mod pruning;
mod read_access;
mod read_run;
mod retry_item;
mod retry_race;
mod retry_stops;
mod run_projects;
mod run_summary;
mod scheduler;
mod skipping;
mod start_to_end;
mod surfaces;
mod waiting_resume;
