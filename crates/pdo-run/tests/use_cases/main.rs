//! Stage 2 of the test pyramid (ADR-0080): the run context's use cases
//! against in-memory adapters of every port.
//!
//! One binary for every use case, so the crate links its tests once.

mod affectation;
mod affectation_actor;
mod agent_chain;
mod append_event;
mod at_rest;
mod bump_region;
mod collection_end_reason;
mod collection_slots;
mod commands;
mod cut_by_end;
mod cut_creation;
mod dialog_watch;
mod disk_health;
mod end_by_node;
mod end_of_run;
mod end_race;
mod failed_launch;
mod fakes;
mod forced_route;
mod gestures;
mod halt_at_end;
mod import_files;
mod late_unrouted;
mod late_verdicts;
mod loop_laps;
mod manual_start;
mod on_demand;
mod open_lap;
mod open_lap_cost;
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
mod two_ways_back;
mod waiting_resume;
