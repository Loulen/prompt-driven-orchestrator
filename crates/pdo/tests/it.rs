//! Single integration-test binary.
//!
//! Every file in `tests/` is a module of this one target instead of its own test
//! binary. Cargo statically links the whole crate into each test binary; at ~254 MB
//! a piece, 50 binaries meant ~12.6 GB of linker output and 50 serial links on every
//! full build — paid again in each fresh PDO worktree. One target, one link.
//!
//! Adding a test file: drop it in `tests/`, add a `#[path]` line below, and use
//! `crate::common::` for the shared harness (a per-file `mod common;` no longer
//! resolves from a submodule).
//!
//! Tests now share a process, so they run as threads under `cargo test`. Use
//! `cargo nextest run` for per-test process isolation.

mod common;

/// CORE-596: strips the inherited `PDO_*` (a PDO node's identity) and `GIT_*`
/// (its git settings) before `main`, single-threaded, so neither the in-process
/// daemons nor any child see them, under `cargo nextest` and `cargo test` alike.
/// A child re-running this binary keeps those its parent set
/// (`host_env::SCRUBBED_MARKER`).
/// Linux and macOS only, the platforms PDO builds on. See `common::host_env`.
#[used]
#[cfg_attr(
    any(target_os = "linux", target_os = "android"),
    link_section = ".init_array"
)]
#[cfg_attr(target_vendor = "apple", link_section = "__DATA,__mod_init_func")]
static SCRUB_INHERITED_NODE_ENV: extern "C" fn() = {
    extern "C" fn scrub() {
        common::host_env::scrub_inherited_node_env();
    }
    scrub
};

#[path = "host_env_scrub.rs"]
mod host_env_scrub;

pub(crate) static HARNESS_PROBE_ENV_LOCK: tokio::sync::Mutex<()> =
    tokio::sync::Mutex::const_new(());

#[path = "admission_concurrency.rs"]
mod admission_concurrency;

#[path = "cli_complete_does_not_panic.rs"]
mod cli_complete_does_not_panic;

#[path = "cli_waits_past_thirty_seconds.rs"]
mod cli_waits_past_thirty_seconds;

#[path = "extension_identity.rs"]
mod extension_identity;

#[path = "extension_bug_report.rs"]
mod extension_bug_report;

#[path = "actor_appearance.rs"]
mod actor_appearance;

#[path = "actor_agent_default.rs"]
mod actor_agent_default;

#[path = "cli_hook.rs"]
mod cli_hook;

#[path = "cli_operator.rs"]
mod cli_operator;

#[path = "cli_run_create.rs"]
mod cli_run_create;

#[path = "default_source_branch.rs"]
mod default_source_branch;
#[path = "node_source_branch.rs"]
mod node_source_branch;
#[path = "project_launch_defaults.rs"]
mod project_launch_defaults;
#[path = "run_project_of_repository.rs"]
mod run_project_of_repository;

#[path = "cli_review.rs"]
mod cli_review;

#[path = "cli_run_status.rs"]
mod cli_run_status;
#[path = "disk_health.rs"]
mod disk_health;
#[path = "durable_store_home.rs"]
mod durable_store_home;

#[path = "cli_session.rs"]
mod cli_session;

#[path = "cli_settings.rs"]
mod cli_settings;

#[path = "cli_skill.rs"]
mod cli_skill;

#[path = "cli_stats.rs"]
mod cli_stats;

#[path = "cli_trigger.rs"]
mod cli_trigger;

#[path = "cli_run_gestures.rs"]
mod cli_run_gestures;

#[path = "cli_pipeline.rs"]
mod cli_pipeline;

#[path = "cli_pipeline_draft.rs"]
mod cli_pipeline_draft;

#[path = "cli_pipeline_template.rs"]
mod cli_pipeline_template;

#[path = "cli_wait_exit_codes.rs"]
mod cli_wait_exit_codes;

#[path = "cost_prices.rs"]
mod cost_prices;

#[path = "cut_creation.rs"]
mod cut_creation;
#[path = "cut_creation_on_runner.rs"]
mod cut_creation_on_runner;
#[path = "cut_creation_process.rs"]
mod cut_creation_process;

#[path = "declared_wait.rs"]
mod declared_wait;

