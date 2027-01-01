//! The pure rules of a Run. Nothing here does I/O.
//!
//! - [`event`]: what the event log records.
//! - [`state`] and [`projection`]: the Run as the fold of its events.
//! - The graph a Run walks: [`graph_resolver`], [`loop_region`],
//!   [`edge_router`], [`switch_router`], [`condition`], [`variable_resolver`],
//!   [`input_resolution`], [`input_absence`], [`blackboard`], [`on_demand`] (ADR-0086).
//! - What a Retry replays, [`retry_target`], and resets in a loop: [`lap_reset`]
//!   (its lap and the later ones, or its item alone), [`loop_relap`] (the next
//!   lap of a loop after the retried node).
//! - What a Run allows: [`transition_guard`], [`admission`] (the session cap),
//!   [`completion_refusal`], [`retry_verdict`], [`restart_verdict`],
//!   [`reap_policy`], [`auto_fail`], [`asked_end`] (the end a node asks for its
//!   Run), [`child_awaiting`],
//!   [`children_wait_retry`] (`pdo run wait` riding out a lost daemon).
//! - [`run_stall`]: whether a Run is `running` with nothing left to move, and
//!   [`stall_cause`]: what it waits for then.
//! - [`cut_creation`]: a creation the stop of the daemon cut before its first node.
//! - [`build_cache`]: the Cache de build and what its purge reports.
//! - [`review_comment`]: the review comments a Run folds.
//! - [`run_summary`]: the Résumé de Run the lists read (ADR-0084),
//!   [`run_list_query`] and [`run_search`]: what `GET /runs` is asked (the
//!   section, the filter, the fuzzy search, the page), and
//!   [`run_root`]: the Run at the top of a chain of parents.
//! - [`harness_dialog`]: a node blocked on its harness's dialog (CORE-400).
//! - A provided Runner's loss and return: [`runner_loss`] (what the journal
//!   says of it) and [`declared_session`] (what becomes of a session it
//!   declares alive when its link opens again, CORE-502); [`departure`]:
//!   whether a Run left the Runner one of its nodes ran on.
//! - [`live_session`]: a node's facts for the gestures that speak to its agent.
//! - [`secret_request`]: what an agent is told of the secret it requested.
//! - [`recovery`]: how a dead node is taken up again, and what its agent is
//!   told; [`refused_work`]: why PDO refused the work it completed;
//!   [`last_session`]: the session it had, whatever launch was given up since.
//! - [`merge_state`]: where the État de fusion of a Run is read;
//!   [`retained_work`]: whether archiving a Run loses nothing.
//! - [`presence`]: who has a Run open in a browser (API 0.12).
//! - [`run_projects`]: the Projet of each Run, in memory (API 0.36).
//! - [`run_worktrees`]: the repository of each Run and whether it is
//!   archived, in memory (API 0.38).
//! - [`provenance`]: where a Run an extension created comes from.
//! - What a Run costs: [`prices`] (the price table's tiers) and [`run_cost`]
//!   (the contributions and a transcript's usage).
//! - The disk of the Runs: [`disk_health`] (the *Santé du disque*'s levels and
//!   thresholds) and [`build_cache`] (what a *Cache de build* is).

pub mod admission;
pub mod asked_end;
pub mod attempt;
pub mod auto_fail;
pub mod blackboard;
pub mod build_cache;
pub mod child_awaiting;
pub mod children_wait_retry;
pub mod completion_refusal;
pub mod condition;
pub mod cut_creation;
pub mod declared_session;
pub mod declared_wait;
pub mod delivery_names;
pub mod departure;
pub mod disk_health;
pub mod edge_router;
pub mod event;
pub mod graph_resolver;
pub mod harness_dialog;
pub mod input_absence;
pub mod input_resolution;
pub mod lap_reset;
pub mod last_session;
pub mod live_session;
pub mod loop_region;
pub mod loop_relap;
pub mod merge_action;
pub mod merge_state;
pub mod on_demand;
pub mod placeholder_name;
pub mod presence;
pub mod prices;
pub mod projection;
pub mod provenance;
pub mod reap_policy;
pub mod recovery;
pub mod refused_work;
pub mod restart_verdict;
pub mod retained_work;
pub mod retry_target;
pub mod retry_verdict;
pub mod review_comment;
pub mod run_activity;
pub mod run_branches;
pub mod run_cost;
pub mod run_list_query;
pub mod run_names;
pub mod run_projects;
pub mod run_refs;
pub mod run_root;
pub mod run_search;
pub mod run_stall;
pub mod run_summary;
pub mod run_worktrees;
pub mod runner_loss;
pub mod scheduler;
pub mod secret_request;
pub mod session_run;
pub mod set_aside;
pub mod stall_cause;
pub mod state;
pub mod stream_liveness;
pub mod switch_router;
pub mod transition_guard;
pub mod variable_resolver;
