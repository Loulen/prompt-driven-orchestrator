//! The extension API of PDO, version 0.x (ADR-0081).
//!
//! An [`Extension`] is registered when the daemon starts (`pdo::serve(config,
//! extensions)`) and plugs into the core's generic hooks: identify the [`Actor`]
//! of a request (and refuse one nobody identified, [`Admission`]), show an
//! Actor's name ([`ActorDisplay`]), authorize or refuse an [`Operation`], check
//! the data a creation carries for it ([`ExtensionData`]) and stamp
//! [`Attributes`] on a new entity, observe events, contribute routes and UI, answer a command line
//! (`pdo ext <id> <args…>`), bring skills into the Banque de skills, contribute
//! to the launch of every agent session (environment variables, a preamble)
//! and to the network git operations the daemon runs for an Actor ([`GitEnv`]),
//! and to a Trigger's guard, told when it ends ([`GuardEnd`]),
//! observe who starts a session, takes control of its terminal and when it
//! ends ([`SessionEvent`]), suspend a Trigger, see a Run as people do: who
//! has it open ([`Presence`]), what it cost ([`RunCost`]) and how it and its
//! Nodes are named ([`RunNames`]), read the history of the Runs (the Runs of
//! a period, [`HistoricRun`], their events, [`RunEvent`], and their Messages
//! de pilotage, [`NodeSteering`]), and have the core
//! hold agents without a Pipeline of a person ([`HostedSession`]), answer a Node
//! that waits for a person on behalf of an Actor ([`NodeWrite`]) and lead a
//! person to a Node ([`node_link`]), and offer Destinations de bug report
//! that receive the reports people send there ([`BugReportDestination`]),
//! and provide the Runners a Run executes on outside the daemon
//! ([`RunnerProvider`]).
//!
//! An extension runs its **own** mutations through the same mechanisms, by the
//! [`Host`] its [`ExtensionContext`] carries: its entities are a
//! [`ResourceKind::Extension`], their Operations are refusable by every
//! extension, its events reach `/ws` and the other extensions, and the other
//! extensions stamp their attributes on its entities.
//!
//! An [`Operation`] carries the Projets it is in (empty: in none), which the
//! core fills for its own and an extension for its own; the [`Manifest`]
//! declares the Ressources an extension owns, and the core exposes the whole
//! catalogue ([`Host::catalogue`], `GET /resources`).
//!
//! The reads the core guards are Operations too ([`Verb::Read`]): listing and
//! reading the Runs (a refused Run is absent from the lists and from `/ws`,
//! `403` for its detail), the Projets, browsing the disk. The UI asks
//! whether an Operation would be allowed, without running it (`POST
//! /authorize`), to hide what would be refused.
//!
//! **Every hook has a neutral default.** An extension overrides only what it does;
//! with no extension installed, the caller is the local operator, everything is
//! allowed, and PDO behaves exactly as before.
//!
//! This crate depends on nothing in the core. It re-exports [`axum`] and
//! [`serde_json`], which are part of the contract: an extension's routes are an
//! axum [`Router`](axum::Router), and the events it observes are the JSON the
//! daemon already broadcasts on `/ws`, never an internal Rust enum.

mod actor;
mod admission;
mod assignment_refusal;
mod assignment_request;
mod authorization;
mod bug_report;
mod call;
mod catalogue;
pub mod channel;
mod cli;
mod context;
mod contract;
mod display;
mod drain;
mod entity;
mod event;
mod extension;
mod extension_event;
mod git_address;
mod git_operation;
mod harness_versions;
mod host;
mod hosted;
mod hosted_aside;
mod hosted_event;
mod hosted_open;
mod intern;
mod launch;
mod manifest;
mod merge_state;
mod neutral_host;
mod node_write;
mod operation;
mod pipeline_harnesses;
mod pipeline_node;
mod public_url;
mod reference_repos;
mod run_creation;
mod run_history;
mod run_private_dir;
mod run_view;
mod runner;
mod runner_capacity;
mod runner_link;
mod runner_mode_args;
mod sandbox_floor;
mod session;
mod session_cap;
mod set_aside;
mod skill;
mod ui;
mod unfit_runner;
mod wait_reason;