#[path = "turn_end_resume.rs"]
mod turn_end_resume;

#[path = "turn_end_background_work.rs"]
mod turn_end_background_work;

#[path = "pi_turn_end_wait.rs"]
mod pi_turn_end_wait;

#[path = "copilot_turn_end_wait.rs"]
mod copilot_turn_end_wait;

#[path = "wait_for_started_nodes.rs"]
mod wait_for_started_nodes;

#[path = "daemon_bind.rs"]
mod daemon_bind;

// The structural checks (route coverage, hexagonal rule, 400 lines, doc links)
// read the repository as text: they live in `crates/tidy` (every level of `make test`).

// The composition root: `serve(config, extensions)` and the `identify` middleware.
#[path = "composition_root.rs"]
mod composition_root;

// The session context's Operations under a refusing extension (#920).
#[path = "session_authorization.rs"]
mod session_authorization;

// The extension API (#930): the internal test extension, the Autorisation
// d'opération against the real daemon, and the demo daemon of the Feature Paths
// (ignored: it serves until killed).
mod test_extension;

#[path = "extension_authorization.rs"]
mod extension_authorization;

// The whole `pdo` binary of a distribution, `main_with(extensions)` (#23).
#[path = "main_with.rs"]
mod main_with;

// A Run on a Runner an extension provides, in another process (CORE-388).
#[path = "provided_runner.rs"]
mod provided_runner;

#[path = "provided_runner_sessions.rs"]
mod provided_runner_sessions;

// The Capacité a provider of Runners gives, in `GET /sessions` and on `/ws`.
#[path = "provided_runner_capacity.rs"]
mod provided_runner_capacity;

// A Tentative relaunched on a Runner presumed lost stops the earlier one
// (CORE-493).
#[path = "provided_runner_tentative.rs"]
mod provided_runner_tentative;
// A Runner presumed lost that comes back: its node runs on, the sessions of
// earlier Tentatives are stopped (CORE-502).
#[path = "provided_runner_reconnect.rs"]
mod provided_runner_reconnect;
// CORE-737: a daemon restarted, its Runner linked, its sessions not reported yet.
#[path = "provided_runner_first_report.rs"]
mod provided_runner_first_report;
// CORE-737: Recover of a node interrupted before its Run changed Runner.
#[path = "provided_runner_recover_moved.rs"]
mod provided_runner_recover_moved;
// The versions of the harnesses a Runner declares, read by an extension.
#[path = "provided_runner_harness_versions.rs"]
mod provided_runner_harness_versions;
// What a Run leaves on its Runner stops at its end and its archive
// (ADR-0136, the Ménage de fin de Run).
#[path = "provided_runner_end_of_run.rs"]
mod provided_runner_end_of_run;

// The Dossier privé of a Run, on the embedded Runner and on a provided one.
#[path = "run_private_dir.rs"]
mod run_private_dir;
// The Secrets confiés it holds: given, used, erased, masked.
#[path = "run_secrets.rs"]
mod run_secrets;
#[path = "secret_request.rs"]
mod secret_request;

// The transcript of a node there, read while it runs (CORE-439).
// Its Transcript gardé, kept at its archive (CORE-579).
#[path = "provided_runner_kept_transcript.rs"]
mod provided_runner_kept_transcript;
#[path = "provided_runner_transcript.rs"]
mod provided_runner_transcript;

// What the harness writes in stopping arrives as a last delta (CORE-581).
#[path = "provided_runner_last_delta.rs"]
mod provided_runner_last_delta;

// The cost of a node there, read while it runs (CORE-440).
#[path = "provided_runner_cost.rs"]
mod provided_runner_cost;

// Creating a Run there safely: a link written from a tokio task, a refused
// clone with its cause, a relaunch from the last pushed commit (CORE-391).
#[path = "provided_runner_creation.rs"]
mod provided_runner_creation;

#[path = "provided_runner_deaths.rs"]
mod provided_runner_deaths;

// A session en lancement on a provided Runner: alive for the sweep, stopped
// when its node moved on, its death told with its machine's diagnostics
// (CORE-506).
#[path = "provided_runner_launch.rs"]
mod provided_runner_launch;

