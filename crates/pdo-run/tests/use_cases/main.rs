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
mod command_answers;
mod commands;
mod cut_by_end;
mod dead_last_branch;
mod disk_health;
mod empty_list;
mod end_by_node;
mod end_race;
mod failed_lap;
mod fakes;
mod forced_route;
mod forced_route_waits;
mod gestures;
mod halt_at_end;
mod import_files;
mod late_verdicts;
mod limit_reached;
mod loop_laps;
mod loop_node_not_entered;
mod lowered_cap;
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
mod required_input_laps;
mod retry_item;
mod retry_race;
mod retry_stops;
mod route_past_a_stop;
mod run_projects;
mod run_summary;
mod scheduler;
mod skipping;
mod start_to_end;
mod stopped_is_named;
mod surfaces;
mod two_ways_back;
mod waiting_resume;