pub use actor::Actor;
pub use admission::{Admission, RequestParts, UNAUTHENTICATED};
pub use assignment_refusal::AssignmentRefusal;
pub use assignment_request::AssignmentRequest;
pub use authorization::{Authorization, Denied, GENERIC_REFUSAL, OPERATION_REFUSED};
pub use bug_report::{BugReport, BugReportDestination, BugReportFields, BugReportSent, Screenshot};
pub use call::{
    CallRefused, ExtensionCall, ExtensionCalling, CALL_EXTENSION_ABSENT, CALL_FAILED,
    CALL_UNAVAILABLE, CALL_UNKNOWN,
};
pub use catalogue::{catalogue, core_resources, Resource, ResourceDeclaration};
pub use cli::{CliInvocation, CliOutput, CliSpec, EXIT_NO_CLI};
pub use context::ExtensionContext;
pub use contract::{
    accepts_contract, check_contract, ContractRefusal, ContractVersion, OldSide,
    UnreadableContract, CONTRACT_MAJOR, CONTRACT_MINOR, CONTRACT_VERSION, OLDEST_ACCEPTED_MAJOR,
};
pub use display::ActorDisplay;
pub use drain::{
    DrainCause, DrainRefusal, DrainReport, DrainRequest, DrainingRunner, NodeRelaunch,
    NodeRelaunching, RelaunchMechanism, RunnerDrain, DRAIN_TURN_DELAY, RELAUNCH_NOT_FOUND,
    RELAUNCH_NOT_INTERRUPTED, RELAUNCH_REFUSED,
};
pub use entity::{Attributes, EntityRef};
pub use event::{OperationApplied, OPERATION_APPLIED};
pub use extension::Extension;
pub use extension_event::{ExtensionEvent, EXTENSION_EVENT};
pub use git_address::GitAddress;
pub use git_operation::{GitEnv, GitOperation, GitOperationKind, GuardEnd, GuardOutcome, GuardRun};
pub use harness_versions::{HarnessVersions, HarnessVersionsRead};
pub use host::Host;
pub use hosted::{
    EndReason, HostedConfig, HostedGesture, HostedKind, HostedRefusal, HostedSession, HostedState,
    LiveArtifact, DEFAULT_TERMINAL_ZOOM, MAX_TERMINAL_ZOOM, MIN_TERMINAL_ZOOM,
};
pub use hosted_aside::{HostedAsidePhase, HostedSetAside};
pub use hosted_event::{
    HostedLiveArtifactsChanged, HostedSessionChanged, HostedSessionForgotten,
    HOSTED_LIVE_ARTIFACTS_CHANGED, HOSTED_SESSION_CHANGED, HOSTED_SESSION_FORGOTTEN,
};
pub use hosted_open::{HostedFolder, OpenSession, SessionOrigin};
pub use launch::{NodeEnv, NodeKind, NodeLaunch, TriggerProvenance, TriggerRef};
pub use manifest::Manifest;
pub use merge_state::{
    RepoMergeState, RepoMergeStatus, RunMergeState, RunMergeStateRead, RunMergeStatus,
};
pub use neutral_host::NeutralHost;
pub use node_write::{
    node_link, run_link, NodeNotWritten, NodeWrite, NodeWriting, NodeWritten, NODE_NOT_WAITING,
    NODE_NOT_WAITING_MESSAGE, NODE_WRITE_FAILED, NODE_WRITE_INVALID, NODE_WRITE_MAX_BYTES,
    NODE_WRITE_REFUSED, NODE_WRITE_UNAVAILABLE,
};
pub use operation::{Operation, Place, ResourceKind, Verb};
pub use pipeline_harnesses::{
    HarnessesQuery, HarnessesUnread, PipelineHarnesses, PipelineHarnessesRead, RunAgentChoice,
};
pub use pipeline_node::{NodeModel, PipelineNode};
pub use public_url::{PublicUrlRead, DEFAULT_PUBLIC_URL};
pub use reference_repos::ReferenceRepos;
pub use run_creation::{ExtensionData, NewRun, Provenance, RunCreation, RunNotCreated, RunRepo};
pub use run_history::{
    HistoricRun, HistoryRead, HistoryUnread, NodeSteering, RunEvent, RunEventsRead, RunPeriod,
    RunSteeringRead, RunsRead,
};
pub use run_private_dir::{RunnerPrivateDirs, RUN_PRIVATE_DIR, RUN_SECRETS_DIR};
pub use run_view::{
    Presence, RunCost, RunCostRead, RunDepthCost, RunNames, RunTreeCost, RunWorktree,
    PRESENCE_ARRIVED, PRESENCE_LEFT,
};
pub use runner::{Assignment, RunnerId, RunnerProvider};
pub use runner_capacity::{RunnerCapacity, RunnerCapacityLine, RunnerCapacityTone};
pub use runner_link::{FrameLink, FrameSink, LinkDown, RunnerFrame};
pub use runner_mode_args::RunnerModeArgs;
pub use sandbox_floor::SandboxFloor;
pub use session::{
    SessionChange, SessionEvent, SessionKind, SessionLaunch, SessionRef, SESSION_ENDED,
    SESSION_STARTED, SESSION_TAKEN_OVER,
};
pub use session_cap::SessionCapRead;
pub use set_aside::{
    SetAsideRefusal, SetAsideRequest, SettingAside, SET_ASIDE_ALREADY, SET_ASIDE_CANNOT_RESUME,
    SET_ASIDE_EMBEDDED, SET_ASIDE_FAILED, SET_ASIDE_MAX_TURN_DELAY, SET_ASIDE_NODE_WORKING,
    SET_ASIDE_NOT_LIVE, SET_ASIDE_NO_CONVERSATION, SET_ASIDE_RUN_NOT_FOUND, SET_ASIDE_SANDBOXED,
    SET_ASIDE_TURN_NOT_ENDED,
};
pub use skill::{ExtensionSkill, SkillFile};
pub use ui::{
    CommandOperation, CompletionRender, ContextKey, HostedLocation, PageCounter, Slot, UiCommand,
    UiContribution, UiContributions, UiElement, UiElementKind, UiLocation, UiSlot, When, UI_MODULE,
    UI_MODULE_MAJOR,
};
pub use unfit_runner::UnfitRunner;
pub use wait_reason::WaitReason;