// A node there publishes its live artifacts to the daemon, and mounts a page
// and hands a file to an extension's command line from the Runner's disk.
#[path = "provided_runner_files.rs"]
mod provided_runner_files;

// A file imported into a node running there reaches its Runner, or the import
// is refused whole (CORE-715).
#[path = "provided_runner_import.rs"]
mod provided_runner_import;

// The Modèle d'interface of an interactive node reaches its agent, on the
// embedded Runner and on a provided one, never committed (CORE-627).
#[path = "interface_template_launch.rs"]
mod interface_template_launch;

// `recover_node` resumes the conversation on the Runner still connected
// (CORE-401).
#[path = "provided_runner_recover.rs"]
mod provided_runner_recover;

// The Point de reprise: pushed at a turn end, restored and the conversation
// resumed on another Runner after a loss, deleted at the Run's end (ADR-0133).
#[path = "provided_runner_resume_dialog.rs"]
mod provided_runner_resume_dialog;
#[path = "provided_runner_resume_point.rs"]
mod provided_runner_resume_point;
// The relaunch after a loss looks for the conversation in the mirror first,
// asks as the Run's creator, and resumes on the embedded Runner too
// (CORE-528).
#[path = "provided_runner_relaunch.rs"]
mod provided_runner_relaunch;
// The relaunch a provider asks never reopens a Run cancelled before it or
// during it; a person's still does (CORE-732).
#[path = "provided_runner_cancelled_relaunch.rs"]
mod provided_runner_cancelled_relaunch;
// A Runner lost while it launches a node: lost with it, relaunched by its
// provider (CORE-732).
#[path = "provided_runner_lost_launch.rs"]
mod provided_runner_lost_launch;
// The Mise de côté of a Run and its Reprise, here or elsewhere (ADR-0133).
// The skills of a node on a provided Runner, in its sub-worktree there,
// never committed (CORE-507, ADR-0062).
#[path = "provided_runner_set_aside.rs"]
mod provided_runner_set_aside;
#[path = "provided_runner_set_aside_conversation.rs"]
mod provided_runner_set_aside_conversation;
#[path = "provided_runner_set_aside_no_harness.rs"]
mod provided_runner_set_aside_no_harness;
// A Run that ended while it was set aside, started again by each gesture that
// can: on the Runner its provider gives it, with its uncommitted work.
#[path = "provided_runner_ended_set_aside.rs"]
mod provided_runner_ended_set_aside;
// Archiving a Run whose work is set aside: refused while only its Point de
// reprise holds a file or a commit, named.
#[path = "provided_runner_archive_set_aside.rs"]
mod provided_runner_archive_set_aside;
// The background work of an agent on a provided Runner: read at its turn end,
// it holds the wait and the Mise de côté back (CORE-532).
#[path = "provided_runner_background_work.rs"]
mod provided_runner_background_work;
#[path = "provided_runner_skills.rs"]
mod provided_runner_skills;
// The Drain of a provided Runner, the sessions a previous process left, and
// the relaunch a provider asks for a proven loss (ADR-0133).
#[path = "provided_runner_drain.rs"]
mod provided_runner_drain;

// A push the remote refuses at a node's delivery names the push (CORE-405).
#[path = "provided_runner_queue.rs"]
mod provided_runner_queue;

// A Run without a repository on a provided Runner: assigned, waiting, refused,
// set aside and resumed like the others.
#[path = "provided_runner_no_repository.rs"]
mod provided_runner_no_repository;

// The places of the embedded Runner, as the provider counts them: a Run
// without a repository takes one and waits for one like any other.
#[path = "embedded_runner_places.rs"]
mod embedded_runner_places;

#[path = "provided_runner_push.rs"]
mod provided_runner_push;

// The caches of a Run purged on its provided Runner, and that Runner's Santé
// du disque per Runner (CORE-397).
#[path = "provided_runner_disk.rs"]
mod provided_runner_disk;

// A Run cloned through the Runner's Dépôt de référence (CORE-443).
#[path = "provided_runner_reference.rs"]
mod provided_runner_reference;

// The session cap bounds the daemon's machine: a node on a provided Runner
// takes no slot (CORE-527).
#[path = "provided_runner_session_cap.rs"]
mod provided_runner_session_cap;

// The Affectation is asked with the harness the Run runs on (CORE-432).
#[path = "provided_runner_harness.rs"]
mod provided_runner_harness;

