//! Stage 2 of the test pyramid (ADR-0080): the run context's use cases
//! against in-memory adapters of every port.
//!
//! One binary for every use case, so the crate links its tests once.

mod affectation;
mod affectation_actor;
mod agent_chain;
mod append_event;
mod commands;
mod disk_health;
mod end_by_node;
mod end_race;
mod fakes;
#[path = "../../src/domain/graph_text.rs"]
mod graph_text;
mod halt_at_end;
mod import_files;
mod machine;
mod manual_start;
mod operation_projects;
mod pipeline_manager;
mod play;
mod plays;
mod ports;
mod project_tiers;
mod projections;
mod read_access;
mod read_run;
mod retry_item;
mod retry_race;
mod retry_stops;
mod run_projects;
mod run_summary;
mod scheduler;
mod surfaces;
mod sweeps;
mod waiting_resume;