pub use axum;
pub use serde_json;

/// The version of this API an extension was compiled against.
pub const API_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The oldest version of this API that [`API_VERSION`] still honours: an
/// extension requiring any version from this one up to [`API_VERSION`] runs.
/// In 0.x a minor may break; this is where the API says which ones did not
/// (0.2 only added to 0.1, ADR-0081 amendment #29; 0.3 broke only compilation,
/// amendment #34; 0.4 only added to 0.3, amendment #32; 0.8 only added
/// fields, methods, hooks, types, the verb `read` and the `topbar/account`
/// location, amendments CORE-3, CORE-4, CORE-5 and CORE-2; 0.9 only added the
/// extension data of a creation, its hooks, `Host::create_run` and the
/// `stats/tab` and `settings/page` locations, amendments CORE-29 and CORE-30;
/// 0.10 only added the probed opening of the WebSockets, amendment CORE-32;
/// 0.11 only added `Host::project_name` and `Host::triggers_changed`; 0.12
/// only added the Presences, `Host::presences`, `Host::run_cost` and the
/// `run/item/people` location; 0.13 only added the launch hooks of every
/// session, `session_env` and `session_preamble`, and the session events; 0.16
/// only added `NewRun::project_id`, the Projet a Run is launched in; 0.17 only
/// added the primitives of the shared module `@pdo/extension-ui`, ADR-0091;
/// 0.18 only added the `palette` location, the Sources de recherche and the
/// Operation a command makes; 0.19 only added the Sessions hébergées: the
/// Host's `open_session`, `hosted_session`, `hosted_sessions`,
/// `terminate_session`, `relaunch_session`, `configure_session`,
/// `type_in_session`, `forget_session`, `zoom_session`, `live_artifacts` and
/// `live_artifact`, `SessionKind::Hosted`, the extension and key of a
/// `SessionRef`, the `hosted_session_changed`, `hosted_session_forgotten`
/// and `hosted_live_artifacts_changed` events, the `session/detail` location
/// and the counter of a page's icon, `UiContribution::counter`; 0.20 only
/// added, on the wire, the rank of a `palette` contribution,
/// `UiContribution::rank`, and the counter of a global Action of `palette`;
/// 0.30 only added `SessionKind::SupportAgent`; 0.34 only added
/// `SessionLaunch::working_dir`; 0.35 only added
/// `HostedRefusal::denied`; 0.36 only added
/// `Host::run_project`; 0.37 only added `Host::run_names` and `RunNames`;
/// 0.38 only added `Host::run_worktree` and `RunWorktree`; 0.40 only added
/// `Host::public_url`, `PublicUrlRead` and `DEFAULT_PUBLIC_URL`, and,
/// on the wire, `UiContribution::hidden_by_default`; 0.41 only added the
/// Runners an extension provides: `Extension::runner_provider`,
/// `Extension::runner_transport`, `Host::runner_lost` and the types of
/// the [`RunnerProvider`] seam; 0.46 only added the waiting and the refusal of
/// an Affectation: `Assignment::Wait`, `Assignment::Refused`,
/// `AssignmentRefusal`, `AssignmentRequest::waiting`,
/// `AssignmentRequest::harness` and `Host::runner_place_freed`, which break
/// only a provider matching `Assignment` exhaustively; 0.47 only added
/// `GitEnv::hint` and `AssignmentRequest::harnesses`; 0.48 only made
/// `Host::run_names` name an archived Run too, `None` only for a Run unknown
/// or forgotten; 0.49 only added `ReferenceRepos` and
/// `RunnerModeArgs::reference_repos`; 0.50 only added the `preparing` status
/// of a Run, on the wire; 0.51 only added `AssignmentRequest::harness_nodes`,
/// `PipelineNode`, `Host::pipeline_harnesses` and the types of its query and
/// answer; 0.53 only added `NodeModel`, `AssignmentRequest::node_models` and
/// `PipelineHarnesses::node_models`; since 0.53, unversioned yet, the Mise
/// de côté of a Run, ADR-0133, only added `Host::set_aside_run`, `SetAsideRequest`, `SetAsideRefusal`,
/// `SettingAside`, its refusal codes and `AssignmentRequest::previous_runner`;
/// the Drain of a Runner, ADR-0133, only added `Host::drain_runner`,
/// `Host::relaunch_node`, `RunnerProvider::runner_draining`,
/// `RunnerProvider::runner_drained`, `RunnerModeArgs::inherited_sessions_stopped`
/// and the types of the `drain` module; the read of the session cap only
/// added `Host::session_cap` and `SessionCapRead`; the Capacité of the Runners only added
/// `RunnerProvider::capacity`, `Host::runner_capacity_changed` and the types of its module;
/// why a Run waits only added `RunnerProvider::wait_reason` and `WaitReason`;
/// the Garde de pilotage of a Session hébergée only added
/// `OpenSession::pilot_guard`, `OpenSession::guarded_by` and
/// `HostedSession::pilot_guard`; the versions of the harnesses only added
/// `Host::harness_versions`, `HarnessVersions` and `HarnessVersionsRead`; the
/// Plancher imposé of the Sandbox only added `Host::impose_sandbox`,
/// `SandboxFloor` and `AssignmentRequest::embedded_excluded`; the refusal of
/// a sandboxed Run only added `AssignmentRefusal::sandboxed_too`; the
/// Dossier privé of a Run only added `RUN_PRIVATE_DIR`,
/// `Extension::runner_private_dirs` and `RunnerPrivateDirs`; the Secrets
/// confiés only added `RUN_SECRETS_DIR` and the provided methods
/// `RunnerPrivateDirs::put_secret`, `secret_names` and `remove_secrets`; a
/// Runner that gives no Sandbox only added `RunnerProvider::no_sandbox` and
/// `embedded_takes_runs`; the button of a wait's reason only added `WaitReason::link_label`;
/// a Run without a repository on a provided Runner only added
/// `AssignmentRequest::without_repository`, `AssignmentRequest::unfit` and
/// `UnfitRunner`; the sessions executed by a Run only added
/// `HostedFolder::RepositoryCopy`, `HostedFolder::Empty`,
/// `Host::hosted_path_refused`, `HostedSession::waiting`, `question_hooks` and
/// `run_id`, and `AssignmentRequest::session`; a session set aside only added
/// `HostedSession::set_aside`, `HostedSetAside`, `HostedAsidePhase` and
/// `Host::resume_session`; the support agent executed by a Run only added
/// `AssignmentRequest::holds_no_place`, `RunnerProvider::would_assign` and
/// `AssignmentRefusal::HARNESS_NOT_CARRIED`).
pub const OLDEST_COMPATIBLE_API_VERSION: &str = "0.1.0";