// A clone the remote refuses the credentials of fails the Run, by name
// (CORE-444).
#[path = "provided_runner_git_refusal.rs"]
mod provided_runner_git_refusal;

// A Run on a provided Runner is answered at its Affectation, then prepared
// there: it starts once cloned, or fails with the cause (CORE-441).
#[path = "provided_runner_preparation.rs"]
mod provided_runner_preparation;

// The git operations of a Run on a provided Runner name its Projet, after a
// restart or a Reprise too (CORE-759).
#[path = "provided_runner_git_project.rs"]
mod provided_runner_git_project;

// The address of a repository as written, beside the one the machine's git
// settings give, for the operations of a Run on a provided Runner.
#[path = "provided_runner_git_address.rs"]
mod provided_runner_git_address;

// A seed larger than a frame of the link goes in several `Seed`s: the link
// stays up and the next node launches (CORE-504).
#[path = "provided_runner_seed.rs"]
mod provided_runner_seed;

// A completion and a Fin de nœud past a frame of the link ship what fits and
// note the rest: the link holds for every Run of the Runner (CORE-545).
#[path = "provided_runner_frame_budget.rs"]
mod provided_runner_frame_budget;

// A test of a provided Runner leaves no process nor tmux socket behind, one
// that panics too.
#[path = "provided_runner_leftovers.rs"]
mod provided_runner_leftovers;

// A mount de port of a Run on a provided Runner, over its link (CORE-594).
#[path = "provided_runner_port_mount.rs"]
mod provided_runner_port_mount;

// A harness blocked on a dialog awaits the user, on every Runner
// (CORE-400).
#[path = "harness_dialog.rs"]
mod harness_dialog;

#[path = "extension_mutation_routes.rs"]
mod extension_mutation_routes;

// A Trigger fire is an Operation whose Acteur is the Trigger (#927).
#[path = "extension_trigger_fire.rs"]
mod extension_trigger_fire;

// The fire history filtered on its outcomes (CORE-415).
#[path = "trigger_fires_filter.rs"]
mod trigger_fires_filter;
#[path = "trigger_write_guard.rs"]
mod trigger_write_guard;

// The launch of a Node (API 0.8, CORE-4): the Run's creator, the extensions'
// variables and preamble, `CLAUDE_CONFIG_DIR`, a suspended Trigger.
#[path = "extension_node_launch.rs"]
mod extension_node_launch;

// A node in launch on the embedded Runner is alive for the sweep (CORE-679).
#[path = "embedded_runner_launch.rs"]
mod embedded_runner_launch;

// The Miroir des transcripts of a Run on the embedded Runner (CORE-580).
#[path = "embedded_transcript_mirror.rs"]
mod embedded_transcript_mirror;

// The declared variables (CORE-382): four layers over HTTP, merged by name in
// a script node's session, tokens, reserved names, secrets.
#[path = "declared_env.rs"]
mod declared_env;

// The environment of a network git operation of the daemon: what an extension
// provides for its Actor, off every argv, and the refusal it names.
#[path = "extension_git_env.rs"]
mod extension_git_env;

// The environment of a Trigger's guard (its last editor's, off every argv) and
// its end, told to the extensions whatever it is.
#[path = "extension_guard_env.rs"]
mod extension_guard_env;

// CORE-61, API 0.13: the launch of every agent session with who starts it, the
// session events.
#[path = "extension_sessions.rs"]
mod extension_sessions;

#[path = "hosted_sessions.rs"]
mod hosted_sessions;
// What an earlier version held outside any Run, stopped at the first start.
#[path = "former_sessions.rs"]
mod former_sessions;
// The Garde de pilotage of a Session hébergée.
// The sessions of the extensions as Runs of one agent: where they work, their
// questions, what their Run refuses.
#[path = "session_runs.rs"]
mod session_runs;

// What enumerates the Runs says whether it counts them: the list, the CLI, the
// Stats, the archive.
#[path = "session_runs_listed.rs"]
mod session_runs_listed;

// The same on a Runner an extension provides, under a floor.
#[path = "session_runs_on_runner.rs"]
mod session_runs_on_runner;

