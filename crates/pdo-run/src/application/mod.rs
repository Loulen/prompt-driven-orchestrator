//! The run use cases, over the context's ports.
//!
//! - Reading and writing the log: [`append_event`] (a transition, which never
//!   asks the Autorisation d'opération, D10), [`events`], [`read_run`],
//!   [`projections`], [`run_id`]; the Résumés de Run the lists read, rebuilt
//!   from the log when they are not its own ([`run_summary`], ADR-0084).
//! - The scheduler ([`scheduler`]): the interpreter of the evaluators'
//!   actions and its drivers (advance, node completion, the retry of waiting
//!   nodes, the run-level stall). A transition: it never asks the
//!   authorization.
//! - The node lifecycle ([`node`]): spawn, the primitives, prompt, inputs and
//!   outputs, reap, reattach.
//! - The gestures of an actor, one use case each, each asking the
//!   authorization: [`complete_node`], [`release_completion`], [`fail_node`],
//!   [`skip_node`], [`start_node`], [`stop_node`], [`retry_node`],
//!   [`import_files`],
//!   [`children_wait`], [`node_diff`] and the Pipeline Manager's
//!   [`commands`]. Each is handled [`gesture::by`] its Actor, so the events
//!   it appends on its Run name who made it (the audit of a Run).
//! - The Run's surfaces: creating a Run ([`create_run`]), forgetting one
//!   ([`forget_run`]), editing its repositories ([`edit_repos`]) and its own
//!   pipeline ([`run_pipeline`]), starting and stopping its Pipeline Manager
//!   ([`manager`]) — each a gesture that asks the authorization — and the
//!   reads: the list, the reapable Runs and the children ([`list`]), an
//!   artifact ([`artifact`]), the refs, a file at a ref and the source drift
//!   ([`refs`]). Each read asks the authorization too ([`read_access`],
//!   CORE-5): a list keeps the Runs the actor may read.
//! - What a command triggers once it was authorized: the archive of a Run and
//!   its descendants ([`archive`]), `retry_all` ([`retry_all`]), the Purge
//!   des caches ([`purge_caches`]), which a terminal transition triggers too.
//! - Who has a Run open in a browser ([`presence`], API 0.12): what each
//!   connection of the event stream shows, announced on the bus.
//! - The Secrets confiés of a Run, given, listed by name and erased with it
//!   ([`run_secrets`]).
//! - The Projet of each Run, in memory ([`run_projects`], API 0.36), and its
//!   worktree ([`run_worktrees`], API 0.38).
//! - The daemon's own transitions: [`boot_recovery`], the creations a stop cut
//!   ([`cut_creation`]), the [`stale`] sweep,
//!   the watch of the harness dialogs ([`harness_dialog`], CORE-400),
//!   the sandbox preparation ([`sandbox_prep`]; the container a gesture
//!   brings up again is [`rearm_sandbox`]), an edit of a run-scoped
//!   pipeline on disk ([`pipeline_modified`]).

pub mod admission_count;
pub mod affectation;
pub mod agent_chain;
pub mod append_event;
pub mod archive;
pub mod artifact;
pub mod boot_recovery;
pub mod children_wait;
pub mod commands;
pub mod complete_node;
pub mod create_run;
pub mod cut_creation;
pub mod disk_health;
pub mod durable_store;
pub mod edit_repos;
pub mod end_of_run;
pub mod events;
pub mod fail_node;
pub mod forget_run;
pub mod gesture;
pub mod harness_dialog;
pub mod import_files;
pub mod list;
pub mod manager;
pub mod merge_state;
pub mod node;
pub mod node_diff;
pub mod node_known;
pub mod operations;
pub mod paths;
pub mod pipeline_harnesses;
pub mod pipeline_modified;
pub mod ports;
pub mod preparation;
pub mod presence;
pub mod projections;
pub mod purge_caches;
pub mod read_access;
pub mod read_run;
pub(crate) mod rearm_sandbox;
pub mod refs;
pub mod release_completion;
pub mod reopen;
pub mod resume_point;
pub mod retry_all;
pub mod retry_node;
pub mod retry_preview;
mod retry_relap;
mod retry_reset;
mod retry_respawn;
mod retry_stops;
pub mod run_id;
mod run_locks;
pub mod run_pipeline;
pub mod run_projects;
pub mod run_queue;
pub(crate) mod run_reset;
pub mod run_secrets;
pub mod run_summary;
pub mod run_worktrees;
pub mod runner_events;
pub mod runs;
mod runs_options;
pub mod sandbox;
pub mod sandbox_prep;
pub mod scheduler;
pub mod session_claim;
pub mod session_run;
pub mod set_aside;
pub mod settings;
pub mod skip_node;
pub mod stale;
mod start_launch;
pub mod start_node;
pub mod starter_setup;
pub mod stop_node;
pub mod supervision;
pub mod transcript_search;
pub mod tree_cost;
mod unopened_start;