// Their Mise de côté: their place given back, then their resume.
#[path = "session_set_aside.rs"]
mod session_set_aside;

#[path = "hosted_pilot_guard.rs"]
mod hosted_pilot_guard;

// The Agent de support: one per Actor, a Run without a place, with its Actor's rights.
#[path = "support_agent.rs"]
mod support_agent;
#[path = "support_agent_on_runner.rs"]
mod support_agent_on_runner;
#[path = "support_agent_places.rs"]
mod support_agent_places;
#[path = "support_agent_sources.rs"]
mod support_agent_sources;

// API 0.23: an extension answers a Node that waits for a person.
#[path = "extension_node_write.rs"]
mod extension_node_write;

// The Actor of the gestures on a Run, on its events and `pdo run events`.
#[path = "gesture_actor.rs"]
mod gesture_actor;

// A page mounted from a node session is judged in the Projet of its Run.
#[path = "extension_page_mounts.rs"]
mod extension_page_mounts;

// CORE-43: the delivery of a Node signed by the identity an extension gives it.
#[path = "delivery_identity.rs"]
mod delivery_identity;

#[path = "extension_overwrite.rs"]
mod extension_overwrite;

// API 0.9: the extension data of a Run's creation, `--ext`, `Host::create_run`.
#[path = "extension_run_creation.rs"]
mod extension_run_creation;

// The rest of the extension API (#931): attributes, events, routes, `/ext`.
#[path = "extension_hooks.rs"]
mod extension_hooks;

// `pdo ext <id> <args…>` (#33): the agent's command line of an extension.
#[path = "extension_cli.rs"]
mod extension_cli;
// An extension's own mutations through its Host (#34): refusable by any
// extension, published on `/ws`, stamped by the others.
#[path = "extension_interop.rs"]
mod extension_interop;

// CORE-3: the catalogue of the Ressources, and the Projets of an Operation.
#[path = "extension_catalogue.rs"]
mod extension_catalogue;

// An extension installed from a file, in its own process (CORE-452).
#[path = "extension_contract.rs"]
mod extension_contract;
#[path = "extension_frozen.rs"]
mod extension_frozen;
#[path = "extension_installed.rs"]
mod extension_installed;
#[path = "extension_installed_host.rs"]
mod extension_installed_host;

// CORE-454: every hook of the extension API, compiled and installed, same assertions.
#[path = "extension_hooks_installed.rs"]
mod extension_hooks_installed;
// CORE-454: the cost of a hook with N installed extensions (the ADR draft's figures).
#[path = "extension_hook_cost.rs"]
mod extension_hook_cost;
// CORE-454: an installed extension that is killed, hangs, crashes in a loop.
#[path = "extension_installed_failure.rs"]
mod extension_installed_failure;

#[path = "marketplace.rs"]
mod marketplace;

#[path = "marketplace_versions.rs"]
mod marketplace_versions;

// CORE-476: the Sources par défaut a Distribution declares.
#[path = "marketplace_defaults.rs"]
mod marketplace_defaults;

// CORE-5: the reads (Runs, `/ws`, Projets, the disk) and the question of
// authorization, with the measure of `GET /runs` over 500 Runs.
#[path = "extension_reads.rs"]
mod extension_reads;

#[path = "extension_concealed_reads.rs"]
mod extension_concealed_reads;

// API 0.11: the name of a Projet for an extension, the signal of the
// Triggers, the Triggers read in the Projets of their repository.
#[path = "extension_projets_triggers.rs"]
mod extension_projets_triggers;

// Adding a repository to a Projet, judged in that Projet.
#[path = "extension_repository_projects.rs"]
mod extension_repository_projects;

// API 0.11: an extension's event guarded by a read on `/ws`, and the
// `operation_applied` on an extension's Ressource guarded by its entity's.
#[path = "extension_event_guard.rs"]
mod extension_event_guard;

#[path = "extension_public_url.rs"]
mod extension_public_url;
#[path = "extension_session_cap.rs"]
mod extension_session_cap;

// An extension imposes the Sandbox on the embedded Runner.
#[path = "extension_sandbox_floor.rs"]
mod extension_sandbox_floor;
// ... from the `start` of an installed one, before and after its process answers.
#[path = "extension_installed_sandbox_floor.rs"]
mod extension_installed_sandbox_floor;

#[path = "extension_run_view.rs"]
mod extension_run_view;

// The État de fusion of a Run, as an extension reads it in git.
#[path = "extension_merge_state.rs"]
mod extension_merge_state;
// ... wherever the Run's files are: no repository, the Racine des Runs, a
// provided Runner.
#[path = "extension_merge_state_places.rs"]
mod extension_merge_state_places;
// Archiving a Run checks first that its work is retained.
#[path = "archive_retained_work.rs"]
mod archive_retained_work;
// ... and asks a provided Runner what its clone holds.
#[path = "provided_runner_archive_clone.rs"]
mod provided_runner_archive_clone;

#[path = "archive_before_teardown.rs"]
mod archive_before_teardown;
// One damaged row of `pdo.db` must not keep the daemon from starting.
#[path = "damaged_row_at_start.rs"]
mod damaged_row_at_start;
// The Archivage incomplet a person sees and retries (`retry_teardown`).
#[path = "archive_retry_teardown.rs"]
mod archive_retry_teardown;
// The history of the Runs (a period's Runs, a Run's events, its
// Messages de pilotage), as an extension reads it through its Host.
#[path = "extension_run_history.rs"]
mod extension_run_history;

// API 0.34: the Projet a Run was launched in, as an extension reads it.
#[path = "extension_run_project.rs"]
mod extension_run_project;

// CORE-516: the daemon gzips its answers for who accepts it.
#[path = "http_compression.rs"]
mod http_compression;

// `/ext/<id>` of an extension that is not there: 404 JSON, never the SPA (#22).
#[path = "extension_not_found.rs"]
mod extension_not_found;

#[path = "demo_daemon.rs"]
mod demo_daemon;

// The refactor net (#914): one file per bounded context, for the routes no
// other test called.
#[path = "routes_pipeline.rs"]
mod routes_pipeline;

#[path = "routes_pipeline_validation.rs"]
mod routes_pipeline_validation;

#[path = "routes_starter_pipelines.rs"]
mod routes_starter_pipelines;

#[path = "routes_clones.rs"]
mod routes_clones;
#[path = "routes_repos.rs"]
mod routes_repos;

#[path = "routes_review.rs"]
mod routes_review;

#[path = "routes_run.rs"]
mod routes_run;

#[path = "routes_session.rs"]
mod routes_session;

#[path = "routes_settings.rs"]
mod routes_settings;

#[path = "routes_stats.rs"]
mod routes_stats;

#[path = "routes_trigger.rs"]
mod routes_trigger;

#[path = "routes_workspace.rs"]
mod routes_workspace;

#[path = "run_create_upload_errors.rs"]
mod run_create_upload_errors;

#[path = "stats_cost_by_model.rs"]
mod stats_cost_by_model;
#[path = "stats_cost_roll_up.rs"]
mod stats_cost_roll_up;

#[path = "node_transcript.rs"]
mod node_transcript;

#[path = "run_transcript_search.rs"]
mod run_transcript_search;
#[path = "run_transcript_search_bench.rs"]
mod run_transcript_search_bench;

#[path = "brand.rs"]
mod brand;
#[path = "release_channel.rs"]
mod release_channel;
#[path = "update_apply.rs"]
mod update_apply;
#[path = "update_check.rs"]
mod update_check;

#[path = "telemetry.rs"]
mod telemetry;

#[path = "edit_self_write_loop.rs"]
mod edit_self_write_loop;

#[path = "frontmatter_validation.rs"]
mod frontmatter_validation;

#[path = "fs_browse.rs"]
mod fs_browse;

#[path = "page_guide.rs"]
mod page_guide;

#[path = "page_mounts.rs"]
mod page_mounts;

#[path = "port_mounts.rs"]
mod port_mounts;

// The entry to a mount de port through PDO (ticket, cookie, Droits) and the
// same-site guard of PDO's origin.
#[path = "port_mount_entry.rs"]
mod port_mount_entry;

#[path = "guard_dry_run.rs"]
mod guard_dry_run;

#[path = "guard_dry_run_timeout.rs"]
mod guard_dry_run_timeout;

#[path = "harness_catalogue_served.rs"]
mod harness_catalogue_served;

#[path = "harness_catalogue_sources.rs"]
mod harness_catalogue_sources;

#[path = "harness_catalogue_sources_pi.rs"]
mod harness_catalogue_sources_pi;

#[path = "harness_default_registration.rs"]
mod harness_default_registration;

#[path = "harness_freeze_resume.rs"]
mod harness_freeze_resume;

#[path = "harness_resume_frozen_gone.rs"]
mod harness_resume_frozen_gone;

#[path = "harness_missing_on_host.rs"]
mod harness_missing_on_host;

#[path = "run_never_silent.rs"]
mod run_never_silent;

#[path = "pipeline_draft.rs"]
mod pipeline_draft;

#[path = "pipeline_versions.rs"]
mod pipeline_versions;

#[path = "hot_reload_conflict.rs"]
mod hot_reload_conflict;

#[path = "library_node_ports.rs"]
mod library_node_ports;

#[path = "log_level_default.rs"]
mod log_level_default;

#[path = "loop_command_truth.rs"]
mod loop_command_truth;

#[path = "manager_pty.rs"]
mod manager_pty;

#[path = "mid_run_edits.rs"]
mod mid_run_edits;

#[path = "multi_iter.rs"]
mod multi_iter;

#[path = "multi_repo_run.rs"]
mod multi_repo_run;

#[path = "mutation_policy.rs"]
mod mutation_policy;

#[path = "node_delivery.rs"]
mod node_delivery;

#[path = "node_done_detach.rs"]
mod node_done_detach;

#[path = "node_import.rs"]
mod node_import;

#[path = "node_agent_input.rs"]
mod node_agent_input;
#[path = "node_reply.rs"]
mod node_reply;

#[path = "node_io.rs"]
mod node_io;

#[path = "node_prompt.rs"]
mod node_prompt;

#[path = "notes_round_trip.rs"]
mod notes_round_trip;

#[path = "pipeline_prompt_orphans.rs"]
mod pipeline_prompt_orphans;

#[path = "process_lifecycle.rs"]
mod process_lifecycle;

#[path = "project_harness_resolution.rs"]
mod project_harness_resolution;

#[path = "pty_bridge.rs"]
mod pty_bridge;

// ADR-0083: `/ws` and the PTY answer the client's Close; the journal of the
// WebSockets (openings, closings, refused upgrades).
#[path = "ws_closing.rs"]
mod ws_closing;

// ADR-0083 §6: a `/ws` client that lost messages is told to `resync`.
#[path = "ws_resync.rs"]
mod ws_resync;

#[path = "shared_terminal.rs"]
mod shared_terminal;

#[path = "recent_repos.rs"]
mod recent_repos;

#[path = "restart_node_truth.rs"]
mod restart_node_truth;

#[path = "retry_loop_member.rs"]
mod retry_loop_member;

// A Retry before a bounded loop goes on at its next lap (CORE-681).
#[path = "retry_before_loop.rs"]
mod retry_before_loop;

// A Retry inside a bounded loop reads the review of the lap before (CORE-643).
#[path = "retry_loop_remarks.rs"]
mod retry_loop_remarks;

// A Retry in a collection replays one item and keeps the others (CORE-644).
#[path = "retry_collection_item.rs"]
mod retry_collection_item;

// A Retry before a collection plays the whole new list (CORE-722).
#[path = "retry_before_collection.rs"]
mod retry_before_collection;

// What feeds a collection, and what it holds behind a loop (CORE-722).
#[path = "collection_feeders.rs"]
mod collection_feeders;

#[path = "loop_member_first_lap.rs"]
mod loop_member_first_lap;

// A join of a loop waits for its feeders at every lap (CORE-688).
#[path = "loop_join_lap.rs"]
mod loop_join_lap;

// The exit of a loop keeps its `reason:` (CORE-665).
#[path = "loop_exit_reason.rs"]
mod loop_exit_reason;

#[path = "run_diff_range.rs"]
mod run_diff_range;

#[path = "review_comments.rs"]
mod review_comments;

#[path = "review_comment_actor.rs"]
mod review_comment_actor;

#[path = "review_delivery.rs"]
mod review_delivery;

#[path = "collection_lap_death.rs"]
mod collection_lap_death;

#[path = "run_pause_reopen.rs"]
mod run_pause_reopen;

#[path = "run_naming.rs"]
mod run_naming;

#[path = "run_scoped_pipeline.rs"]
mod run_scoped_pipeline;

#[path = "runs_root.rs"]
mod runs_root;

#[path = "run_shell.rs"]
mod run_shell;

#[path = "runs_list_target_repo.rs"]
mod runs_list_target_repo;

#[path = "runs_list_archived.rs"]
mod runs_list_archived;

#[path = "run_provenance.rs"]
mod run_provenance;

#[path = "run_tree_cost.rs"]
mod run_tree_cost;

#[path = "orchestrator_binding.rs"]
mod orchestrator_binding;

#[path = "sandbox_observability.rs"]
mod sandbox_observability;

#[path = "sandbox_profiles.rs"]
mod sandbox_profiles;

#[path = "skill_bank.rs"]
mod skill_bank;

#[path = "skill_bundle.rs"]
mod skill_bundle;

#[path = "skill_document.rs"]
mod skill_document;

#[path = "skill_delivery.rs"]
mod skill_delivery;

#[path = "skill_seed.rs"]
mod skill_seed;

#[path = "sandbox_tracer.rs"]
mod sandbox_tracer;

#[path = "pruned_routing.rs"]
mod pruned_routing;

#[path = "convergence_dataflow.rs"]
mod convergence_dataflow;

#[path = "edge_condition_carried_output.rs"]
mod edge_condition_carried_output;

#[path = "script_node.rs"]
mod script_node;

#[path = "serializer_round_trip.rs"]
mod serializer_round_trip;

#[path = "session_cap_admission.rs"]
mod session_cap_admission;

#[path = "service_bind_cli.rs"]
mod service_bind_cli;

#[path = "service_probe_auth.rs"]
mod service_probe_auth;

#[path = "smoke_daemon.rs"]
mod smoke_daemon;

#[path = "spawn_abort_recovery.rs"]
mod spawn_abort_recovery;

#[path = "start_node.rs"]
mod start_node;

#[path = "sub_worktree_survive.rs"]
mod sub_worktree_survive;

#[path = "support_table_committed.rs"]
mod support_table_committed;

#[path = "switch_when_validation.rs"]
mod switch_when_validation;

#[path = "tmux_lifecycle.rs"]
mod tmux_lifecycle;

#[path = "tmux_run_spawn.rs"]
mod tmux_run_spawn;

#[path = "trigger_scheduler.rs"]
mod trigger_scheduler;

#[path = "turn_end_autocomplete.rs"]
mod turn_end_autocomplete;

#[path = "waiting_node_starvation.rs"]
mod waiting_node_starvation;

// A loop node waiting for a slot at lap 2 or later starts once one frees (CORE-661).
#[path = "waiting_loop_lap.rs"]
mod waiting_loop_lap;

// An item of a collection waits for its own slot, and takes one (CORE-675).
#[path = "waiting_collection_item.rs"]
mod waiting_collection_item;

// A node waiting for a slot in a stopped Run starts on Resume or Reopen (CORE-685).
#[path = "waiting_node_resume.rs"]
mod waiting_node_resume;

// A loop node whose launch failed at lap 2 or later starts at that lap (CORE-684).
#[path = "launch_failed_loop_lap.rs"]
mod launch_failed_loop_lap;

// A `waiting` node refuses an agent's completion, is marked done (CORE-527).
#[path = "waiting_node_completion.rs"]
mod waiting_node_completion;

/// `autotests = false` means a new file in `tests/` is compiled only if it is
/// declared above — otherwise it silently never runs, and nothing fails. Catch
/// that here: every `tests/*.rs` must appear in this file's `#[path]` list.
#[test]
fn every_test_file_is_declared_in_it_rs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let manifest = std::fs::read_to_string(dir.join("it.rs")).expect("read tests/it.rs");

    let mut undeclared: Vec<String> = std::fs::read_dir(&dir)
        .expect("read tests/")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".rs") && name != "it.rs")
        .filter(|name| !manifest.contains(&format!("#[path = \"{name}\"]")))
        .collect();
    undeclared.sort();

    assert!(
        undeclared.is_empty(),
        "these test files are not declared in tests/it.rs, so they never run: {undeclared:?}"
    );
}
