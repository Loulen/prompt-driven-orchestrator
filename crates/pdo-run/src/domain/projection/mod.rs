//! Run state as an event-sourced projection.
//!
//! A Run's canonical state lives in its append-only event log; [`project`] folds
//! that log into a [`RunState`]. The fold is a thin dispatch loop that routes
//! each event, by concern, to exactly one per-concern sub-applier (`apply_run_event`,
//! `apply_node_event`, `apply_switch_event`, `apply_loop_event`,
//! `apply_foreach_event`, `apply_merge_event`, `apply_pipeline_event`,
//! `apply_command_event`), then runs a single [`finalize`] reconciliation pass.
//! The dispatch `match` is exhaustive over every [`EventKind`] with no wildcard,
//! so adding a variant fails to compile until it is routed (#238).
//!
//! `project` is pure and MUST NOT panic: besides every read, it also runs inside
//! `append_event` (before the transition guard) to compute the current state fed
//! to that guard, so a panic here would break event appends — hence each
//! applier's inner match ends in a silent `_ => {}` rather than `unreachable!()`.

mod command;
mod finalize;
mod merge;
mod node_completion;
mod node_events;
mod node_incident;
mod node_start;
mod reasons;
mod regions;
mod routes;
mod run_events;
mod run_started;
mod sandbox;
mod secret_requests;
mod set_aside;
mod support;

pub use finalize::is_stalled;
pub use reasons::{interrupt_payload, park_payload, parse_reason_code};
pub use routes::{
    collect_cycle_extensions, collect_region_routes, settled_last_first, RegionRoute,
};

pub use secret_requests::{SOURCE_SECRET_GIVEN, SOURCE_SECRET_REFUSED};

use command::apply_command_event;
use finalize::finalize;
use merge::{apply_merge_event, apply_pipeline_event};
use node_events::apply_node_event;
use regions::{apply_collection_event, apply_foreach_event, apply_loop_event, apply_switch_event};
use run_events::apply_run_event;

use crate::domain::declared_wait::DeclaredWaitLedger;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::RunState;

/// The Secrets confiés of a Run go when it ends.
fn erase_with_run(state: &mut RunState, event: &Event) {
    if state.status.is_terminal() {
        state.secrets.erase(event);
    }
}

pub fn project(events: &[Event]) -> Option<RunState> {
    let mut fold = Fold::over(events)?;
    for event in events {
        fold.apply(event);
    }
    fold.sealed(events)
}

/// The state of the Run after each of `lengths`, a number of events of its log in
/// ascending order, handed to `visit` one at a time: what [`project`] says of each
/// of these beginnings, for one single fold. Not called for a beginning that says
/// nothing yet.
pub fn project_along(
    events: &[Event],
    lengths: impl IntoIterator<Item = usize>,
    mut visit: impl FnMut(usize, &RunState),
) {
    let Some(mut fold) = Fold::over(events) else {
        return;
    };
    let mut done = 0;
    for length in lengths {
        while done < length.min(events.len()) {
            fold.apply(&events[done]);
            done += 1;
        }
        if let Some(state) = fold.clone().sealed(&events[..done]) {
            visit(length, &state);
        }
    }
}

/// A Run's log being folded, event after event.
#[derive(Clone)]
struct Fold {
    state: RunState,
    waits: DeclaredWaitLedger,
}

impl Fold {
    fn over(events: &[Event]) -> Option<Self> {
        let run_id = events.first()?.run_id.clone();
        Some(Self {
            state: RunState::new(run_id, String::new()),
            waits: DeclaredWaitLedger::default(),
        })
    }

    fn apply(&mut self, event: &Event) {
        let Self { state, waits } = self;
        waits.observe(event);
        match event.kind {
            EventKind::RunStarted
            | EventKind::RunCompleted
            | EventKind::RunFailed
            | EventKind::RunSkipped
            | EventKind::RunHalted
            | EventKind::RunPaused
            | EventKind::RunResumed
            | EventKind::RunRenamed
            | EventKind::RunReposEdited
            | EventKind::RunAssigned
            | EventKind::RunWaitingForRunner
            | EventKind::RunPreparing
            | EventKind::RunArchived
            | EventKind::RunArchiveIncomplete
            | EventKind::RunTeardownDone
            | EventKind::RunInterrupted
            | EventKind::SandboxPrepStarted
            | EventKind::SandboxPrepReady => {
                apply_run_event(state, event);
                if event.kind == EventKind::RunArchived {
                    waits.close_all(&event.ts);
                }
                set_aside::end_with_run(state);
                erase_with_run(state, event);
            }
            EventKind::RunSecretGiven => {
                state.secrets.give(event);
                erase_with_run(state, event);
            }
            EventKind::RunSetAside
            | EventKind::RunResumeAsked
            | EventKind::RunResumeWaits
            | EventKind::RunResuming
            | EventKind::RunResumeRefused
            | EventKind::RunResumeDone
            | EventKind::NodeRelaunchAsked => {
                set_aside::apply(state, event);
                secret_requests::follow_resume(state, event);
            }

            EventKind::NodeWaiting
            | EventKind::NodeStarted
            | EventKind::NodeCompletionReleased
            | EventKind::NodeResumed
            | EventKind::NodeCompleted
            | EventKind::NodeAutoCompleted
            | EventKind::NodeAwaitingUser
            | EventKind::NodeFailed
            | EventKind::NodeInterrupted
            | EventKind::NodeDelivered
            | EventKind::NodeStopped
            | EventKind::NodeStale
            | EventKind::NodeInvalidated
            | EventKind::FrontmatterRetryPending => {
                apply_node_event(state, event);
                secret_requests::follow_node(state, event);
                set_aside::settle(state, event);
            }

            EventKind::MergeConflictDetected
            | EventKind::MergeResolvedInNodeFavour
            | EventKind::MergeResolverStarted
            | EventKind::MergeResolverCompleted
            | EventKind::MergeResolverFailed => apply_merge_event(state, event),

            EventKind::SwitchRouted => apply_switch_event(state, event),

            EventKind::LoopIterStarted
            | EventKind::LoopBreakReceived
            | EventKind::LoopMaxReached
            | EventKind::LoopDone => apply_loop_event(state, event),

            EventKind::ForEachStarted
            | EventKind::ForEachEmpty
            | EventKind::ForEachBreakReceived
            | EventKind::ForEachDone => apply_foreach_event(state, event),
            EventKind::CollectionStarted
            | EventKind::CollectionEmpty
            | EventKind::CollectionDone => apply_collection_event(state, event),

            EventKind::PipelineLint | EventKind::PipelineModified => {
                apply_pipeline_event(state, event)
            }

            // Informational only: the node stays Running, no node/run state touched.
            EventKind::NodeBlockedOnLimit | EventKind::NodeAutoCompleteObserved => {}

            // The audit of a node's terminal (who took the hand, who spoke):
            // a trace, never a transition.
            EventKind::NodeTakenOver | EventKind::NodeTyped => {}

            // Informational only (manager on demand): the manager's existence is
            // an observed tmux fact, never projected — see the variants' docs.
            EventKind::ManagerStarted | EventKind::ManagerStopped => {}

            // #750: review comments are additive metadata — folded whatever the
            // Run's status (review is a post-mortem gesture), never a transition.
            EventKind::ReviewCommentSent
            | EventKind::ReviewCommentReplied
            | EventKind::ReviewCommentResolved
            | EventKind::ReviewCommentReopened
            | EventKind::ReviewCommentDelivery => {
                crate::domain::review_comment::fold(&mut state.review_comments, event)
            }

            EventKind::CommandIssued => apply_command_event(state, event),
        }
    }

    /// The state once every event was applied. `None` for a log that opens no Run.
    fn sealed(self, events: &[Event]) -> Option<RunState> {
        let Self { mut state, waits } = self;
        // #328: a log with no RunStarted is an invalid fragment (e.g. a late event
        // appended after a forget) — never surface it as a phantom Running run.
        state.started_at.as_ref()?;

        // Each iteration carries its declared waits — the closed ones Stats ›
        // Performance subtracts, and the one still open — so the node panel
        // derives the Active duration by the same rule.
        for node in state.nodes.values_mut() {
            for iteration in &mut node.iterations {
                iteration.waited_ms = waits.waited_ms(&node.node_id, iteration.iter).round() as i64;
                iteration.open_wait_since = waits
                    .open_since(&node.node_id, iteration.iter)
                    .map(str::to_string);
            }
        }

        finalize(&mut state, events);

        Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::*;
    use pretty_assertions::assert_eq;

    fn make_event(kind: EventKind, node_id: Option<&str>, iter: Option<i64>) -> Event {
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind,
            node_id: node_id.map(String::from),
            iter,
            payload: None,
        }
    }

    fn make_event_with_payload(
        kind: EventKind,
        node_id: Option<&str>,
        payload: serde_json::Value,
    ) -> Event {
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind,
            node_id: node_id.map(String::from),
            iter: None,
            payload: Some(payload),
        }
    }

    /// #426: a pre-rename `copy`/`pure` in a persisted `RunStarted` degrades to
    /// `Off` — the host path. The degradation is DELIBERATE (no alias, ADR-0031 §1)
    /// but it goes toward LESS isolation, so `apply_run_event` logs it. This test
    /// pins the choice so nobody "fixes" it into an alias by accident.
    ///
    /// #432 makes it load-bearing in a NEW way: `parse` would now happily read `copy` as
    /// a profile name, so without the explicit legacy-token arm a Run that predates the
    /// rename would `RunFailed` at its next boot recovery instead of running on the host.
    #[test]
    fn run_started_with_a_pre_rename_sandbox_token_projects_off() {
        for token in ["copy", "pure"] {
            let events = vec![make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p", "sandbox": token }),
            )];
            let state = project(&events).unwrap();
            assert_eq!(state.sandbox, SandboxMode::Off, "token {token}");
            assert_eq!(state.sandbox_prep, None);
            assert_eq!(state.sandbox_entries, None);
        }
    }

    /// The `Option` on `sandbox_entries` is load-bearing: `Some(vec![])` is a legitimate
    /// resolution — it IS `minimal` — while `None` means "no key, a pre-profiles
    /// payload". Confusing the two would send `minimal` Runs down the re-resolve arm.
    /// The values the launch gave the variables are what the Run received:
    /// the Run's inspector shows them, not the pipeline's defaults.
    #[test]
    fn run_started_projects_the_variables_the_run_received() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "variables": { "max_rounds": 5, "label": "nightly", "strict": true },
            }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.variables["max_rounds"], serde_json::json!(5));
        assert_eq!(state.variables["label"], serde_json::json!("nightly"));
        assert_eq!(state.variables["strict"], serde_json::json!(true));
        let none = project(&[make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p" }),
        )])
        .unwrap();
        assert!(none.variables.is_empty());
        assert!(serde_json::to_value(&none)
            .unwrap()
            .get("variables")
            .is_none());
    }

    #[test]
    fn an_empty_frozen_list_projects_as_some_not_none() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "sandbox": "minimal",
                "sandbox_entries": [],
            }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox, SandboxMode::Profile("minimal".into()));
        assert_eq!(state.sandbox_entries, Some(Vec::new()));
        assert_eq!(state.sandbox_raw_errors.entries, None);
    }

    #[test]
    fn a_frozen_list_projects_verbatim() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "sandbox": "full-no-mcp",
                "sandbox_entries": [".claude/skills", ".gitconfig"],
            }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox, SandboxMode::Profile("full-no-mcp".into()));
        assert_eq!(
            state.sandbox_entries,
            Some(vec![".claude/skills".to_string(), ".gitconfig".to_string()])
        );
    }

    /// A legacy payload: `sandbox` present, no `sandbox_entries`. The prep's decision
    /// table then re-resolves a virtual default and fails a user profile — but the
    /// PROJECTION must simply report the absence, never invent a list.
    #[test]
    fn a_legacy_sandbox_payload_projects_no_frozen_list() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "sandbox": "full" }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox, SandboxMode::Profile("full".into()));
        assert_eq!(state.sandbox_entries, None);
        assert_eq!(state.sandbox_raw_errors.entries, None);
    }

    /// ADR-0064: the mechanical parent provenance is projected when the payload
    /// carries it, and stays `None` on every historical payload (a root run).
    #[test]
    fn parent_provenance_projects_from_run_started_and_defaults_to_root() {
        let with_parent = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "parent_run_id": "run-parent",
                "parent_node_id": "worker",
            }),
        )];
        let state = project(&with_parent).unwrap();
        assert_eq!(state.parent_run_id.as_deref(), Some("run-parent"));
        assert_eq!(state.parent_node_id.as_deref(), Some("worker"));

        let legacy = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p" }),
        )];
        let state = project(&legacy).unwrap();
        assert_eq!(state.parent_run_id, None);
        assert_eq!(state.parent_node_id, None);
    }

    /// A present-but-unreadable list keeps its RAW value, so the prep can name it in the
    /// failure reason. Silently re-resolving would change what the already-spawned nodes
    /// saw — the one thing the freeze exists to prevent.
    #[test]
    fn an_unreadable_frozen_list_is_kept_raw_for_the_failure_reason() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "sandbox": "full",
                "sandbox_entries": 42,
            }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox_entries, None);
        assert_eq!(state.sandbox_raw_errors.entries.as_deref(), Some("42"));
    }

    /// `sandbox_entries` is INTERNAL to the projection when it is unreadable: the wire
    /// view of a Run must not grow a field nothing consumes.
    #[test]
    fn the_raw_error_is_never_serialised() {
        let mut state = RunState::new("r1".into(), "p".into());
        state.sandbox_raw_errors.entries = Some("42".into());
        let value = serde_json::to_value(&state).unwrap();
        assert!(value.get("sandbox_raw_errors").is_none());
        // …and an absent list is skipped entirely (back-compat of the `off` shape).
        assert!(value.get("sandbox_entries").is_none());
    }

    #[test]
    fn a_frozen_env_projects_verbatim() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "sandbox": "chrome",
                "sandbox_entries": [".claude/skills"],
                "sandbox_env": { "PUPPETEER_EXECUTABLE_PATH": "/usr/bin/chromium", "FOO": "bar" },
            }),
        )];
        let state = project(&events).unwrap();
        let env = state.sandbox_env.expect("the frozen env must project");
        assert_eq!(env.get("FOO").map(String::as_str), Some("bar"));
        assert_eq!(
            env.get("PUPPETEER_EXECUTABLE_PATH").map(String::as_str),
            Some("/usr/bin/chromium")
        );
        assert_eq!(state.sandbox_raw_errors.env, None);
    }

    /// The asymmetry with `sandbox_entries`, pinned: an absent `sandbox_env` is NOT a
    /// legacy arm to re-resolve. A pre-#468 daemon could pose no profile env at all, so
    /// absence and emptiness describe the same container — and the prep must treat both as
    /// "no env" rather than reading the live profile, which would violate the freeze by
    /// ADDING variables to a Run in flight.
    #[test]
    fn an_absent_frozen_env_projects_none_and_means_empty() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "sandbox": "full",
                "sandbox_entries": [".claude/skills"],
            }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox_env, None);
        assert_eq!(state.sandbox_raw_errors.env, None);
    }

    /// A present-but-unreadable env keeps its RAW value so the prep can fail loud. The
    /// alternative — degrading to "no env" — would silently start the container without the
    /// `PUPPETEER_EXECUTABLE_PATH` its MCP servers need, and look like a plugin bug.
    #[test]
    fn an_unreadable_frozen_env_is_kept_raw_for_the_failure_reason() {
        for bad in [
            serde_json::json!(42),
            serde_json::json!([1, 2]),
            serde_json::json!({ "FOO": 3 }),
        ] {
            let events = vec![make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "p",
                    "sandbox": "full",
                    "sandbox_entries": [],
                    "sandbox_env": bad,
                }),
            )];
            let state = project(&events).unwrap();
            assert_eq!(state.sandbox_env, None, "{bad} must not project a map");
            assert!(
                state.sandbox_raw_errors.env.is_some(),
                "{bad} must be kept raw for the failure reason"
            );
        }
    }

    /// The raw-error twin is internal, and an absent env is skipped on the wire — a
    /// historical Run's JSON is byte-identical to before #468.
    #[test]
    fn the_env_raw_error_is_never_serialised() {
        let mut state = RunState::new("r1".into(), "p".into());
        state.sandbox_raw_errors.env = Some("42".into());
        let value = serde_json::to_value(&state).unwrap();
        assert!(value.get("sandbox_raw_errors").is_none());
        assert!(value.get("sandbox_env").is_none());
    }

    #[test]
    fn a_frozen_image_source_projects_verbatim() {
        for (payload, expected) in [
            (
                serde_json::json!({ "kind": "registry", "ref": "ghcr.io/acme/agent:1.4" }),
                pdo_sandbox::domain::image::ProfileImage::Registry {
                    image_ref: "ghcr.io/acme/agent:1.4".to_string(),
                },
            ),
            (
                serde_json::json!({ "kind": "dockerfile", "path": "/repo/Dockerfile.chrome-dev" }),
                pdo_sandbox::domain::image::ProfileImage::Dockerfile {
                    path: "/repo/Dockerfile.chrome-dev".to_string(),
                },
            ),
        ] {
            let events = vec![make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "p",
                    "sandbox": "chrome",
                    "sandbox_entries": [".claude/skills"],
                    "sandbox_image": payload,
                }),
            )];
            let state = project(&events).unwrap();
            assert_eq!(state.sandbox_image, Some(expected));
            assert_eq!(state.sandbox_raw_errors.image, None);
        }
    }

    /// The same asymmetry with `sandbox_entries` as the env has: an absent `sandbox_image` is NOT
    /// a legacy arm to re-resolve, it means "the profile posed none" — and the profile default of
    /// #471 then decides, exactly as the two retired settings did before it.
    #[test]
    fn an_absent_frozen_image_source_projects_none() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "sandbox": "full",
                "sandbox_entries": [".claude/skills"],
            }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox_image, None);
        assert_eq!(state.sandbox_raw_errors.image, None);
    }

    /// A present-but-unreadable image source keeps its RAW value so the prep can fail loud.
    /// Degrading to "the instance setting decides" would silently start the container in a
    /// DIFFERENT image than the nodes that already launched ran in.
    #[test]
    fn an_unreadable_frozen_image_source_is_kept_raw_for_the_failure_reason() {
        for bad in [
            serde_json::json!(42),
            serde_json::json!("ghcr.io/acme/agent:1.4"),
            serde_json::json!({ "kind": "ecr", "ref": "x:1" }),
            // The right `kind`, the wrong field — a half-migrated payload must not resolve.
            serde_json::json!({ "kind": "registry", "path": "/x" }),
        ] {
            let events = vec![make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "p",
                    "sandbox": "full",
                    "sandbox_entries": [],
                    "sandbox_image": bad,
                }),
            )];
            let state = project(&events).unwrap();
            assert_eq!(state.sandbox_image, None, "{bad} must not project a source");
            assert!(
                state.sandbox_raw_errors.image.is_some(),
                "{bad} must be kept raw for the failure reason"
            );
        }
    }

    /// The raw-error twin is internal, and an absent image source is skipped on the wire — a
    /// historical Run's JSON is byte-identical to before #467.
    #[test]
    fn the_image_source_raw_error_is_never_serialised() {
        let mut state = RunState::new("r1".into(), "p".into());
        state.sandbox_raw_errors.image = Some("42".into());
        let value = serde_json::to_value(&state).unwrap();
        assert!(value.get("sandbox_raw_errors").is_none());
        assert!(value.get("sandbox_image").is_none());
    }

    /// #471, the one guarantee that has nothing to do with API compatibility: an **archived** Run
    /// whose payload was written by an older daemon still opens. Payload projection is additive —
    /// keys it does not know are ignored, keys it knows are read — so a `run_started` carrying the
    /// retired setting names (a hand-edited payload, or a future daemon's key seen by an older
    /// reader) projects exactly like one without them, including the #467 frozen source.
    #[test]
    fn an_older_payload_with_retired_setting_keys_still_projects() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "sandbox": "chrome",
                "sandbox_entries": [".claude/skills"],
                "sandbox_image": { "kind": "registry", "ref": "ghcr.io/acme/agent:1.4" },
                // Names #471 retired from `instance_config`. They never belonged in a Run payload;
                // seeing them here must be a non-event, not a projection failure.
                "image_source": "dockerfile",
                "dockerfile_path": "/repo/docker/sbx.Dockerfile",
            }),
        )];
        let state = project(&events).unwrap();
        assert_eq!(state.pipeline_name, "p");
        assert_eq!(state.sandbox.as_str(), "chrome");
        assert_eq!(
            state.sandbox_entries.as_deref(),
            Some(&[".claude/skills".to_string()][..])
        );
        assert_eq!(
            state.sandbox_image,
            Some(pdo_sandbox::domain::image::ProfileImage::Registry {
                image_ref: "ghcr.io/acme/agent:1.4".to_string(),
            }),
            "the frozen source still reads: an unknown sibling key changes nothing"
        );
        assert_eq!(state.sandbox_raw_errors.image, None);
        // And the projection does not echo the stray keys back onto the wire.
        let value = serde_json::to_value(&state).unwrap();
        assert!(value.get("image_source").is_none(), "{value}");
        assert!(value.get("dockerfile_path").is_none(), "{value}");
    }

    #[test]
    fn sandbox_prep_started_projects_pending_then_ready() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p", "sandbox": "minimal" }),
            ),
            make_event(EventKind::SandboxPrepStarted, None, None),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox_prep, Some(SandboxPrepState::Pending));
        // status untouched by the informational event.
        assert_eq!(state.status, RunStatus::Running);

        let mut ready = events;
        ready.push(make_event(EventKind::SandboxPrepReady, None, None));
        let state = project(&ready).unwrap();
        assert_eq!(state.sandbox_prep, Some(SandboxPrepState::Ready));
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn a_run_that_ends_before_its_sandbox_is_up_reads_failed_until_it_is() {
        let started = |sandbox: &str| {
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p", "sandbox": sandbox }),
            )
        };
        let bare = |kind| make_event(kind, None, None);
        for end in [EventKind::RunFailed, EventKind::RunHalted] {
            let mut events = vec![
                started("minimal"),
                bare(EventKind::SandboxPrepStarted),
                bare(end),
            ];
            let state = project(&events).unwrap();
            assert_eq!(state.sandbox_prep, Some(SandboxPrepState::Failed));

            // A re-open brings no container up by itself.
            events.push(make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "reopen_run" }),
            ));
            let state = project(&events).unwrap();
            assert_eq!(state.status, RunStatus::Running);
            assert_eq!(state.sandbox_prep, Some(SandboxPrepState::Failed));

            events.push(bare(EventKind::SandboxPrepReady));
            let state = project(&events).unwrap();
            assert_eq!(state.sandbox_prep, Some(SandboxPrepState::Ready));
        }

        // Stopped before the preparation said it started.
        let late = [
            started("minimal"),
            bare(EventKind::RunHalted),
            bare(EventKind::SandboxPrepStarted),
        ];
        let state = project(&late).unwrap();
        assert_eq!(state.sandbox_prep, Some(SandboxPrepState::Failed));

        // A container that was up is not a failed preparation.
        let done = [
            started("minimal"),
            bare(EventKind::SandboxPrepStarted),
            bare(EventKind::SandboxPrepReady),
            bare(EventKind::RunFailed),
        ];
        let state = project(&done).unwrap();
        assert_eq!(state.sandbox_prep, Some(SandboxPrepState::Ready));
    }

    #[test]
    fn off_run_never_carries_sandbox_prep() {
        // Byte-identical `off` invariant: no prep events, field stays None (and is
        // skipped from serialization).
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::NodeStarted, Some("n1"), Some(1)),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.sandbox_prep, None);
        let value = serde_json::to_value(&state).unwrap();
        assert!(value.get("sandbox_prep").is_none());
    }

    #[test]
    fn node_started_freezes_the_tier_of_the_agent_and_an_old_event_reads_back() {
        // CORE-381: the tier that supplied the combination (and its profile)
        // is frozen beside it; a `NodeStarted` from before carries none and
        // reads back with its harness alone.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event_with_payload(
                EventKind::NodeStarted,
                Some("impl"),
                serde_json::json!({
                    "harness": "claude", "model": "claude-haiku-5-5", "effort": "high",
                    "agent_tier": "actor", "agent_profile_id": "cheap",
                }),
            ),
            make_event_with_payload(
                EventKind::NodeStarted,
                Some("old"),
                serde_json::json!({ "harness": "claude", "model": "opus" }),
            ),
        ];
        let state = project(&events).unwrap();
        assert_eq!(
            state.nodes["impl"].agent,
            Some(NodeAgent {
                tier: pdo_harness::agent_choice::Tier::Actor,
                profile_id: Some("cheap".into()),
                custom: false,
                model: Some("claude-haiku-5-5".into()),
                effort: Some("high".into()),
            })
        );
        assert_eq!(state.nodes["old"].agent, None);
        assert_eq!(state.nodes["old"].harness.as_deref(), Some("claude"));
        let wire = serde_json::to_value(&state.nodes["impl"]).unwrap();
        assert_eq!(wire["agent"]["tier"], "actor");
    }

    #[test]
    fn node_started_freezes_the_harness_onto_the_node_state() {
        // #616/ADR-0046: the Run view shows, per node, the harness its session was
        // frozen on — read from the `NodeStarted` payload into `NodeState::harness`.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event_with_payload(
                EventKind::NodeStarted,
                Some("impl"),
                serde_json::json!({ "harness": "copilot" }),
            ),
            make_event_with_payload(
                EventKind::NodeStarted,
                Some("review"),
                serde_json::json!({ "harness": "claude" }),
            ),
        ];
        let state = project(&events).unwrap();
        assert_eq!(
            state.nodes["impl"].harness.as_deref(),
            Some("copilot"),
            "the node's frozen harness must project"
        );
        assert_eq!(state.nodes["review"].harness.as_deref(), Some("claude"));

        // A node that never opened a `NodeStarted` carries no harness, and the field
        // is skipped from the wire (byte-identical to a pre-#616 snapshot).
        let value = serde_json::to_value(&state.nodes["impl"]).unwrap();
        assert_eq!(value["harness"], "copilot");
        let bare = NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            harness: None,
            isolated_worktree: None,
            cost: None,
            node_id: "x".into(),
            status: NodeStatus::Waiting,
            iter: 1,
            started_at: None,
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: vec![],
            frontmatter_retries: 0,
            frontmatter_violations: vec![],
            missing_outputs: vec![],
            delivery: None,
            awaiting: None,
            set_aside: false,
        };
        assert!(
            serde_json::to_value(&bare)
                .unwrap()
                .get("harness")
                .is_none(),
            "an absent harness is skipped from the wire"
        );
    }

    #[test]
    fn sandbox_spawn_block_gates_on_the_projected_prep_state() {
        // The whole decision table of `sandbox_spawn_block`, which is what stands
        // between the pipeline watcher and a `docker exec` into a container that does
        // not exist yet.
        let sandboxed = |prep: Option<SandboxPrepState>| {
            let mut s = RunState::new("r1".into(), "p".into());
            s.sandbox = SandboxMode::Profile("full".into());
            s.sandbox_prep = prep;
            s
        };

        // Prep finished: the container is up, spawning is legal.
        assert!(sandboxed(Some(SandboxPrepState::Ready))
            .sandbox_spawn_block()
            .is_none());

        // Prep in flight — the reported failure window.
        let pending = sandboxed(Some(SandboxPrepState::Pending))
            .sandbox_spawn_block()
            .expect("a pending prep must block the spawn");
        assert!(
            pending.contains("full") && pending.contains("r1"),
            "the reason must name the profile and the run, got {pending:?}"
        );

        // The Run ended without its container: nothing is in progress, and the
        // reason says what prepares it again.
        let failed = sandboxed(Some(SandboxPrepState::Failed))
            .sandbox_spawn_block()
            .expect("a failed prep must block the spawn");
        assert!(
            failed.contains("Resume or reopen") && !failed.contains("in progress"),
            "got {failed:?}"
        );

        // No prep event yet: RunStarted and SandboxPrepStarted are ~100 ms apart, and
        // a read of the fresh run dir inside that window wakes the watcher. Blocking
        // is the fail-safe direction — a wrong block costs one replayed spawn, a wrong
        // pass costs a dead node.
        assert!(
            sandboxed(None).sandbox_spawn_block().is_some(),
            "a sandboxed Run whose prep has not even started must block"
        );
    }

    #[test]
    fn sandbox_spawn_block_never_gates_the_host_path() {
        // An `off` Run has no prep events at all, so `sandbox_prep` is permanently
        // `None`. Reading that as "not ready" would deadlock every non-sandboxed Run
        // in the instance — the `off` parcours must stay byte-identical.
        let mut s = RunState::new("r1".into(), "p".into());
        assert!(s.sandbox_spawn_block().is_none());
        // …and stays unblocked whatever the prep field says (defensive: `off` wins).
        s.sandbox_prep = Some(SandboxPrepState::Pending);
        assert!(s.sandbox_spawn_block().is_none());
    }

    #[test]
    fn projects_empty_events_to_none() {
        assert!(project(&[]).is_none());
    }

    #[test]
    fn review_comment_sent_folds_on_a_completed_run_without_reopening_it() {
        // #750: a review is a post-mortem gesture. The comment lands in
        // `review_comments`, the status stays Completed, and a Run nobody reviewed
        // serializes without the key at all.
        let bare = project(&[
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::RunCompleted, None, None),
        ])
        .unwrap();
        assert!(bare.review_comments.is_empty());
        assert!(serde_json::to_value(&bare)
            .unwrap()
            .get("review_comments")
            .is_none());

        let comment = serde_json::json!({
            "id": "rc-001", "path": "src/a.rs", "side": "new", "line": 3,
            "from_ref": "fork", "to_ref": "tip", "text": "why?", "excerpt": "> 3 | x",
            "author": "user", "sent_at": "2026-09-09T10:00:00.000Z", "batch_id": "b1"
        });
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::RunCompleted, None, None),
            make_event_with_payload(EventKind::ReviewCommentSent, None, comment),
            make_event_with_payload(
                EventKind::ReviewCommentReplied,
                None,
                serde_json::json!({ "id": "rc-001", "author": "manager", "text": "fixed" }),
            ),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Completed);
        assert_eq!(state.review_comments.len(), 1);
        assert_eq!(state.review_comments[0].id, "rc-001");
        assert_eq!(state.review_comments[0].replies.len(), 1);
        let wire = serde_json::to_value(&state).unwrap();
        assert_eq!(wire["review_comments"][0]["side"], "new");
        assert_eq!(wire["review_comments"][0]["status"], "sent");
    }

    #[test]
    fn lone_command_issued_projects_none() {
        // #328: a log fragment with no RunStarted (e.g. a late event that
        // slipped in around a forget) must never project as a phantom run.
        let events = vec![make_event_with_payload(
            EventKind::CommandIssued,
            None,
            serde_json::json!({ "kind": "extend_cycle" }),
        )];
        assert!(project(&events).is_none());
    }

    #[test]
    fn lone_node_event_projects_none() {
        // #328: same for node events — the exact ghost shape from the issue.
        let events = vec![make_event(EventKind::NodeStopped, Some("n1"), Some(1))];
        assert!(project(&events).is_none());
    }

    #[test]
    fn projects_full_lifecycle() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "test-pipe", "input": "do the thing" }),
            ),
            make_event(EventKind::NodeStarted, Some("planner"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("planner"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.run_id, "run-1");
        assert_eq!(state.status, RunStatus::Completed);
        assert_eq!(state.pipeline_name, "test-pipe");
        assert_eq!(state.input.as_deref(), Some("do the thing"));
        assert_eq!(state.nodes.len(), 1);

        let node = &state.nodes["planner"];
        assert_eq!(node.status, NodeStatus::Completed);
        assert_eq!(node.iter, 1);
    }

    #[test]
    fn projects_failed_node() {
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event_with_payload(
                EventKind::NodeFailed,
                Some("worker"),
                serde_json::json!({ "reason": "could not complete" }),
            ),
            make_event(EventKind::RunFailed, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Failed);
        let node = &state.nodes["worker"];
        assert_eq!(node.status, NodeStatus::Failed);
        assert_eq!(node.failure_reason.as_deref(), Some("could not complete"));
        assert!(node.frontmatter_violations.is_empty());
    }

    #[test]
    fn run_skipped_is_a_distinct_terminal_status() {
        // #245: a graceful no-op completes the selector node and marks the run
        // Skipped — distinct from Completed (did work) and Failed (error).
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("selector"), Some(1)),
            make_event_with_payload(
                EventKind::NodeCompleted,
                Some("selector"),
                serde_json::json!({ "skipped": true, "reason": "no eligible issue" }),
            ),
            make_event_with_payload(
                EventKind::RunSkipped,
                None,
                serde_json::json!({ "reason": "no eligible issue" }),
            ),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Skipped);
        assert!(!state.status.is_live(), "skipped run must not be live");
        assert!(state.completed_at.is_some());
        // The node that skipped is honestly terminal-Completed (it ran and
        // reached a decision); only the run reflects "nothing to do".
        assert_eq!(state.nodes["selector"].status, NodeStatus::Completed);
        assert!(
            !is_stalled(&state),
            "a terminal Skipped run is never stalled"
        );
    }

    #[test]
    fn node_failed_on_older_iter_does_not_mislabel_a_live_node() {
        // #196 (via #212): kill_node on iter N while iter N+1 is running must
        // not flip the node to failed — node-level status derives from the
        // latest iteration.
        let mut kill = make_event_with_payload(
            EventKind::NodeFailed,
            Some("worker"),
            serde_json::json!({ "reason": "killed via kill_node command", "source": "kill_node" }),
        );
        kill.iter = Some(1);
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStarted, Some("worker"), Some(2)),
            kill,
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["worker"];
        assert_eq!(node.status, NodeStatus::Running, "iter 2 is still live");
        assert_eq!(node.iter, 2);
        assert!(node.failure_reason.is_none());
        let it1 = node.iterations.iter().find(|i| i.iter == 1).unwrap();
        assert_eq!(it1.status, NodeStatus::Failed);
        let it2 = node.iterations.iter().find(|i| i.iter == 2).unwrap();
        assert_eq!(it2.status, NodeStatus::Running);
    }

    #[test]
    fn projects_frontmatter_violations_on_failed_node() {
        let violations = serde_json::json!([
            { "port": "review", "field": "verdict", "reason": "value 'MAYBE' not in allowed" },
            { "port": "review", "field": "score", "reason": "expected int" },
        ]);
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("reviewer"), Some(1)),
            make_event_with_payload(
                EventKind::NodeFailed,
                Some("reviewer"),
                serde_json::json!({
                    "reason": "output validation failed",
                    "violations": violations,
                }),
            ),
            make_event(EventKind::RunFailed, None, None),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["reviewer"];
        assert_eq!(node.status, NodeStatus::Failed);
        assert_eq!(
            node.failure_reason.as_deref(),
            Some("output validation failed")
        );
        assert_eq!(node.frontmatter_violations.len(), 2);
        assert_eq!(node.frontmatter_violations[0]["field"], "verdict");
        assert_eq!(node.frontmatter_violations[1]["field"], "score");
    }

    /// #490 — the twin of the test above, for the `script` fail-fast shape, which
    /// nests everything under `detail`.
    #[test]
    fn projects_nested_detail_violations_of_a_script_fail_fast() {
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("silent"), Some(1)),
            make_event_with_payload(
                EventKind::NodeFailed,
                Some("silent"),
                serde_json::json!({
                    "reason": "script output validation failed",
                    "detail": {
                        "kind": "frontmatter_mismatch",
                        "violations": [
                            { "port": "out", "field": "verdict", "reason": "not in allowed" },
                        ],
                    },
                }),
            ),
            make_event(EventKind::RunFailed, None, None),
        ];

        let node = &project(&events).unwrap().nodes["silent"];
        assert_eq!(node.frontmatter_violations.len(), 1);
        assert_eq!(node.frontmatter_violations[0]["field"], "verdict");
        assert!(
            node.missing_outputs.is_empty(),
            "exclusive-or by construction"
        );
    }

    /// The other half of the same nesting: a `script` node that never wrote its
    /// declared output.
    #[test]
    fn projects_nested_detail_missing_outputs_of_a_script_fail_fast() {
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("silent"), Some(1)),
            make_event_with_payload(
                EventKind::NodeFailed,
                Some("silent"),
                serde_json::json!({
                    "reason": "script output validation failed",
                    "detail": { "kind": "missing_outputs", "missing": ["out", "log"] },
                }),
            ),
        ];

        let node = &project(&events).unwrap().nodes["silent"];
        assert_eq!(node.missing_outputs, vec!["out", "log"]);
        assert!(node.frontmatter_violations.is_empty());
    }

    /// A `MergeConflictDetected` also carries a `detail`, but it routes to
    /// `apply_merge_event` and never reaches the `NodeFailed` arm. Pinned so the
    /// `detail` lookup added by #490 cannot be read as a collision waiting to happen.
    #[test]
    fn a_merge_conflict_detail_never_lands_in_the_node_evidence() {
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("impl"), Some(1)),
            make_event_with_payload(
                EventKind::MergeConflictDetected,
                Some("impl"),
                serde_json::json!({
                    "reason": "conflict merging impl into pipeline branch",
                    "detail": "CONFLICT (content): Merge conflict in shared.txt",
                }),
            ),
        ];

        let node = &project(&events).unwrap().nodes["impl"];
        assert!(node.frontmatter_violations.is_empty());
        assert!(node.missing_outputs.is_empty());
    }

    /// A *successful* retry must leave no stale violations on the now-green node:
    /// `NodeStarted` resets the evidence vectors, not just `completed_at` /
    /// `failure_reason` (#490).
    #[test]
    fn a_new_attempt_purges_the_evidence_of_the_previous_one() {
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("reviewer"), Some(1)),
            make_event_with_payload(
                EventKind::NodeFailed,
                Some("reviewer"),
                serde_json::json!({
                    "reason": "output validation failed",
                    "violations": [{ "port": "review", "field": "verdict", "reason": "nope" }],
                    "missing": ["review"],
                }),
            ),
            make_event(EventKind::NodeStarted, Some("reviewer"), Some(2)),
            make_event(EventKind::NodeCompleted, Some("reviewer"), Some(2)),
        ];

        let node = &project(&events).unwrap().nodes["reviewer"];
        assert_eq!(node.status, NodeStatus::Completed);
        assert!(
            node.frontmatter_violations.is_empty(),
            "a green node must not carry the violations of the attempt it recovered from"
        );
        assert!(node.missing_outputs.is_empty());
    }

    fn interrupt_event(node_id: &str, iter: i64, reason: &str) -> Event {
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind: EventKind::NodeInterrupted,
            node_id: Some(node_id.into()),
            iter: Some(iter),
            payload: Some(serde_json::json!({ "reason": reason })),
        }
    }

    #[test]
    fn node_interrupt_parks_the_run_awaiting_user_with_the_reason() {
        // ADR-0049: session death → NodeInterrupted → finalize lifts a Running run
        // to AwaitingUser, carrying the incident reason distinctly.
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            interrupt_event("worker", 1, "session_died: tmux gone"),
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::AwaitingUser);
        assert_eq!(state.nodes["worker"].status, NodeStatus::Interrupted);
        assert_eq!(
            state.awaiting_reason.as_deref(),
            Some("session_died: tmux gone")
        );
        // Distinct from an interactive wait: that carries no awaiting_reason.
        assert!(state.failure_reason.is_none());
    }

    #[test]
    fn node_interrupt_before_start_materialises_the_node() {
        // ADR-0050 §1: a spawn abort BEFORE NodeStarted still names its node; the
        // projection materialises it Interrupted (no iteration row) so the run
        // parks visibly instead of freezing `running`.
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            interrupt_event("worker", 1, "failed to ensure sub-worktree"),
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::AwaitingUser);
        assert_eq!(state.nodes["worker"].status, NodeStatus::Interrupted);
        assert!(state.nodes["worker"].iterations.is_empty());
    }

    #[test]
    fn run_interrupted_parks_a_live_run_and_is_inert_on_a_terminal_one() {
        // A run-level give-up (stall / unrouted / merge) parks AwaitingUser…
        let parked = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event_with_payload(
                EventKind::RunInterrupted,
                None,
                serde_json::json!({ "reason": "run_stalled: nothing schedulable" }),
            ),
        ])
        .unwrap();
        assert_eq!(parked.status, RunStatus::AwaitingUser);
        assert_eq!(
            parked.awaiting_reason.as_deref(),
            Some("run_stalled: nothing schedulable")
        );

        // …but a RunInterrupted racing a genuine completion must NOT un-terminalize
        // it (#221): inert on an already-terminal run.
        let completed = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::RunCompleted, None, None),
            make_event_with_payload(
                EventKind::RunInterrupted,
                None,
                serde_json::json!({ "reason": "late" }),
            ),
        ])
        .unwrap();
        assert_eq!(completed.status, RunStatus::Completed);
        assert!(completed.awaiting_reason.is_none());
    }

    #[test]
    fn run_interrupted_carries_the_explicit_reason_code() {
        // A run-level give-up now writes reason_code + reason; both project.
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event_with_payload(
                EventKind::RunInterrupted,
                None,
                interrupt_payload("unrouted", "unrouted: no live branch reaches End"),
            ),
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::AwaitingUser);
        assert_eq!(state.awaiting_reason_code.as_deref(), Some("unrouted"));
        assert_eq!(
            state.awaiting_reason.as_deref(),
            Some("unrouted: no live branch reaches End")
        );
    }

    #[test]
    fn a_budget_park_projects_its_region_and_a_resume_clears_it() {
        // `region_budget_exhausted` parks AwaitingUser (never Failed) and names
        // its region; a resume clears both.
        let mut payload = interrupt_payload("region_budget_exhausted", "budget reached: …");
        payload["region_id"] = serde_json::json!("review_loop");
        let mut events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event_with_payload(EventKind::RunInterrupted, None, payload),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::AwaitingUser);
        assert_eq!(
            state.awaiting_reason_code.as_deref(),
            Some("region_budget_exhausted")
        );
        assert_eq!(state.awaiting_region_id.as_deref(), Some("review_loop"));
        events.push(make_event(EventKind::RunResumed, None, None));
        let state = project(&events).unwrap();
        assert_eq!(state.awaiting_region_id, None);
        assert_eq!(state.awaiting_reason_code, None);
    }

    #[test]
    fn a_resume_run_command_clears_the_awaiting_region() {
        let mut payload = interrupt_payload("region_budget_exhausted", "budget reached: …");
        payload["region_id"] = serde_json::json!("review_loop");
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event_with_payload(EventKind::RunInterrupted, None, payload),
            make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "resume_run" }),
            ),
        ])
        .unwrap();
        assert_eq!(state.awaiting_region_id, None);
    }

    #[test]
    fn run_interrupted_derives_the_code_from_a_legacy_prose_prefix() {
        // A historical log without the explicit reason_code key still surfaces a
        // machine code, parsed from the `<slug>: <prose>` prefix.
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event_with_payload(
                EventKind::RunInterrupted,
                None,
                serde_json::json!({ "reason": "run_stalled: nothing schedulable" }),
            ),
        ])
        .unwrap();
        assert_eq!(state.awaiting_reason_code.as_deref(), Some("run_stalled"));
    }

    #[test]
    fn node_interrupt_lifts_a_machine_code_from_its_reason_prefix() {
        // finalize derives awaiting_reason_code from an interrupted node's
        // `<slug>: <prose>` reason — a node-level interrupt has no run-level
        // reason_code payload to read.
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            interrupt_event("worker", 1, "session_died: tmux gone"),
        ])
        .unwrap();
        assert_eq!(state.awaiting_reason_code.as_deref(), Some("session_died"));
    }

    #[test]
    fn interactive_wait_has_no_reason_code() {
        // An interactive AwaitingUser (a node asking its user) carries no incident
        // reason and thus no code — the two awaiting causes stay distinguishable.
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("ask"), Some(1)),
            make_event(EventKind::NodeAwaitingUser, Some("ask"), Some(1)),
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::AwaitingUser);
        assert!(state.awaiting_reason.is_none());
        assert!(state.awaiting_reason_code.is_none());
    }

    #[test]
    fn reopen_clears_the_reason_code() {
        let reopen = Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind: EventKind::CommandIssued,
            node_id: None,
            iter: None,
            payload: Some(serde_json::json!({ "command": "reopen_run" })),
        };
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event_with_payload(
                EventKind::RunInterrupted,
                None,
                interrupt_payload("run_stalled", "run_stalled: nothing schedulable"),
            ),
            reopen,
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert!(state.awaiting_reason.is_none());
        assert!(state.awaiting_reason_code.is_none());
    }

    #[test]
    fn parse_reason_code_only_accepts_a_snake_case_prefix() {
        assert_eq!(
            parse_reason_code("session_died: gone").as_deref(),
            Some("session_died")
        );
        assert_eq!(
            parse_reason_code("region_exhausted: x").as_deref(),
            Some("region_exhausted")
        );
        // A prose sentence whose head is not a slug carries no code.
        assert!(parse_reason_code("exhausted — unrouted: region r").is_none());
        assert!(parse_reason_code("no colon here").is_none());
        assert!(parse_reason_code("Capitalized: x").is_none());
        assert!(parse_reason_code("slug: ").is_none());
    }

    #[test]
    fn region_state_kind_all_is_total() {
        // ALL must list every variant. A new region kind added to the enum makes
        // this match fail to compile until it is added here (and thus to the
        // open-region defer of run_stall_reason).
        for kind in RegionStateKind::ALL {
            match kind {
                RegionStateKind::Loop | RegionStateKind::ForEach | RegionStateKind::Collection => {}
            }
        }
        assert_eq!(RegionStateKind::ALL.len(), 3);
    }

    #[test]
    fn has_open_region_counts_every_kind() {
        // Each region-state map, in isolation, is seen by has_open_region /
        // open_region_ids — the #453 exhaustiveness guarantee.
        let mut loops = RunState::new("r".into(), "p".into());
        loops.loop_states.insert(
            "L".into(),
            LoopState {
                loop_node_id: "L".into(),
                current_iter: 1,
                max_iter: 3,
                break_received: false,
                done: false,
            },
        );
        assert!(loops.has_open_region());
        assert_eq!(loops.open_region_ids(), vec!["L".to_string()]);

        let mut fe = RunState::new("r".into(), "p".into());
        fe.foreach_states.insert(
            "F".into(),
            ForEachState {
                foreach_node_id: "F".into(),
                total_items: 2,
                break_received: false,
                done: false,
            },
        );
        assert!(fe.has_open_region());

        let mut coll = RunState::new("r".into(), "p".into());
        coll.collection_states.insert(
            "C".into(),
            CollectionState {
                region_id: "C".into(),
                total_items: 2,
                done: false,
                entry: "m".into(),
                members: vec!["m".into()],
            },
        );
        assert!(coll.has_open_region());

        // A done region does not hold the run open.
        coll.collection_states.get_mut("C").unwrap().done = true;
        assert!(!coll.has_open_region());
        assert!(coll.open_region_ids().is_empty());
    }

    #[test]
    fn reopen_lifts_a_terminal_run_and_re_drives_interrupted_nodes() {
        // AC6/AC8/FP#8: reopen a terminal run → Running, satisfied nodes stay
        // Completed (never re-spawned, anti-#221), interrupted nodes are dropped so
        // they re-drive; the terminal label stays in the log.
        let reopen = Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind: EventKind::CommandIssued,
            node_id: None,
            iter: None,
            payload: Some(serde_json::json!({ "command": "reopen_run" })),
        };
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("done"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("done"), Some(1)),
            make_event(EventKind::NodeStarted, Some("hurt"), Some(1)),
            interrupt_event("hurt", 1, "session_died"),
            make_event_with_payload(
                EventKind::RunFailed,
                None,
                serde_json::json!({ "reason": "human abandon" }),
            ),
            reopen,
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert_eq!(state.nodes["done"].status, NodeStatus::Completed);
        assert!(
            !state.nodes.contains_key("hurt"),
            "the interrupted node is dropped so the scheduler re-drives it fresh"
        );
        assert!(state.failure_reason.is_none() && state.awaiting_reason.is_none());
    }

    #[test]
    fn reopen_re_drives_the_nodes_a_cancel_stopped() {
        // A cancel stops every live node and halts the Run; a reopen that kept
        // them `stopped` re-parked it `run_stalled` behind them at once.
        let reopen = Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind: EventKind::CommandIssued,
            node_id: None,
            iter: None,
            payload: Some(serde_json::json!({ "command": "reopen_run" })),
        };
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("done"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("done"), Some(1)),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::RunPaused, None, None),
            make_event(EventKind::NodeStopped, Some("worker"), Some(1)),
            make_event_with_payload(
                EventKind::RunHalted,
                None,
                serde_json::json!({ "message": "cancelled", "command": "cancel_run" }),
            ),
            reopen,
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert_eq!(state.nodes["done"].status, NodeStatus::Completed);
        assert!(
            !state.nodes.contains_key("worker"),
            "the stopped node is dropped so the scheduler runs it again"
        );
    }

    #[test]
    fn reopen_keeps_a_stopped_collection_member_with_its_laps() {
        // Dropping a stopped fan-out member would drop its completed laps too,
        // and the region (its state kept) would never start the stopped ones.
        let mut state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("lap"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("lap"), Some(1)),
            make_event(EventKind::NodeStarted, Some("lap"), Some(2)),
            make_event(EventKind::NodeStopped, Some("lap"), Some(2)),
            make_event(EventKind::NodeStarted, Some("solo"), Some(1)),
            make_event(EventKind::NodeStopped, Some("solo"), Some(1)),
            make_event(EventKind::RunHalted, None, None),
        ])
        .unwrap();
        state.collection_states.insert(
            "fan".into(),
            CollectionState {
                region_id: "fan".into(),
                total_items: 2,
                done: false,
                entry: "lap".into(),
                members: vec!["lap".into()],
            },
        );
        command::apply_command_event(
            &mut state,
            &make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "reopen_run" }),
            ),
        );
        assert_eq!(state.status, RunStatus::Running);
        assert!(
            state.nodes.contains_key("lap"),
            "the fan-out member keeps its laps"
        );
        assert!(
            !state.nodes.contains_key("solo"),
            "a plain stopped node runs again"
        );
    }

    #[test]
    fn legacy_resume_run_command_still_reopens_a_completed_run() {
        // Back-compat: the historical `resume_run` command string re-opens exactly
        // like `reopen_run` (append-only log: every replayed run must still lift).
        let resume = Event {
            id: None,
            run_id: "run-1".into(),
            ts: "2026-01-01T00:00:00.000Z".into(),
            kind: EventKind::CommandIssued,
            node_id: None,
            iter: None,
            payload: Some(serde_json::json!({ "command": "resume_run" })),
        };
        let state = project(&[
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("a"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("a"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
            resume,
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn projects_running_state_mid_execution() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "wip" }),
            ),
            make_event(EventKind::NodeStarted, Some("planner"), Some(1)),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert_eq!(state.nodes["planner"].status, NodeStatus::Running);
    }

    /// #785 / ADR-0050 §2: the redundant `NodeStarted` a losing duplicate spawn
    /// appends on the SAME `(node, iter)` re-stamps the winner's live row — it
    /// never opens a phantom second iteration.
    #[test]
    fn duplicate_node_started_on_same_iter_keeps_one_live_iteration() {
        let mut loser = make_event(EventKind::NodeStarted, Some("a"), Some(1));
        loser.ts = "2026-01-01T00:00:00.040Z".into();
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("a"), Some(1)),
            loser,
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["a"];
        assert_eq!(
            node.iterations.len(),
            1,
            "no phantom iteration: {:?}",
            node.iterations
        );
        assert_eq!(node.iterations[0].iter, 1);
        assert_eq!(node.iterations[0].status, NodeStatus::Running);
        assert_eq!(node.status, NodeStatus::Running);
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn sessions_spawned_counts_raw_node_started_not_distinct_iters() {
        // #100: `sessions_spawned` is the RAW count of `NodeStarted` events, so
        // a legal re-spawn at the SAME (node, iter) — restart/recovery — counts
        // again. A distinct-(node,iter) count would undercount real sessions.
        let mut second_a = make_event(EventKind::NodeStarted, Some("a"), Some(1));
        second_a.ts = "2026-01-01T00:05:00.000Z".into();
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("a"), Some(1)),
            make_event(EventKind::NodeStarted, Some("b"), Some(1)),
            second_a, // same (a, 1) again — restart/recovery
        ];

        let state = project(&events).unwrap();
        // 3 raw NodeStarted events, even though only 2 distinct (node, iter).
        assert_eq!(state.sessions_spawned, 3);

        // Sanity: the projection still dedups iterations by (node, iter), so the
        // raw counter must be >= the distinct-iteration total it would yield.
        let distinct_iters: usize = state.nodes.values().map(|n| n.iterations.len()).sum();
        assert_eq!(distinct_iters, 2);
        assert!(state.sessions_spawned as usize >= distinct_iters);
    }

    #[test]
    fn sessions_spawned_ignores_manager_and_non_started_events() {
        // The manager emits no `NodeStarted` (it spawns outside the event-log
        // node path), and a `NodeWaiting` (throttled, no session) must not count.
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeWaiting, Some("a"), Some(1)),
            make_event(EventKind::NodeStarted, Some("a"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("a"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.sessions_spawned, 1);
    }

    #[test]
    fn projects_throttled_node_as_waiting_then_running() {
        // A node throttled by the cap enters `waiting`; once a slot frees it is
        // spawned and `node_started` transitions it to `running`.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "capped" }),
            ),
            make_event(EventKind::NodeWaiting, Some("worker"), Some(1)),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.nodes["worker"].status, NodeStatus::Waiting);
        // A run with only a waiting node is still considered Running overall.
        assert_eq!(state.status, RunStatus::Running);

        let mut events = events;
        events.push(make_event(EventKind::NodeStarted, Some("worker"), Some(1)));
        let state = project(&events).unwrap();
        assert_eq!(state.nodes["worker"].status, NodeStatus::Running);
    }

    #[test]
    fn projects_interactive_node_awaiting_user() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "interactive-pipe" }),
            ),
            make_event(EventKind::NodeStarted, Some("griller"), Some(1)),
            make_event(EventKind::NodeAwaitingUser, Some("griller"), Some(1)),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::AwaitingUser);
        assert_eq!(state.nodes["griller"].status, NodeStatus::AwaitingUser);
    }

    #[test]
    fn completion_release_is_iteration_scoped_and_restart_rearms_it() {
        let mut events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "interactive-pipe" }),
            ),
            make_event_with_payload(
                EventKind::NodeStarted,
                Some("griller"),
                serde_json::json!({ "interactive": true }),
            ),
            make_event(EventKind::NodeAwaitingUser, Some("griller"), Some(1)),
            make_event(EventKind::NodeCompletionReleased, Some("griller"), Some(1)),
        ];

        let released = project(&events).unwrap();
        assert_eq!(released.status, RunStatus::Running);
        assert_eq!(released.nodes["griller"].status, NodeStatus::Running);
        assert!(released.nodes["griller"].iterations[0].interactive);
        assert!(released.nodes["griller"].iterations[0].completion_released);

        events.push(make_event(EventKind::NodeStarted, Some("griller"), Some(1)));
        events.push(make_event(
            EventKind::NodeAwaitingUser,
            Some("griller"),
            Some(1),
        ));

        let restarted = project(&events).unwrap();
        assert_eq!(restarted.status, RunStatus::AwaitingUser);
        assert!(!restarted.nodes["griller"].iterations[0].completion_released);
    }

    #[test]
    fn mark_node_done_completes_awaiting_node() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "interactive-pipe" }),
            ),
            make_event(EventKind::NodeStarted, Some("griller"), Some(1)),
            make_event(EventKind::NodeAwaitingUser, Some("griller"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("griller"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Completed);
        assert_eq!(state.nodes["griller"].status, NodeStatus::Completed);
    }

    #[test]
    fn projects_archived_run() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "archival-test", "input": "test input" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
            make_event(EventKind::RunArchived, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Archived);
        assert_eq!(state.pipeline_name, "archival-test");
        assert_eq!(state.nodes.len(), 1);
        assert_eq!(state.nodes["worker"].status, NodeStatus::Completed);
    }

    #[test]
    fn a_run_archived_while_it_ran_ends_at_its_archive() {
        let archived = Event {
            ts: "2026-01-01T00:05:00.000Z".into(),
            ..make_event(EventKind::RunArchived, None, None)
        };
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "archival-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            archived,
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Archived);
        assert_eq!(
            state.completed_at.as_deref(),
            Some("2026-01-01T00:05:00.000Z")
        );
    }

    /// The log of a Run of `nodes`, archived at 00:05 by its last event.
    fn archived_at_five(nodes: Vec<Event>) -> Vec<Event> {
        let mut events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "archival-test" }),
        )];
        events.extend(nodes);
        events.push(Event {
            ts: "2026-01-01T00:05:00.000Z".into(),
            ..make_event(EventKind::RunArchived, None, None)
        });
        events
    }

    #[test]
    fn what_was_at_work_in_an_archived_run_stops_with_it() {
        let state = project(&archived_at_five(vec![
            make_event(EventKind::NodeStarted, Some("runs"), Some(1)),
            make_event(EventKind::NodeStarted, Some("asks"), Some(1)),
            Event {
                payload: Some(serde_json::json!({ "cause": "declared", "message": "which?" })),
                ..make_event(EventKind::NodeAwaitingUser, Some("asks"), Some(1))
            },
        ]))
        .unwrap();

        let end = Some("2026-01-01T00:05:00.000Z");
        for id in ["runs", "asks"] {
            let node = &state.nodes[id];
            assert_eq!(node.status, NodeStatus::Stopped, "{id}");
            assert_eq!(node.completed_at.as_deref(), end, "{id}");
            assert_eq!(
                node.failure_reason.as_deref(),
                Some("the Run was archived before this node ended"),
                "{id}"
            );
            assert_eq!(node.iterations[0].status, NodeStatus::Stopped, "{id}");
            assert_eq!(node.iterations[0].completed_at.as_deref(), end, "{id}");
        }
        assert!(state.laps_at_work().is_empty());
        // Its wait ends with it: the panel counts no more time.
        let asks = &state.nodes["asks"];
        assert!(asks.awaiting.is_none());
        assert_eq!(asks.iterations[0].open_wait_since, None);
        assert_eq!(asks.iterations[0].waited_ms, 5 * 60 * 1000);
    }

    #[test]
    fn a_node_waiting_for_a_slot_in_an_archived_run_stops_at_the_lap_it_waited_for() {
        let state = project(&archived_at_five(vec![
            make_event(EventKind::NodeStarted, Some("w"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("w"), Some(1)),
            make_event(EventKind::NodeWaiting, Some("w"), Some(2)),
        ]))
        .unwrap();

        let node = &state.nodes["w"];
        assert_eq!((&node.status, node.iter), (&NodeStatus::Stopped, 2));
        let laps: Vec<_> = node
            .iterations
            .iter()
            .map(|l| (l.iter, &l.status))
            .collect();
        assert_eq!(
            laps,
            [(1, &NodeStatus::Completed), (2, &NodeStatus::Stopped)]
        );
        assert_eq!(node.iterations[1].started_at, None);
    }

    #[test]
    fn a_node_that_ended_before_the_archive_keeps_its_end() {
        let state = project(&archived_at_five(vec![
            make_event(EventKind::NodeStarted, Some("done"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("done"), Some(1)),
            make_event(EventKind::NodeStarted, Some("failed"), Some(1)),
            Event {
                payload: Some(serde_json::json!({ "reason": "boom" })),
                ..make_event(EventKind::NodeFailed, Some("failed"), Some(1))
            },
            make_event(EventKind::NodeStarted, Some("died"), Some(1)),
            make_event(EventKind::NodeInterrupted, Some("died"), Some(1)),
        ]))
        .unwrap();

        assert_eq!(state.nodes["done"].status, NodeStatus::Completed);
        assert_eq!(state.nodes["failed"].status, NodeStatus::Failed);
        assert_eq!(
            state.nodes["failed"].failure_reason.as_deref(),
            Some("boom")
        );
        assert_eq!(state.nodes["died"].status, NodeStatus::Interrupted);
        for id in ["done", "failed"] {
            assert_eq!(
                state.nodes[id].completed_at.as_deref(),
                Some("2026-01-01T00:00:00.000Z")
            );
        }
    }

    #[test]
    fn a_finished_run_archived_later_keeps_its_end() {
        let completed = Event {
            ts: "2026-01-01T00:01:00.000Z".into(),
            ..make_event(EventKind::RunCompleted, None, None)
        };
        let archived = Event {
            ts: "2026-01-02T00:00:00.000Z".into(),
            ..make_event(EventKind::RunArchived, None, None)
        };
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "archival-test" }),
            ),
            completed,
            archived,
        ];

        let state = project(&events).unwrap();
        assert_eq!(
            state.completed_at.as_deref(),
            Some("2026-01-01T00:01:00.000Z")
        );
    }

    #[test]
    fn projects_halted_run() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "halt-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("reviewer"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("reviewer"), Some(1)),
            make_event_with_payload(
                EventKind::RunHalted,
                None,
                serde_json::json!({ "message": "Blocked after 3 iterations" }),
            ),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Halted);
        assert!(state.completed_at.is_some());
    }

    #[test]
    fn projects_merge_conflict_halts_run() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "merge-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("impl-1"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("impl-1"), Some(1)),
            Event {
                id: None,
                run_id: "run-1".into(),
                ts: "2026-01-01T00:00:00.000Z".into(),
                kind: EventKind::MergeConflictDetected,
                node_id: Some("impl-1".into()),
                iter: Some(1),
                payload: Some(serde_json::json!({
                    "reason": "conflict merging impl-1 into pipeline branch"
                })),
            },
            make_event(EventKind::RunFailed, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Failed);
    }

    #[test]
    fn pipeline_modified_after_completed_stays_completed() {
        // #221: a `PipelineModified` is a passive signal (it can be a stray or
        // foreign file write) and must NEVER un-terminalize a completed run.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "test-pipe", "input": "do the thing" }),
            ),
            make_event(EventKind::NodeStarted, Some("planner"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("planner"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
            make_event(EventKind::PipelineModified, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(
            state.status,
            RunStatus::Completed,
            "PipelineModified after RunCompleted must NOT reopen the run (#221)"
        );
        assert!(
            state.completed_at.is_some(),
            "completed_at must be preserved across a post-completion PipelineModified"
        );
    }

    #[test]
    fn pipeline_modified_storm_after_completed_stays_completed() {
        // The incident (#221) saw a foreign prompt write followed by more
        // pipeline churn. No quantity of passive PipelineModified events may
        // flip a terminal run back to running.
        let mut events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "test-pipe" }),
            ),
            make_event(EventKind::NodeStarted, Some("planner"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("planner"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
        ];
        for _ in 0..5 {
            events.push(make_event(EventKind::PipelineModified, None, None));
        }

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Completed);
        assert!(state.completed_at.is_some());
    }

    #[test]
    fn pipeline_modified_after_halted_stays_halted() {
        // Parity with the Failed case: a halted run is terminal and is not
        // reopened by a passive pipeline modification either.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "test-pipe" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event_with_payload(
                EventKind::RunHalted,
                None,
                serde_json::json!({ "message": "exhausted — unrouted" }),
            ),
            make_event(EventKind::PipelineModified, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(
            state.status,
            RunStatus::Halted,
            "PipelineModified should not reopen a Halted run"
        );
    }

    #[test]
    fn pipeline_modified_during_running_stays_running() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "test-pipe" }),
            ),
            make_event(EventKind::NodeStarted, Some("planner"), Some(1)),
            make_event(EventKind::PipelineModified, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn pipeline_modified_after_failed_stays_failed() {
        let events = vec![
            make_event(EventKind::RunStarted, None, None),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeFailed, None, None),
            make_event(EventKind::RunFailed, None, None),
            make_event(EventKind::PipelineModified, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(
            state.status,
            RunStatus::Failed,
            "PipelineModified should not reopen a Failed run"
        );
    }

    fn start_node_def() -> serde_json::Value {
        serde_json::json!({ "id": "start", "node_type": "start", "inputs": [], "outputs": [{"name": "user_prompt", "side": "right"}] })
    }

    fn end_node_def() -> serde_json::Value {
        serde_json::json!({ "id": "end", "node_type": "end", "inputs": [{"name": "result", "side": "left"}], "outputs": [] })
    }

    fn node_def(id: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id, "node_type": "agent", "isolated_worktree": false,
            "inputs": [{"name": "task", "side": "left"}],
            "outputs": [{"name": "out", "side": "right"}]
        })
    }

    fn edge_info(src: &str, tgt: &str) -> serde_json::Value {
        serde_json::json!({
            "source_node": src, "source_port": "out",
            "target_node": tgt, "target_port": "task"
        })
    }

    fn edge_info_conditional(src: &str, tgt: &str, when: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "source_node": src, "source_port": "out",
            "target_node": tgt, "target_port": "task",
            "when_clause": when
        })
    }

    #[test]
    fn start_node_single_entry() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "linear",
                "input": "hello world",
                "node_defs": [start_node_def(), end_node_def(), node_def("planner"), node_def("implementer")],
                "edges": [
                    edge_info("start", "planner"),
                    edge_info("planner", "implementer"),
                    edge_info("implementer", "end"),
                ],
            }),
        )];

        let state = project(&events).unwrap();
        let start = state.start_node.as_ref().unwrap();
        assert_eq!(start.input_path, "_input/output.md");
        assert_eq!(start.started_at, "2026-01-01T00:00:00.000Z");
        assert_eq!(start.target_node_ids, vec!["planner"]);
        assert!(
            start.input_images.is_empty(),
            "a run with no uploaded images carries no input_images"
        );
    }

    #[test]
    fn start_node_carries_uploaded_input_images() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "linear",
                "input": "look at these",
                "image_filenames": ["ui-bug.png", "trace.png"],
                "node_defs": [start_node_def(), end_node_def(), node_def("planner")],
                "edges": [
                    edge_info("start", "planner"),
                    edge_info("planner", "end"),
                ],
            }),
        )];

        let state = project(&events).unwrap();
        let start = state.start_node.as_ref().unwrap();
        assert_eq!(start.input_images, vec!["ui-bug.png", "trace.png"]);
    }

    #[test]
    fn start_node_multiple_entry_nodes_fan_out() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "fan-out",
                "input": "build two things",
                "node_defs": [start_node_def(), end_node_def(), node_def("impl-a"), node_def("impl-b"), node_def("merger")],
                "edges": [
                    edge_info("start", "impl-a"),
                    edge_info("start", "impl-b"),
                    edge_info("impl-a", "merger"),
                    edge_info("impl-b", "merger"),
                    edge_info("merger", "end"),
                ],
            }),
        )];

        let state = project(&events).unwrap();
        let start = state.start_node.as_ref().unwrap();
        let mut targets = start.target_node_ids.clone();
        targets.sort();
        assert_eq!(targets, vec!["impl-a", "impl-b"]);
    }

    #[test]
    fn start_node_conditional_back_edge_not_counted() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "cycle",
                "input": "iterate",
                "node_defs": [start_node_def(), end_node_def(), node_def("implementer"), node_def("reviewer")],
                "edges": [
                    edge_info("start", "implementer"),
                    edge_info("implementer", "reviewer"),
                    edge_info_conditional("reviewer", "implementer", serde_json::json!({"iter": {"lt": 3}})),
                    edge_info("reviewer", "end"),
                ],
            }),
        )];

        let state = project(&events).unwrap();
        let start = state.start_node.as_ref().unwrap();
        assert_eq!(start.target_node_ids, vec!["implementer"]);
    }

    #[test]
    fn start_node_null_on_archived_run() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "archived-test",
                    "input": "test input",
                    "node_defs": [start_node_def(), end_node_def(), node_def("only")],
                    "edges": [edge_info("start", "only"), edge_info("only", "end")],
                }),
            ),
            make_event(EventKind::NodeStarted, Some("only"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("only"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
            make_event(EventKind::RunArchived, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Archived);
        assert!(state.start_node.is_none());
    }

    #[test]
    fn start_node_all_nodes_are_entry_when_no_inter_edges() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "fan-out",
                "input": "go",
                "node_defs": [start_node_def(), end_node_def(), node_def("a"), node_def("b")],
                "edges": [edge_info("start", "a"), edge_info("start", "b")],
            }),
        )];

        let state = project(&events).unwrap();
        let start = state.start_node.as_ref().unwrap();
        let mut targets = start.target_node_ids.clone();
        targets.sort();
        assert_eq!(targets, vec!["a", "b"]);
    }

    #[test]
    fn start_node_end_edges_dont_block_entry() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "with-end",
                "input": "test",
                "node_defs": [start_node_def(), end_node_def(), node_def("reviewer")],
                "edges": [
                    edge_info("start", "reviewer"),
                    {
                        "source_node": "reviewer", "source_port": "review",
                        "target_node": "end", "target_port": "result",
                        "halt_message": "Blocked",
                        "when_clause": {"iter": {"gte": 3}}
                    },
                ],
            }),
        )];

        let state = project(&events).unwrap();
        let start = state.start_node.as_ref().unwrap();
        assert_eq!(start.target_node_ids, vec!["reviewer"]);
    }

    fn make_event_ts(kind: EventKind, node_id: Option<&str>, iter: Option<i64>, ts: &str) -> Event {
        Event {
            id: None,
            run_id: "run-1".into(),
            ts: ts.into(),
            kind,
            node_id: node_id.map(String::from),
            iter,
            payload: None,
        }
    }

    #[test]
    fn single_iter_node_has_one_iteration_entry() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "test" }),
            ),
            make_event_ts(
                EventKind::NodeStarted,
                Some("planner"),
                Some(1),
                "2026-01-01T00:01:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeCompleted,
                Some("planner"),
                Some(1),
                "2026-01-01T00:02:00.000Z",
            ),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["planner"];
        assert_eq!(node.iterations.len(), 1);
        assert_eq!(node.iterations[0].iter, 1);
        assert_eq!(node.iterations[0].status, NodeStatus::Completed);
        assert_eq!(
            node.iterations[0].started_at.as_deref(),
            Some("2026-01-01T00:01:00.000Z")
        );
        assert_eq!(
            node.iterations[0].completed_at.as_deref(),
            Some("2026-01-01T00:02:00.000Z")
        );
    }

    #[test]
    fn multi_iter_cycle_produces_ordered_iterations() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "cycle-test" }),
            ),
            make_event_ts(
                EventKind::NodeStarted,
                Some("reviewer"),
                Some(1),
                "2026-01-01T00:01:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeCompleted,
                Some("reviewer"),
                Some(1),
                "2026-01-01T00:02:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeStarted,
                Some("reviewer"),
                Some(2),
                "2026-01-01T00:03:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeCompleted,
                Some("reviewer"),
                Some(2),
                "2026-01-01T00:04:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeStarted,
                Some("reviewer"),
                Some(3),
                "2026-01-01T00:05:00.000Z",
            ),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["reviewer"];

        assert_eq!(node.iter, 3, "top-level iter should be the latest");
        assert_eq!(
            node.status,
            NodeStatus::Running,
            "current status is running"
        );
        assert_eq!(node.iterations.len(), 3);

        assert_eq!(node.iterations[0].iter, 1);
        assert_eq!(node.iterations[0].status, NodeStatus::Completed);

        assert_eq!(node.iterations[1].iter, 2);
        assert_eq!(node.iterations[1].status, NodeStatus::Completed);

        assert_eq!(node.iterations[2].iter, 3);
        assert_eq!(node.iterations[2].status, NodeStatus::Running);
        assert!(node.iterations[2].completed_at.is_none());
    }

    #[test]
    fn multi_iter_with_failed_iteration() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "fail-iter" }),
            ),
            make_event_ts(
                EventKind::NodeStarted,
                Some("impl"),
                Some(1),
                "2026-01-01T00:01:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeCompleted,
                Some("impl"),
                Some(1),
                "2026-01-01T00:02:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeStarted,
                Some("impl"),
                Some(2),
                "2026-01-01T00:03:00.000Z",
            ),
            {
                let mut e = make_event_ts(
                    EventKind::NodeFailed,
                    Some("impl"),
                    Some(2),
                    "2026-01-01T00:04:00.000Z",
                );
                e.payload = Some(serde_json::json!({ "reason": "test failure" }));
                e
            },
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["impl"];

        assert_eq!(node.iterations.len(), 2);
        assert_eq!(node.iterations[0].status, NodeStatus::Completed);
        assert_eq!(node.iterations[1].status, NodeStatus::Failed);
    }

    #[test]
    fn out_of_order_node_started_events_still_project_correctly() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "ooo" }),
            ),
            // iter 2 event arrives before iter 1 completes (out-of-order)
            make_event_ts(
                EventKind::NodeStarted,
                Some("worker"),
                Some(2),
                "2026-01-01T00:03:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeStarted,
                Some("worker"),
                Some(1),
                "2026-01-01T00:01:00.000Z",
            ),
            make_event_ts(
                EventKind::NodeCompleted,
                Some("worker"),
                Some(1),
                "2026-01-01T00:02:00.000Z",
            ),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["worker"];

        // iterations should be sorted by iter number
        assert_eq!(node.iterations.len(), 2);
        assert_eq!(node.iterations[0].iter, 1);
        assert_eq!(node.iterations[0].status, NodeStatus::Completed);
        assert_eq!(node.iterations[1].iter, 2);
        assert_eq!(node.iterations[1].status, NodeStatus::Running);

        // top-level iter reflects the highest
        assert_eq!(node.iter, 2);
    }

    #[test]
    fn existing_tests_still_get_empty_iterations_for_single_iter() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "compat" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["worker"];
        // Even single-iter nodes have exactly 1 iteration entry
        assert_eq!(node.iterations.len(), 1);
    }

    #[test]
    fn resume_run_transitions_halted_to_running() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::RunHalted, None, None),
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({ "command": "resume_run" })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn resume_run_transitions_failed_to_running() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::RunFailed, None, None),
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({ "command": "resume_run" })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn resume_run_noop_on_already_running() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({ "command": "resume_run" })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn collect_cycle_extensions_accumulates() {
        let events = vec![
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({
                    "command": "extend_cycle",
                    "node_id": "review",
                    "additional_iter": 2
                })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({
                    "command": "extend_cycle",
                    "node_id": "review",
                    "additional_iter": 3
                })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({
                    "command": "extend_cycle",
                    "node_id": "other",
                    "additional_iter": 1
                })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
        ];
        let ext = collect_cycle_extensions(&events);
        assert_eq!(ext["review"], 5);
        assert_eq!(ext["other"], 1);
    }

    #[test]
    fn replayed_junk_extend_cycle_leaves_projection_identical() {
        // ADR-0025 / #327 replay safety: validate-before-append means NEW logs
        // never gain an extend_cycle for an unknown node, but OLD logs may
        // already contain one. Its consumers are inert for unknown keys, so the
        // projection must be identical with or without the junk command.
        let base = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
        ];
        let mut with_junk = base.clone();
        with_junk.insert(
            2,
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({
                    "command": "extend_cycle",
                    "node_id": "no-such-node",
                    "additional_iter": 3,
                })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
        );
        let clean = project(&base).unwrap();
        let junked = project(&with_junk).unwrap();
        assert_eq!(clean.status, junked.status);
        assert_eq!(clean.nodes.len(), junked.nodes.len());
        assert_eq!(clean.nodes["worker"].status, junked.nodes["worker"].status);
        assert_eq!(clean.loop_states.len(), junked.loop_states.len());
    }

    #[test]
    fn command_issued_unknown_command_is_noop() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            Event {
                kind: EventKind::CommandIssued,
                payload: Some(serde_json::json!({ "command": "something_unknown" })),
                ..make_event(EventKind::CommandIssued, None, None)
            },
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn end_node_pending_while_running() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "with-end",
                "input": "go",
                "node_defs": [start_node_def(), end_node_def(), node_def("worker")],
                "edges": [
                    edge_info("start", "worker"),
                    edge_info("worker", "end"),
                ],
            }),
        )];

        let state = project(&events).unwrap();
        let end = state.end_node.as_ref().expect("end_node should be present");
        assert_eq!(end.id, "end");
        assert_eq!(end.ports.len(), 1);
        assert_eq!(end.ports[0].port_name, "result");
        assert_eq!(end.ports[0].status, "pending");
        assert!(end.ports[0].reason.is_none());
        assert!(end.ports[0].fired_at.is_none());
    }

    #[test]
    fn end_node_received_on_run_completed() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "complete-test",
                    "input": "go",
                    "node_defs": [start_node_def(), end_node_def(), node_def("worker")],
                    "edges": [
                        edge_info("start", "worker"),
                        edge_info("worker", "end"),
                    ],
                }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
        ];

        let state = project(&events).unwrap();
        let end = state.end_node.as_ref().expect("end_node should be present");
        assert_eq!(end.ports[0].status, "received");
        assert!(end.ports[0].reason.is_none());
        assert!(end.ports[0].fired_at.is_some());
    }

    #[test]
    fn end_node_received_with_reason_on_halt() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "halt-end-test",
                    "input": "iterate",
                    "node_defs": [start_node_def(), end_node_def(), node_def("reviewer")],
                    "edges": [
                        edge_info("start", "reviewer"),
                        {
                            "source_node": "reviewer", "source_port": "review",
                            "target_node": "end", "target_port": "result",
                            "halt_message": "Blocked after 3 iterations",
                            "when_clause": {"iter": {"gte": 3}}
                        },
                    ],
                }),
            ),
            make_event(EventKind::NodeStarted, Some("reviewer"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("reviewer"), Some(1)),
            make_event_with_payload(
                EventKind::RunHalted,
                None,
                serde_json::json!({ "message": "Blocked after 3 iterations" }),
            ),
        ];

        let state = project(&events).unwrap();
        let end = state.end_node.as_ref().expect("end_node should be present");
        assert_eq!(end.ports[0].status, "received");
        assert_eq!(
            end.ports[0].reason.as_deref(),
            Some("Blocked after 3 iterations")
        );
        assert!(end.ports[0].fired_at.is_some());
    }

    #[test]
    fn end_node_cleared_on_archived() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "archive-end-test",
                    "input": "go",
                    "node_defs": [start_node_def(), end_node_def(), node_def("worker")],
                    "edges": [
                        edge_info("start", "worker"),
                        edge_info("worker", "end"),
                    ],
                }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
            make_event(EventKind::RunArchived, None, None),
        ];

        let state = project(&events).unwrap();
        assert!(state.end_node.is_none());
    }

    #[test]
    fn an_archived_resolver_lifecycle_still_projects() {
        // ADR-0082: the resolver is retired, its events are history. An archived
        // Run that recorded them reopens and projects; they move no state.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "fan-in" }),
            ),
            make_event(EventKind::NodeStarted, Some("impl-a"), Some(1)),
            make_event(EventKind::NodeStarted, Some("impl-b"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("impl-a"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("impl-b"), Some(1)),
            make_event_with_payload(
                EventKind::MergeConflictDetected,
                Some("impl-b"),
                serde_json::json!({
                    "reason": "conflict merging impl-b into pipeline branch"
                }),
            ),
            make_event_with_payload(
                EventKind::MergeResolverStarted,
                None,
                serde_json::json!({
                    "conflicting_node_id": "impl-b",
                    "iter": 1,
                    "session_name": "pdo-run-1-__merge_resolver__-iter-1"
                }),
            ),
            make_event(EventKind::MergeResolverCompleted, None, None),
            make_event(EventKind::RunCompleted, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Completed);
        assert_eq!(state.nodes["impl-a"].status, NodeStatus::Completed);
        assert_eq!(state.nodes["impl-b"].status, NodeStatus::Completed);
    }

    #[test]
    fn an_archived_failed_resolver_still_projects_the_failed_run() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "fan-in" }),
            ),
            make_event(EventKind::NodeStarted, Some("impl-a"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("impl-a"), Some(1)),
            make_event_with_payload(
                EventKind::MergeConflictDetected,
                Some("impl-a"),
                serde_json::json!({ "reason": "conflict" }),
            ),
            make_event_with_payload(
                EventKind::MergeResolverStarted,
                None,
                serde_json::json!({
                    "conflicting_node_id": "impl-a",
                    "iter": 1,
                    "session_name": "resolver-session"
                }),
            ),
            make_event_with_payload(
                EventKind::MergeResolverFailed,
                None,
                serde_json::json!({
                    "reason": "conflict markers remain"
                }),
            ),
            make_event(EventKind::RunFailed, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Failed);
    }

    #[test]
    fn foreach_full_lifecycle_3_items() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "foreach-test", "input": "go" }),
            ),
            make_event(EventKind::NodeStarted, Some("upstream"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("upstream"), Some(1)),
            make_event_with_payload(
                EventKind::ForEachStarted,
                None,
                serde_json::json!({ "foreach_node_id": "fe1", "total_items": 3 }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStarted, Some("worker"), Some(2)),
            make_event(EventKind::NodeStarted, Some("worker"), Some(3)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(2)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(3)),
            make_event_with_payload(
                EventKind::ForEachDone,
                None,
                serde_json::json!({ "foreach_node_id": "fe1" }),
            ),
            make_event(EventKind::RunCompleted, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Completed);

        let fe_state = &state.foreach_states["fe1"];
        assert_eq!(fe_state.total_items, 3);
        assert!(fe_state.done);
        assert!(!fe_state.break_received);

        let worker = &state.nodes["worker"];
        assert_eq!(worker.iter, 3);
        assert_eq!(worker.iterations.len(), 3);
        for it in &worker.iterations {
            assert_eq!(it.status, NodeStatus::Completed);
        }
    }

    #[test]
    fn foreach_empty_list_completes_immediately() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "foreach-empty" }),
            ),
            make_event(EventKind::NodeStarted, Some("upstream"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("upstream"), Some(1)),
            make_event_with_payload(
                EventKind::ForEachEmpty,
                None,
                serde_json::json!({ "foreach_node_id": "fe1" }),
            ),
            make_event_with_payload(
                EventKind::ForEachDone,
                None,
                serde_json::json!({ "foreach_node_id": "fe1" }),
            ),
            make_event(EventKind::RunCompleted, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Completed);

        let fe_state = &state.foreach_states["fe1"];
        assert!(fe_state.done);
        assert_eq!(fe_state.total_items, 0);
    }

    #[test]
    fn foreach_break_received_sets_flag() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "foreach-break" }),
            ),
            make_event_with_payload(
                EventKind::ForEachStarted,
                None,
                serde_json::json!({ "foreach_node_id": "fe1", "total_items": 3 }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event_with_payload(
                EventKind::ForEachBreakReceived,
                None,
                serde_json::json!({ "foreach_node_id": "fe1" }),
            ),
        ];

        let state = project(&events).unwrap();
        let fe_state = &state.foreach_states["fe1"];
        assert!(fe_state.break_received);
        assert!(!fe_state.done);
    }

    #[test]
    fn collection_full_lifecycle_3_items() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "collection" }),
            ),
            make_event_with_payload(
                EventKind::CollectionStarted,
                None,
                serde_json::json!({ "region_id": "fan", "entry": "worker", "total_items": 3 }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStarted, Some("worker"), Some(2)),
            make_event(EventKind::NodeStarted, Some("worker"), Some(3)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(2)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(3)),
            make_event_with_payload(
                EventKind::CollectionDone,
                None,
                serde_json::json!({ "region_id": "fan" }),
            ),
        ];

        let state = project(&events).unwrap();
        let cs = &state.collection_states["fan"];
        assert_eq!(cs.total_items, 3);
        assert!(cs.done);
        assert_eq!(state.nodes["worker"].iterations.len(), 3);
    }

    #[test]
    fn collection_empty_projects_done_with_zero_items() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "collection-empty" }),
            ),
            make_event_with_payload(
                EventKind::CollectionEmpty,
                None,
                serde_json::json!({ "region_id": "fan" }),
            ),
            make_event_with_payload(
                EventKind::CollectionDone,
                None,
                serde_json::json!({ "region_id": "fan" }),
            ),
        ];

        let state = project(&events).unwrap();
        let cs = &state.collection_states["fan"];
        assert_eq!(cs.total_items, 0);
        assert!(cs.done);
    }

    #[test]
    fn collection_events_with_malformed_payload_are_ignored() {
        // Panic-free projection: missing region_id / no payload are no-ops.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "collection-bad" }),
            ),
            make_event(EventKind::CollectionStarted, None, None),
            make_event_with_payload(
                EventKind::CollectionDone,
                None,
                serde_json::json!({ "totally": "unrelated" }),
            ),
        ];
        let state = project(&events).unwrap();
        assert!(state.collection_states.is_empty());
    }

    #[test]
    fn run_started_with_name_sets_display_name() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "test-pipe",
                "input": "do stuff",
                "name": "My Feature Run"
            }),
        )];

        let state = project(&events).unwrap();
        assert_eq!(state.name.as_deref(), Some("My Feature Run"));
        assert_eq!(state.pipeline_name, "test-pipe");
    }

    #[test]
    fn run_assigned_projects_the_runners_name_and_an_older_journal_reads_none() {
        let started = make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "input": "i" }),
        );
        let named = make_event_with_payload(
            EventKind::RunAssigned,
            None,
            serde_json::json!({ "runner": "8f1c", "runner_name": "docker-1" }),
        );
        let state = project(&[started.clone(), named]).unwrap();
        assert_eq!(state.affectation.runner.as_deref(), Some("8f1c"));
        assert_eq!(state.affectation.runner_name.as_deref(), Some("docker-1"));

        let older = make_event_with_payload(
            EventKind::RunAssigned,
            None,
            serde_json::json!({ "runner": "8f1c" }),
        );
        let state = project(&[started, older]).unwrap();
        assert_eq!(state.affectation.runner_name, None);
        assert_eq!(state.affectation.runner_prepared_in_ms, None);
        assert_eq!(state.affectation.runner_reference, None);
    }

    #[test]
    fn run_assigned_projects_how_the_runner_cloned_the_run() {
        let started = make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "input": "i" }),
        );
        let assigned = make_event_with_payload(
            EventKind::RunAssigned,
            None,
            serde_json::json!({
                "runner": "8f1c",
                "prepared_in_ms": 740,
                "reference": "fetched",
            }),
        );
        let state = project(&[started, assigned]).unwrap();
        assert_eq!(state.affectation.runner_prepared_in_ms, Some(740));
        assert_eq!(
            state.affectation.runner_reference.as_deref(),
            Some("fetched")
        );
    }

    #[test]
    fn a_run_that_waited_for_a_runner_starts_when_it_leaves_the_queue() {
        let at = |mut e: Event, ts: &str| {
            e.ts = ts.into();
            e
        };
        let started = at(
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p", "input": "i" }),
            ),
            "2026-01-01T00:00:00.000Z",
        );
        let waits = at(
            make_event(EventKind::RunWaitingForRunner, None, None),
            "2026-01-01T00:00:00.100Z",
        );
        let waiting = project(&[started.clone(), waits.clone()]).unwrap();
        assert_eq!(waiting.affectation.left_queue_at, None);

        let leaves = at(
            make_event_with_payload(
                EventKind::RunAssigned,
                None,
                serde_json::json!({ "runner": "8f1c" }),
            ),
            "2026-01-01T00:02:00.000Z",
        );
        let state = project(&[started.clone(), waits, leaves.clone()]).unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert_eq!(
            state.started_at.as_deref(),
            Some("2026-01-01T00:00:00.000Z")
        );
        assert_eq!(
            state.affectation.left_queue_at.as_deref(),
            Some("2026-01-01T00:02:00.000Z")
        );

        // A Run placed at once never waited: it starts at its creation.
        let at_once = project(&[started, leaves]).unwrap();
        assert_eq!(at_once.affectation.left_queue_at, None);
    }

    #[test]
    fn a_run_in_preparation_starts_once_its_runner_holds_its_workspace() {
        let started = make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "input": "i" }),
        );
        let preparing = |phase: &str| {
            make_event_with_payload(
                EventKind::RunPreparing,
                None,
                serde_json::json!({ "runner": "8f1c", "runner_name": "Box 1", "phase": phase }),
            )
        };
        let state = project(&[started.clone(), preparing("cloning")]).unwrap();
        assert_eq!(state.status, RunStatus::Preparing);
        assert!(state.status.is_live());
        assert!(state.status.before_first_node());
        let preparation = state.affectation.preparation.clone().unwrap();
        assert_eq!(preparation.runner_name, "Box 1");
        assert_eq!(preparation.phase, PreparationPhase::Cloning);

        // A new phase, the same Run en préparation.
        let state = project(&[
            started.clone(),
            preparing("cloning"),
            preparing("provisioning"),
        ])
        .unwrap();
        assert_eq!(state.status, RunStatus::Preparing);
        assert_eq!(
            state.affectation.preparation.unwrap().phase,
            PreparationPhase::Provisioning
        );

        // Cloned there: running, prepared nowhere; started at its creation.
        let assigned = make_event_with_payload(
            EventKind::RunAssigned,
            None,
            serde_json::json!({ "runner": "8f1c", "runner_name": "Box 1" }),
        );
        let state = project(&[started.clone(), preparing("cloning"), assigned.clone()]).unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert_eq!(state.affectation.preparation, None);
        assert_eq!(state.affectation.left_queue_at, None);
        assert_eq!(state.affectation.runner.as_deref(), Some("8f1c"));

        // Its clone failed: failed with the cause, prepared nowhere.
        let failed = make_event_with_payload(
            EventKind::RunFailed,
            None,
            serde_json::json!({ "reason": "the Runner could not take the Run: gone" }),
        );
        let state = project(&[started.clone(), preparing("cloning"), failed]).unwrap();
        assert_eq!(state.status, RunStatus::Failed);
        assert_eq!(state.affectation.preparation, None);
        assert_eq!(
            state.failure_reason.as_deref(),
            Some("the Runner could not take the Run: gone")
        );

        // Inert on a Run that already runs or ended.
        let state = project(&[started.clone(), assigned, preparing("cloning")]).unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert_eq!(state.affectation.preparation, None);
    }

    #[test]
    fn a_run_whose_preparation_fails_keeps_where_and_why() {
        let started = make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "input": "i" }),
        );
        let preparing = make_event_with_payload(
            EventKind::RunPreparing,
            None,
            serde_json::json!({ "runner": "8f1c", "runner_name": "Box 1", "phase": "cloning" }),
        );
        let refused = make_event_with_payload(
            EventKind::RunFailed,
            None,
            serde_json::json!({
                "reason": "The Run is refused: no token for git.example.com. Add one.",
                "cause": "no token for git.example.com",
                "remedy": "Add one.",
                "code": "git_credentials_refused",
            }),
        );
        let state = project(&[started.clone(), preparing.clone(), refused]).unwrap();
        let failure = state.affectation.preparation_failure.expect("its failure");
        assert_eq!(failure.runner_name, "Box 1");
        assert_eq!(failure.phase, PreparationPhase::Cloning);
        assert_eq!(failure.cause, "no token for git.example.com");
        assert_eq!(failure.remedy.as_deref(), Some("Add one."));
        assert_eq!(failure.code.as_deref(), Some("git_credentials_refused"));

        // A failure that names no cause apart: its reason is the cause.
        let failed = make_event_with_payload(
            EventKind::RunFailed,
            None,
            serde_json::json!({ "reason": "the Runner could not take the Run: gone" }),
        );
        let state = project(&[started.clone(), preparing.clone(), failed.clone()]).unwrap();
        let failure = state.affectation.preparation_failure.expect("its failure");
        assert_eq!(failure.cause, "the Runner could not take the Run: gone");
        assert_eq!(failure.remedy, None);

        // Stopped while prepared, or failed once running: no failed preparation.
        let halted = make_event_with_payload(EventKind::RunHalted, None, serde_json::json!({}));
        let state = project(&[started.clone(), preparing.clone(), halted]).unwrap();
        assert_eq!(state.affectation.preparation_failure, None);
        let assigned = make_event_with_payload(
            EventKind::RunAssigned,
            None,
            serde_json::json!({ "runner": "8f1c", "runner_name": "Box 1" }),
        );
        let state = project(&[started, preparing, assigned, failed]).unwrap();
        assert_eq!(state.affectation.preparation_failure, None);
    }

    #[test]
    fn run_started_without_name_has_none() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "test-pipe",
                "input": "do stuff"
            }),
        )];

        let state = project(&events).unwrap();
        assert!(state.name.is_none());
    }

    /// #804 / ADR-0070 §1: a fire whose pre-cut fetch failed still produced a Run.
    /// The projection carries the reason so the detail can say "started on local
    /// state" — and says nothing about `status`, which stays whatever the run did.
    #[test]
    fn run_started_projects_the_pre_cut_fetch_failure() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "test-pipe",
                "input": "do stuff",
                "source_branch": "origin/main",
                "source_fetch_error": {
                    "kind": "network",
                    "message": "fatal: unable to access 'https://github.com/…': Could not resolve host",
                },
            }),
        )];

        let state = project(&events).unwrap();
        let error = state
            .source_fetch_error
            .expect("the reason the Run carries");
        assert_eq!(error.kind, "network");
        assert!(error.message.contains("Could not resolve host"));
        assert_eq!(state.source_branch.as_deref(), Some("origin/main"));
        assert_eq!(
            state.status,
            RunStatus::Running,
            "a failed pre-cut fetch is not a failed Run"
        );
    }

    #[test]
    fn run_started_without_a_fetch_failure_carries_none() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "test-pipe", "input": "do stuff" }),
        )];
        assert!(project(&events).unwrap().source_fetch_error.is_none());
    }

    /// The historical-readability guarantee, at this key: a Run written by a newer
    /// binary naming a kind this one never heard of must still read back with its
    /// prose intact. A `kind` that is missing altogether degrades to `failed`
    /// rather than dropping the sentence.
    #[test]
    fn an_unknown_fetch_failure_kind_still_projects_its_prose() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "test-pipe",
                "input": "do stuff",
                "source_fetch_error": { "kind": "proxy_refused", "message": "407 from the proxy" },
            }),
        )];
        let error = project(&events).unwrap().source_fetch_error.unwrap();
        assert_eq!(error.kind, "proxy_refused");
        assert_eq!(error.message, "407 from the proxy");

        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "test-pipe",
                "input": "do stuff",
                "source_fetch_error": { "message": "no kind at all" },
            }),
        )];
        let error = project(&events).unwrap().source_fetch_error.unwrap();
        assert_eq!(error.kind, "failed");
        assert_eq!(error.message, "no kind at all");
    }

    /// An entry with nothing to say is dropped rather than rendered as an empty
    /// box on the Run detail.
    #[test]
    fn a_fetch_failure_with_no_message_projects_nothing() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "test-pipe",
                "input": "do stuff",
                "source_fetch_error": { "kind": "failed", "message": "   " },
            }),
        )];
        assert!(project(&events).unwrap().source_fetch_error.is_none());
    }

    #[test]
    fn run_started_with_empty_name_has_none() {
        let events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "test-pipe",
                "input": "do stuff",
                "name": ""
            }),
        )];

        let state = project(&events).unwrap();
        assert!(state.name.is_none());
    }

    #[test]
    fn run_renamed_updates_display_name() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "test-pipe",
                    "input": "do stuff"
                }),
            ),
            make_event_with_payload(
                EventKind::RunRenamed,
                None,
                serde_json::json!({ "name": "Better Name" }),
            ),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.name.as_deref(), Some("Better Name"));
    }

    #[test]
    fn run_renamed_overwrites_previous_name() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "test-pipe",
                    "name": "First Name"
                }),
            ),
            make_event_with_payload(
                EventKind::RunRenamed,
                None,
                serde_json::json!({ "name": "Second Name" }),
            ),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.name.as_deref(), Some("Second Name"));
    }

    #[test]
    fn run_renamed_to_empty_clears_name() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "test-pipe",
                    "name": "Had a Name"
                }),
            ),
            make_event_with_payload(
                EventKind::RunRenamed,
                None,
                serde_json::json!({ "name": "" }),
            ),
        ];

        let state = project(&events).unwrap();
        assert!(state.name.is_none());
    }

    #[test]
    fn node_stopped_sets_stopped_status() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "stop-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            {
                let mut e = make_event(EventKind::NodeStopped, Some("worker"), Some(1));
                e.payload = Some(serde_json::json!({ "reason": "user killed it" }));
                e
            },
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["worker"];
        assert_eq!(node.status, NodeStatus::Stopped);
        assert_eq!(node.failure_reason.as_deref(), Some("user killed it"));
        assert!(node.completed_at.is_some());
        assert_eq!(node.iterations[0].status, NodeStatus::Stopped);
    }

    #[test]
    fn node_stopped_does_not_fail_the_run() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "stop-run-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            {
                let mut e = make_event(EventKind::NodeStopped, Some("worker"), Some(1));
                e.payload = Some(serde_json::json!({ "reason": "deliberate stop" }));
                e
            },
        ];

        let state = project(&events).unwrap();
        assert_eq!(
            state.status,
            RunStatus::Running,
            "NodeStopped must NOT transition the run to failed"
        );
    }

    #[test]
    fn node_auto_completed_sets_completed_status() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "auto-complete-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeAutoCompleted, Some("worker"), Some(1)),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["worker"];
        assert_eq!(node.status, NodeStatus::Completed);
        assert!(node.completed_at.is_some());
        assert_eq!(node.iterations[0].status, NodeStatus::Completed);
    }

    #[test]
    fn node_stale_sets_stale_status() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "stale-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStale, Some("worker"), Some(1)),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["worker"];
        assert_eq!(node.status, NodeStatus::Stale);
        assert!(node.completed_at.is_none(), "stale nodes are not completed");
        assert_eq!(node.iterations[0].status, NodeStatus::Stale);
    }

    #[test]
    fn run_paused_sets_paused_status() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "pause-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::RunPaused, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Paused);
    }

    #[test]
    fn run_resumed_returns_to_running() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "resume-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::RunPaused, None, None),
            make_event(EventKind::RunResumed, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn run_paused_from_awaiting_user() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "pause-await" }),
            ),
            make_event(EventKind::NodeStarted, Some("griller"), Some(1)),
            make_event(EventKind::NodeAwaitingUser, Some("griller"), Some(1)),
            make_event(EventKind::RunPaused, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Paused);
    }

    #[test]
    fn run_paused_noop_when_already_completed() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::RunCompleted, None, None),
            make_event(EventKind::RunPaused, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(
            state.status,
            RunStatus::Completed,
            "RunPaused should not affect a completed run"
        );
    }

    #[test]
    fn run_resumed_noop_when_not_paused() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::RunResumed, None, None),
        ];

        let state = project(&events).unwrap();
        assert_eq!(
            state.status,
            RunStatus::Running,
            "RunResumed on non-paused run is a no-op"
        );
    }

    /// #465 (ADR-0042): `RunStarted.target_repos` projects into
    /// `RunState.target_repos`; a legacy payload without the key stays empty
    /// (mono-repo); a malformed value degrades to empty with a `warn!` and NEVER
    /// panics — `project()` runs before the transition guard.
    #[test]
    fn target_repos_projects_and_degrades_gracefully() {
        // Present + well-formed → projected verbatim.
        let with = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "target_repo": "/repos/primary",
                "target_repos": [
                    { "repo": "/repos/secondary", "alias": "secondary",
                      "sha": "deadbeef", "base_branch": "main" }
                ],
            }),
        )];
        let state = project(&with).unwrap();
        assert_eq!(state.target_repos.len(), 1);
        assert_eq!(state.target_repos[0].repo, "/repos/secondary");
        assert_eq!(state.target_repos[0].alias, "secondary");
        assert_eq!(state.target_repos[0].sha, "deadbeef");
        assert_eq!(state.target_repos[0].base_branch.as_deref(), Some("main"));
        // ADR-0047: a payload without `read_only` projects `false` (writable).
        assert!(
            !state.target_repos[0].read_only,
            "an absent read_only key must read as writable (ADR-0047 decision 2)"
        );

        // Legacy payload (no key) → empty, mono-repo.
        let legacy = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "target_repo": "/repos/primary" }),
        )];
        assert!(project(&legacy).unwrap().target_repos.is_empty());

        // Malformed value → empty, NO panic (degrade with warn).
        let malformed = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "target_repos": "not-an-array" }),
        )];
        assert!(project(&malformed).unwrap().target_repos.is_empty());
    }

    /// ADR-0047: the `read_only` opt-in projects through both `RunStarted` and
    /// `RunReposEdited`, defaults to `false` when the key is absent, and a writable
    /// pin serialises byte-identically to a pre-flag pin (no `read_only` key).
    #[test]
    fn read_only_flag_projects_defaults_false_and_skips_when_writable() {
        // Explicit `read_only: true` via RunStarted → projected true.
        let started = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({
                "pipeline_name": "p",
                "target_repo": "/repos/primary",
                "target_repos": [
                    { "repo": "/repos/ro", "alias": "ro", "sha": "aaaa", "read_only": true },
                    { "repo": "/repos/rw", "alias": "rw", "sha": "bbbb" }
                ],
            }),
        )];
        let state = project(&started).unwrap();
        assert_eq!(state.target_repos.len(), 2);
        assert!(
            state.target_repos[0].read_only,
            "explicit true projects true"
        );
        assert!(
            !state.target_repos[1].read_only,
            "absent key projects writable"
        );

        // `RunReposEdited` carries the flag too.
        let mut edited = started.clone();
        edited.push(make_event_with_payload(
            EventKind::RunReposEdited,
            None,
            serde_json::json!({
                "target_repos": [
                    { "repo": "/repos/rw", "alias": "rw", "sha": "bbbb", "read_only": true }
                ]
            }),
        ));
        let state = project(&edited).unwrap();
        assert_eq!(state.target_repos.len(), 1);
        assert!(
            state.target_repos[0].read_only,
            "RunReposEdited must project read_only"
        );

        // serde skip: a writable pin round-trips without a `read_only` key, byte-
        // identical to a pre-ADR-0047 pin; a read-only pin carries the key.
        let writable = RepoPin {
            repo: "/r".into(),
            alias: "r".into(),
            sha: "c".into(),
            base_branch: None,
            read_only: false,
        };
        let json = serde_json::to_value(&writable).unwrap();
        assert!(
            json.get("read_only").is_none(),
            "a writable pin must not serialise a read_only key"
        );
        let read_only = RepoPin {
            read_only: true,
            ..writable.clone()
        };
        assert_eq!(
            serde_json::to_value(&read_only).unwrap().get("read_only"),
            Some(&serde_json::Value::Bool(true))
        );
    }

    /// #551 (ADR-0046): the `RunStarted.harness` freeze projects into
    /// `RunState.harness`; an absent key (every historical Run, every Run with no
    /// explicit choice) stays `None`; an empty string never wins a tier (#347).
    #[test]
    fn harness_projects_and_defaults_to_none() {
        // Present + non-empty → frozen verbatim.
        let with = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "harness": "opencode" }),
        )];
        assert_eq!(project(&with).unwrap().harness.as_deref(), Some("opencode"));

        // Absent key → None (resolve through the instance default and the floor).
        let legacy = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p" }),
        )];
        assert_eq!(project(&legacy).unwrap().harness, None);

        // Empty string → None: a blank freeze can never win a precedence tier (#347).
        let blank = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p", "harness": "" }),
        )];
        assert_eq!(project(&blank).unwrap().harness, None);
    }

    /// #465 slice 2 (ADR-0042): `RunReposEdited` overwrites `target_repos`
    /// wholesale with the re-frozen active list — the reducer mirrors the
    /// `RunStarted` arm, so a mono-repo Run can grow secondaries mid-run and a
    /// multi-repo Run can shed them, and the last edit wins.
    #[test]
    fn run_repos_edited_overwrites_the_active_list() {
        // A Run that started mono-repo gains a secondary.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p", "target_repo": "/repos/primary" }),
            ),
            make_event_with_payload(
                EventKind::RunReposEdited,
                None,
                serde_json::json!({
                    "target_repos": [
                        { "repo": "/repos/lib", "alias": "lib", "sha": "cafe1234",
                          "base_branch": "main" }
                    ]
                }),
            ),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.target_repos.len(), 1);
        assert_eq!(state.target_repos[0].alias, "lib");
        assert_eq!(state.target_repos[0].sha, "cafe1234");

        // A second edit REPLACES the list (not appends) — removal is the empty list.
        let mut removed = events.clone();
        removed.push(make_event_with_payload(
            EventKind::RunReposEdited,
            None,
            serde_json::json!({ "target_repos": [] }),
        ));
        assert!(project(&removed).unwrap().target_repos.is_empty());
    }

    /// #465 slice 2 / #221 (double guard, reducer half): a `RunReposEdited`
    /// appended AFTER a terminal event must not touch the frozen list and, above
    /// all, must not un-terminalize the Run — the same invariant
    /// `apply_pipeline_event` holds against a stray `PipelineModified`.
    #[test]
    fn run_repos_edited_after_terminal_is_inert() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "p",
                    "target_repo": "/repos/primary",
                    "target_repos": [
                        { "repo": "/repos/lib", "alias": "lib", "sha": "aaaa1111" }
                    ],
                }),
            ),
            make_event(EventKind::RunCompleted, None, None),
            // The passive edit races in after completion.
            make_event_with_payload(
                EventKind::RunReposEdited,
                None,
                serde_json::json!({
                    "target_repos": [
                        { "repo": "/repos/other", "alias": "other", "sha": "bbbb2222" }
                    ]
                }),
            ),
        ];
        let state = project(&events).unwrap();
        assert_eq!(
            state.status,
            RunStatus::Completed,
            "RunReposEdited after RunCompleted must NOT reopen the run (#221)"
        );
        assert!(state.completed_at.is_some());
        assert_eq!(
            state.target_repos.len(),
            1,
            "the frozen list must survive a post-terminal edit"
        );
        assert_eq!(
            state.target_repos[0].alias, "lib",
            "the terminal Run keeps its original secondary, not the racing edit"
        );
    }

    /// A malformed `RunReposEdited` payload keeps the PREVIOUS list (never resets
    /// it to empty) and never panics — a soft failure must not silently strand a
    /// live node reading a snapshot the projection would otherwise forget.
    #[test]
    fn run_repos_edited_malformed_keeps_previous_list() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({
                    "pipeline_name": "p",
                    "target_repo": "/repos/primary",
                    "target_repos": [
                        { "repo": "/repos/lib", "alias": "lib", "sha": "aaaa1111" }
                    ],
                }),
            ),
            make_event_with_payload(
                EventKind::RunReposEdited,
                None,
                serde_json::json!({ "target_repos": "not-an-array" }),
            ),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.target_repos.len(), 1);
        assert_eq!(state.target_repos[0].alias, "lib");
    }

    /// #503: a Run's whole failure signal used to be a red dot — every
    /// `RunFailed` carried a `reason` and nothing read it.
    #[test]
    fn a_failed_run_carries_its_reason() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event_with_payload(
                EventKind::RunFailed,
                None,
                serde_json::json!({ "reason": "merge conflict on ship: 20 conflicting file(s)" }),
            ),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Failed);
        assert_eq!(
            state.failure_reason.as_deref(),
            Some("merge conflict on ship: 20 conflicting file(s)")
        );
    }

    /// A blank reason is *absence*: an explanation box with nothing in it reads
    /// worse than the red dot it replaces.
    #[test]
    fn a_blank_run_reason_is_no_reason() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event_with_payload(
                EventKind::RunFailed,
                None,
                serde_json::json!({ "reason": "   " }),
            ),
        ];
        assert!(project(&events).unwrap().failure_reason.is_none());
    }

    /// A halt says `message`, a skip says `reason` — all three non-green terminals
    /// answer "why?" through the one field a UI can render.
    #[test]
    fn a_halt_and_a_skip_also_carry_their_reason() {
        for (kind, payload, expected) in [
            (
                EventKind::RunHalted,
                serde_json::json!({ "message": "stop condition met" }),
                "stop condition met",
            ),
            (
                EventKind::RunSkipped,
                serde_json::json!({ "reason": "eligible pool was empty" }),
                "eligible pool was empty",
            ),
        ] {
            let events = vec![
                make_event_with_payload(
                    EventKind::RunStarted,
                    None,
                    serde_json::json!({ "pipeline_name": "p" }),
                ),
                make_event_with_payload(kind, None, payload),
            ];
            assert_eq!(
                project(&events).unwrap().failure_reason.as_deref(),
                Some(expected)
            );
        }
    }

    /// A Run being driven again must not still display last time's cause — same
    /// rule `NodeStarted` applies to a node's `failure_reason`.
    #[test]
    fn resuming_clears_the_previous_run_failure_reason() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event_with_payload(
                EventKind::RunFailed,
                None,
                serde_json::json!({ "reason": "merge conflict on ship" }),
            ),
            make_event(EventKind::RunResumed, None, None),
        ];
        assert!(project(&events).unwrap().failure_reason.is_none());
    }

    /// #503: informational, exactly like `MergeConflictDetected` — the completion
    /// carries on and moves the node itself.
    #[test]
    fn resolving_a_merge_back_in_the_node_favour_touches_no_state() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "p" }),
            ),
            make_event(EventKind::NodeStarted, Some("ship"), Some(1)),
            make_event_with_payload(
                EventKind::MergeResolvedInNodeFavour,
                Some("ship"),
                serde_json::json!({ "merge_commit": "deadbeef" }),
            ),
        ];

        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running);
        assert_eq!(state.nodes["ship"].status, NodeStatus::Running);
        assert!(state.failure_reason.is_none());
    }

    #[test]
    fn event_kind_serialization_roundtrip() {
        let kinds = vec![
            EventKind::NodeStopped,
            EventKind::NodeAutoCompleted,
            EventKind::NodeStale,
            EventKind::NodeBlockedOnLimit,
            EventKind::NodeAutoCompleteObserved,
            EventKind::MergeResolvedInNodeFavour,
            EventKind::RunPaused,
            EventKind::RunResumed,
        ];
        let expected_strings = vec![
            "\"node_stopped\"",
            "\"node_auto_completed\"",
            "\"node_stale\"",
            "\"node_blocked_on_limit\"",
            "\"node_auto_complete_observed\"",
            "\"merge_resolved_in_node_favour\"",
            "\"run_paused\"",
            "\"run_resumed\"",
        ];
        for (kind, expected) in kinds.into_iter().zip(expected_strings) {
            let serialized = serde_json::to_string(&kind).unwrap();
            assert_eq!(serialized, expected);
            let deserialized: EventKind = serde_json::from_str(&serialized).unwrap();
            assert_eq!(deserialized, kind);
        }
    }

    #[test]
    fn node_status_serialization_roundtrip() {
        let statuses = vec![NodeStatus::Stopped, NodeStatus::Stale];
        let expected = vec!["\"stopped\"", "\"stale\""];
        for (status, exp) in statuses.into_iter().zip(expected) {
            let s = serde_json::to_string(&status).unwrap();
            assert_eq!(s, exp);
            let d: NodeStatus = serde_json::from_str(&s).unwrap();
            assert_eq!(d, status);
        }
    }

    #[test]
    fn switch_routed_creates_synthetic_completed_node() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "switch-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("reviewer"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("reviewer"), Some(1)),
            make_event_with_payload(
                EventKind::SwitchRouted,
                Some("sw"),
                serde_json::json!({
                    "node_id": "sw",
                    "chosen_branch": "pass",
                }),
            ),
        ];

        let state = project(&events).unwrap();

        // Switch should have synthetic Completed status
        let sw_node = &state.nodes["sw"];
        assert_eq!(sw_node.status, NodeStatus::Completed);
        assert!(sw_node.started_at.is_some());
        assert!(sw_node.completed_at.is_some());

        // SwitchState should track chosen branch
        let sw_state = &state.switch_states["sw"];
        assert_eq!(sw_state.chosen_branch, "pass");
        assert_eq!(sw_state.switch_node_id, "sw");
    }

    #[test]
    fn switch_routed_updates_on_re_evaluation() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "switch-test" }),
            ),
            make_event_with_payload(
                EventKind::SwitchRouted,
                Some("sw"),
                serde_json::json!({
                    "node_id": "sw",
                    "chosen_branch": "default",
                }),
            ),
            make_event_with_payload(
                EventKind::SwitchRouted,
                Some("sw"),
                serde_json::json!({
                    "node_id": "sw",
                    "chosen_branch": "pass",
                }),
            ),
        ];

        let state = project(&events).unwrap();
        let sw_state = &state.switch_states["sw"];
        assert_eq!(
            sw_state.chosen_branch, "pass",
            "re-evaluation should update chosen_branch"
        );
    }

    #[test]
    fn run_status_paused_serialization_roundtrip() {
        let s = serde_json::to_string(&RunStatus::Paused).unwrap();
        assert_eq!(s, "\"paused\"");
        let d: RunStatus = serde_json::from_str(&s).unwrap();
        assert_eq!(d, RunStatus::Paused);
    }

    #[test]
    fn node_invalidated_removes_node_from_state() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "invalidate-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::NodeInvalidated, Some("worker"), None),
        ];

        let state = project(&events).unwrap();
        assert!(
            !state.nodes.contains_key("worker"),
            "NodeInvalidated should remove the node from state"
        );
    }

    #[test]
    fn node_invalidated_remembers_the_reset_node_only() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "invalidate-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::NodeInvalidated, Some("worker"), None),
            // Never run: its invalidation resets nothing.
            make_event(EventKind::NodeInvalidated, Some("fixer"), None),
        ];

        let state = project(&events).unwrap();
        assert!(state.invalidated.contains("worker"));
        assert!(!state.invalidated.contains("fixer"));
        let wire = serde_json::to_value(&state).unwrap();
        assert!(wire.get("invalidated").is_none(), "never on the wire");
    }

    /// `b` was launched between the read of the Run and the command.
    #[test]
    fn a_command_resets_the_skipped_nodes_it_names_and_no_other() {
        let skipped = |node_id| {
            let mut event = make_event_with_payload(
                EventKind::NodeCompleted,
                Some(node_id),
                serde_json::json!({ "skipped": true, "source": AUTO_SKIP_UNREACHABLE_SOURCE }),
            );
            event.iter = Some(1);
            event
        };
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "reset-test" }),
            ),
            skipped("a"),
            make_event(EventKind::NodeStarted, Some("b"), Some(1)),
            skipped("c"),
            make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "reopen_run", "reset_nodes": ["a", "b"] }),
            ),
        ];

        let state = project(&events).unwrap();
        assert!(!state.nodes.contains_key("a"));
        assert_eq!(state.nodes["b"].status, NodeStatus::Running);
        assert!(state.is_pruned("c"));
    }

    /// `worker` settled by each `(kind, lap)`, in a Run otherwise empty.
    fn worker_laps(laps: &[(EventKind, i64)]) -> Vec<Event> {
        let mut events = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "laps-test" }),
        )];
        for (kind, lap) in laps {
            events.push(make_event(
                EventKind::NodeStarted,
                Some("worker"),
                Some(*lap),
            ));
            events.push(make_event(kind.clone(), Some("worker"), Some(*lap)));
        }
        events
    }

    fn reset_from(lap: i64) -> Event {
        make_event_with_payload(
            EventKind::NodeInvalidated,
            Some("worker"),
            serde_json::json!({ "reason": "invalidated", "from_lap": lap }),
        )
    }

    const DONE: EventKind = EventKind::NodeCompleted;

    #[test]
    fn a_reset_from_a_lap_keeps_the_laps_before_readable() {
        let mut events = worker_laps(&[(DONE, 1), (DONE, 2)]);
        events.push(reset_from(2));

        let state = project(&events).unwrap();
        assert!(!state.nodes.contains_key("worker"), "read as not run");
        assert!(state.invalidated.contains("worker"));
        assert_eq!(state.latest_completed_iter("worker"), Some(1));
        assert_eq!(state.completed_iters("worker"), [1]);
        let wire = serde_json::to_value(&state).unwrap();
        assert!(wire.get("invalidated").is_none(), "never on the wire");
    }

    #[test]
    fn a_second_reset_keeps_the_laps_the_first_one_kept() {
        let mut events = worker_laps(&[(DONE, 1), (DONE, 2)]);
        events.push(reset_from(2));
        events.push(reset_from(2));
        assert_eq!(project(&events).unwrap().completed_iters("worker"), [1]);

        events.extend(worker_laps(&[(DONE, 2), (DONE, 3)]).split_off(1));
        assert_eq!(
            project(&events).unwrap().completed_iters("worker"),
            [1, 2, 3]
        );
        events.push(reset_from(3));
        assert_eq!(project(&events).unwrap().completed_iters("worker"), [1, 2]);
    }

    /// A Retry before the loop, and every log older than `from_lap`.
    #[test]
    fn a_whole_reset_keeps_nothing() {
        let mut events = worker_laps(&[(DONE, 1), (DONE, 2)]);
        events.push(make_event(EventKind::NodeInvalidated, Some("worker"), None));
        assert_eq!(
            project(&events).unwrap().latest_completed_iter("worker"),
            None
        );

        let mut events = worker_laps(&[(DONE, 1)]);
        events.push(reset_from(2));
        events.push(make_event(EventKind::NodeInvalidated, Some("worker"), None));
        let state = project(&events).unwrap();
        assert_eq!(state.latest_completed_iter("worker"), None);
        assert!(state.invalidated.contains("worker"), "still a reset node");
    }

    #[test]
    fn a_reset_does_not_keep_a_lap_that_did_not_complete() {
        let mut events = worker_laps(&[
            (EventKind::NodeFailed, 1),
            (DONE, 2),
            (EventKind::NodeStopped, 3),
        ]);
        events.push(reset_from(4));
        assert_eq!(project(&events).unwrap().completed_iters("worker"), [2]);
    }

    #[test]
    fn a_kept_lap_played_again_is_no_longer_read() {
        let mut events = worker_laps(&[(DONE, 1), (DONE, 2)]);
        events.push(reset_from(3));
        events.push(make_event(EventKind::NodeStarted, Some("worker"), Some(1)));
        assert_eq!(
            project(&events).unwrap().latest_completed_iter("worker"),
            None
        );
    }

    /// The re-open a Retry embeds drops an interrupted or stopped node.
    #[test]
    fn a_reopen_keeps_the_completed_laps_of_the_nodes_it_drops() {
        for ended in [EventKind::NodeInterrupted, EventKind::NodeStopped] {
            let mut events = worker_laps(&[(DONE, 1), (ended, 2)]);
            events.push(make_event_with_payload(
                EventKind::RunInterrupted,
                None,
                serde_json::json!({ "reason": "parked" }),
            ));
            events.push(make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "reopen_run" }),
            ));
            let state = project(&events).unwrap();
            assert!(!state.nodes.contains_key("worker"));
            assert_eq!(state.completed_iters("worker"), [1]);

            events.push(reset_from(2));
            assert_eq!(project(&events).unwrap().completed_iters("worker"), [1]);
        }
    }

    /// The branch of `worker` is not taken on the lap that runs again.
    #[test]
    fn a_kept_lap_is_read_over_the_skip_of_a_branch_not_taken() {
        let skipped = make_event_with_payload(
            DONE,
            Some("worker"),
            serde_json::json!({ "skipped": true, "source": AUTO_SKIP_UNREACHABLE_SOURCE }),
        );
        let mut events = worker_laps(&[(EventKind::NodeFailed, 1), (DONE, 2)]);
        events.push(reset_from(3));
        events.push(skipped.clone());
        let state = project(&events).unwrap();
        assert!(state.is_pruned("worker") && !state.delivers_nothing("worker"));
        assert_eq!(state.completed_iters("worker"), [2]);
        assert_eq!(state.latest_completed_iter("worker"), Some(2));

        events.push(make_event_with_payload(
            EventKind::CommandIssued,
            None,
            serde_json::json!({ "command": "resume_run", "reset_nodes": ["worker"] }),
        ));
        let state = project(&events).unwrap();
        assert!(!state.nodes.contains_key("worker"), "its skip taken back");
        assert_eq!(state.completed_iters("worker"), [2]);

        let mut never_ran = worker_laps(&[]);
        never_ran.push(skipped);
        let state = project(&never_ran).unwrap();
        assert!(state.delivers_nothing("worker"));
        assert_eq!(state.completed_iters("worker"), [1], "its empty output");
    }

    #[test]
    fn node_invalidated_allows_re_start() {
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "retry-test" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::NodeInvalidated, Some("worker"), None),
            make_event(EventKind::NodeStarted, Some("worker"), Some(2)),
        ];

        let state = project(&events).unwrap();
        let node = &state.nodes["worker"];
        assert_eq!(node.status, NodeStatus::Running);
        assert_eq!(node.iter, 2);
        assert_eq!(node.iterations.len(), 1);
    }

    #[test]
    fn node_invalidated_serialization_roundtrip() {
        let kind = EventKind::NodeInvalidated;
        let serialized = serde_json::to_string(&kind).unwrap();
        assert_eq!(serialized, "\"node_invalidated\"");
        let deserialized: EventKind = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized, kind);
    }

    // ── Manager loop-region routing (ADR-0011 / #152) ────────────────────────

    #[test]
    fn end_region_marks_the_region_ended() {
        // The manager ends a bounded region by id (fire its completion): the
        // folded route for that id is `ended`, so the scheduler stops blocking
        // it "exhausted — unrouted".
        let events = vec![make_event_with_payload(
            EventKind::CommandIssued,
            None,
            serde_json::json!({ "command": "end_region", "region_id": "review_loop" }),
        )];
        let routes = collect_region_routes(&events);
        let route = routes.get("review_loop").expect("review_loop routed");
        assert!(route.ended, "end_region marks the region ended");
        assert_eq!(route.bumped_by, 0, "end_region adds no extra iterations");
    }

    #[test]
    fn end_region_projects_the_region_loop_state_as_done() {
        // #199: end_region must CLOSE the region, not start a phantom lap. The
        // projection marks the region's loop state done, so the scheduler's
        // region engine routes the exit instead of re-spawning the entry.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "loop-test" }),
            ),
            make_event_with_payload(
                EventKind::LoopIterStarted,
                None,
                serde_json::json!({ "loop_node_id": "review_loop", "iter": 1, "max_iter": 3 }),
            ),
            make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "end_region", "region_id": "review_loop" }),
            ),
        ];
        let state = project(&events).unwrap();
        let ls = state
            .loop_states
            .get("review_loop")
            .expect("region has a loop state");
        assert!(ls.done, "end_region closes the region in the projection");
    }

    #[test]
    fn end_region_during_lap_one_creates_the_loop_state_closed() {
        // A region on lap 1 has no loop state yet (the entry appears when the
        // first re-entry fires). An end_region issued at that point must not
        // be lost: the projection creates the state closed, so the region
        // engine routes the exit instead of starting lap 2.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "loop-test" }),
            ),
            make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "end_region", "region_id": "review_loop" }),
            ),
        ];
        let state = project(&events).unwrap();
        let ls = state
            .loop_states
            .get("review_loop")
            .expect("end_region creates the loop state when missing");
        assert!(ls.done, "the created loop state is closed");
        assert_eq!(ls.current_iter, 1, "the region never went past lap 1");
    }

    #[test]
    fn bump_region_accumulates_additional_iterations() {
        // Two bumps of +2 and +3 on the same region id sum to +5 extra laps; the
        // region is not ended (the manager chose to keep iterating).
        let events = vec![
            make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({
                    "command": "bump_region",
                    "region_id": "review_loop",
                    "additional_iter": 2,
                }),
            ),
            make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({
                    "command": "bump_region",
                    "region_id": "review_loop",
                    "additional_iter": 3,
                }),
            ),
        ];
        let routes = collect_region_routes(&events);
        let route = routes.get("review_loop").expect("review_loop routed");
        assert_eq!(route.bumped_by, 5, "bumps accumulate");
        assert!(!route.ended, "bump does not end the region");
    }

    #[test]
    fn region_routes_are_keyed_per_region_id() {
        // Routing one region leaves a sibling region untouched: routes are keyed
        // by region id, so the manager unsticks exactly the region it named.
        let events = vec![make_event_with_payload(
            EventKind::CommandIssued,
            None,
            serde_json::json!({ "command": "end_region", "region_id": "review_loop" }),
        )];
        let routes = collect_region_routes(&events);
        assert!(routes.contains_key("review_loop"));
        assert!(
            !routes.contains_key("other_loop"),
            "an unrouted sibling region has no route entry"
        );
    }

    fn node_state(
        id: &str,
        status: NodeStatus,
        iter: i64,
        iters: &[(i64, NodeStatus)],
    ) -> NodeState {
        NodeState {
            missing_skills: Vec::new(),
            skipped_skills: Vec::new(),
            declared_env: Vec::new(),
            agent: None,
            skills: None,
            harness: None,
            isolated_worktree: None,
            cost: None,
            node_id: id.to_string(),
            status,
            iter,
            started_at: None,
            completed_at: None,
            failure_reason: None,
            skip_reason: None,
            pruned: false,
            iterations: iters
                .iter()
                .map(|(i, s)| IterationInfo {
                    iter: *i,
                    status: s.clone(),
                    started_at: None,
                    completed_at: None,
                    interactive: false,
                    completion_released: false,
                    waited_ms: 0,
                    open_wait_since: None,
                })
                .collect(),
            frontmatter_retries: 0,
            frontmatter_violations: Vec::new(),
            missing_outputs: Vec::new(),
            delivery: None,
            awaiting: None,
            set_aside: false,
        }
    }

    fn run_with(nodes: Vec<NodeState>) -> RunState {
        let mut s = RunState::new("run-1".into(), "test".into());
        for n in nodes {
            s.nodes.insert(n.node_id.clone(), n);
        }
        s
    }

    #[test]
    fn node_status_predicates_diverge_only_on_waiting() {
        use NodeStatus::*;
        let all = [
            Pending,
            Waiting,
            Running,
            AwaitingUser,
            Completed,
            Skipped,
            Failed,
            Stopped,
            Stale,
            Interrupted,
        ];
        for s in &all {
            match s {
                Running | AwaitingUser => {
                    assert!(s.holds_session(), "{s:?} holds a NodeRun session");
                    assert!(s.can_progress(), "{s:?} can drive the run forward");
                }
                Waiting => {
                    assert!(
                        !s.holds_session(),
                        "Waiting holds NO session yet (no admission slot consumed)"
                    );
                    assert!(
                        s.can_progress(),
                        "Waiting CAN progress (it spawns once a slot frees)"
                    );
                }
                // `Interrupted` (ADR-0049): holds no session and cannot progress
                // on its own — a human resumes/restarts it, so it parks the run
                // `AwaitingUser` rather than keeping it schedulable.
                Pending | Completed | Skipped | Failed | Stopped | Stale | Interrupted => {
                    assert!(!s.holds_session(), "{s:?} holds no session");
                    assert!(!s.can_progress(), "{s:?} cannot drive the run forward");
                }
            }
        }
        // The load-bearing fact: the admission set and the stall set differ on
        // exactly one variant — `Waiting`. Collapsing them is the #237 trap.
        assert!(
            !Waiting.holds_session() && Waiting.can_progress(),
            "the admission-vs-stall divergence lives entirely on Waiting"
        );
    }

    #[test]
    fn run_status_is_terminal_is_the_total_complement_of_is_live() {
        use RunStatus::*;
        let all = [
            Running,
            AwaitingUser,
            Completed,
            Failed,
            Skipped,
            Halted,
            Paused,
            Archived,
        ];
        for s in &all {
            assert_eq!(
                s.is_terminal(),
                !s.is_live(),
                "{s:?}: is_terminal must be the exact complement of is_live"
            );
        }
        // Spot-check the variants the partition is easy to get wrong.
        assert!(
            !Paused.is_terminal(),
            "Paused is live (resumable, holds a slot, blocks overlap) — NOT terminal"
        );
        assert!(Skipped.is_terminal(), "Skipped is a terminal no-op (#245)");
        assert!(Archived.is_terminal(), "Archived is terminal");
        assert!(Completed.is_terminal());
        assert!(Failed.is_terminal());
        assert!(Halted.is_terminal());
        assert!(!Running.is_terminal());
        assert!(!AwaitingUser.is_terminal());
    }

    #[test]
    fn latest_completed_iter_quarantines_failed_iterations() {
        // #210: failed iter 1 then completed iter 2 → resolves to iter 2.
        let s = run_with(vec![node_state(
            "a",
            NodeStatus::Completed,
            2,
            &[(1, NodeStatus::Failed), (2, NodeStatus::Completed)],
        )]);
        assert_eq!(s.latest_completed_iter("a"), Some(2));
    }

    #[test]
    fn latest_completed_iter_picks_the_max_completed_history_iter() {
        let s = run_with(vec![node_state(
            "a",
            NodeStatus::Completed,
            1,
            &[(1, NodeStatus::Completed)],
        )]);
        assert_eq!(s.latest_completed_iter("a"), Some(1));
    }

    #[test]
    fn latest_completed_iter_falls_back_to_head_when_history_is_empty() {
        // Legacy state: head status Completed, no per-iteration history recorded.
        let s = run_with(vec![node_state("a", NodeStatus::Completed, 4, &[])]);
        assert_eq!(s.latest_completed_iter("a"), Some(4));
    }

    #[test]
    fn latest_completed_iter_is_none_when_nothing_completed() {
        let s = run_with(vec![node_state(
            "a",
            NodeStatus::Running,
            1,
            &[(1, NodeStatus::Running)],
        )]);
        assert_eq!(s.latest_completed_iter("a"), None);
    }

    #[test]
    fn latest_completed_iter_is_none_for_an_absent_node() {
        let s = run_with(vec![]);
        assert_eq!(s.latest_completed_iter("ghost"), None);
    }

    #[test]
    fn completed_iters_quarantines_a_failed_iter_in_the_middle_of_the_set() {
        // #353: a repeated/pooled source that failed iter 2 must pool iters 1
        // and 3 only — the failed iter's artifact stays on disk but is never
        // resolvable.
        let s = run_with(vec![node_state(
            "reviewer",
            NodeStatus::Completed,
            3,
            &[
                (1, NodeStatus::Completed),
                (2, NodeStatus::Failed),
                (3, NodeStatus::Completed),
            ],
        )]);
        assert_eq!(s.completed_iters("reviewer"), vec![1, 3]);
    }

    #[test]
    fn completed_iters_falls_back_to_head_when_history_is_empty() {
        // Legacy state: head status Completed, no per-iteration history.
        let s = run_with(vec![node_state("a", NodeStatus::Completed, 4, &[])]);
        assert_eq!(s.completed_iters("a"), vec![4]);
    }

    #[test]
    fn completed_iters_is_empty_when_nothing_completed_or_node_absent() {
        let running = run_with(vec![node_state(
            "a",
            NodeStatus::Running,
            1,
            &[(1, NodeStatus::Running)],
        )]);
        assert_eq!(running.completed_iters("a"), Vec::<i64>::new());
        assert_eq!(running.completed_iters("ghost"), Vec::<i64>::new());
    }

    #[test]
    fn completed_iters_last_equals_latest_completed_iter() {
        // Documented invariant: the set's max is the single-input resolution.
        let s = run_with(vec![node_state(
            "a",
            NodeStatus::Completed,
            3,
            &[
                (1, NodeStatus::Completed),
                (2, NodeStatus::Failed),
                (3, NodeStatus::Completed),
            ],
        )]);
        assert_eq!(
            s.completed_iters("a").last().copied(),
            s.latest_completed_iter("a")
        );
    }

    #[test]
    fn all_nodes_completed_true_only_when_every_id_is_completed() {
        let s = run_with(vec![
            node_state("a", NodeStatus::Completed, 1, &[]),
            node_state("b", NodeStatus::Completed, 1, &[]),
        ]);
        assert!(s.all_nodes_completed(&["a".into(), "b".into()]));
    }

    #[test]
    fn all_nodes_completed_is_false_on_an_empty_set() {
        // NOT vacuous-true: a run with no expected nodes is not "all done".
        let s = run_with(vec![node_state("a", NodeStatus::Completed, 1, &[])]);
        assert!(!s.all_nodes_completed(&[]));
    }

    #[test]
    fn all_nodes_completed_is_completed_only_never_terminal_tolerant() {
        let s = run_with(vec![
            node_state("a", NodeStatus::Completed, 1, &[]),
            node_state("b", NodeStatus::Failed, 1, &[]),
        ]);
        assert!(
            !s.all_nodes_completed(&["a".into(), "b".into()]),
            "a Failed node is not Completed — completed-only, never terminal-tolerant"
        );
    }

    #[test]
    fn all_nodes_completed_counts_a_missing_node_as_not_done() {
        let s = run_with(vec![node_state("a", NodeStatus::Completed, 1, &[])]);
        assert!(
            !s.all_nodes_completed(&["a".into(), "b".into()]),
            "a never-spawned id (no NodeState) counts as not-done"
        );
    }

    #[test]
    fn all_nodes_completed_does_not_let_an_out_of_set_node_rescue_a_missing_one() {
        // `c` is Completed but is not in the queried slice; it must not mask the
        // absence of `b`.
        let s = run_with(vec![
            node_state("a", NodeStatus::Completed, 1, &[]),
            node_state("c", NodeStatus::Completed, 1, &[]),
        ]);
        assert!(!s.all_nodes_completed(&["a".into(), "b".into()]));
    }

    #[test]
    fn node_status_returns_the_status_for_a_present_node_and_none_otherwise() {
        let s = run_with(vec![node_state("a", NodeStatus::Running, 1, &[])]);
        assert_eq!(s.node_status("a"), Some(&NodeStatus::Running));
        assert_eq!(s.node_status("absent"), None);
    }

    #[test]
    fn stalled_when_only_node_went_stale() {
        // A node went stale and nothing else is running/waiting: the run has no
        // forward progress, yet its canonical status stays Running.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "wedged" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStale, Some("worker"), Some(1)),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Running, "status stays Running");
        assert_eq!(state.nodes["worker"].status, NodeStatus::Stale);
        assert!(is_stalled(&state), "all-idle with a stale node => stalled");
    }

    #[test]
    fn not_stalled_when_another_node_still_running() {
        // One branch is stale but a sibling is still running: the run is making
        // progress and must NOT be flagged stale.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "fan-out" }),
            ),
            make_event(EventKind::NodeStarted, Some("a"), Some(1)),
            make_event(EventKind::NodeStarted, Some("b"), Some(1)),
            make_event(EventKind::NodeStale, Some("a"), Some(1)),
        ];
        let state = project(&events).unwrap();
        assert!(
            !is_stalled(&state),
            "a still-running sibling means the run is progressing"
        );
    }

    #[test]
    fn not_stalled_when_a_node_is_waiting() {
        // A node throttled by the session cap (Waiting) is pending forward
        // progress, so a stale sibling does not make the run stalled.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "capped" }),
            ),
            make_event(EventKind::NodeStarted, Some("a"), Some(1)),
            make_event(EventKind::NodeStale, Some("a"), Some(1)),
            make_event(EventKind::NodeWaiting, Some("b"), Some(1)),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.nodes["b"].status, NodeStatus::Waiting);
        assert!(!is_stalled(&state), "a waiting node is not a stall");
    }

    #[test]
    fn stalled_clears_when_stale_node_resumes() {
        // AC: "A Run that resumes activity leaves the stale state." The same
        // node restarting (e.g. manual retry) flips it back to Running.
        let mut events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "recover" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStale, Some("worker"), Some(1)),
        ];
        assert!(is_stalled(&project(&events).unwrap()));

        events.push(make_event(EventKind::NodeStarted, Some("worker"), Some(2)));
        let state = project(&events).unwrap();
        assert_eq!(state.nodes["worker"].status, NodeStatus::Running);
        assert!(
            !is_stalled(&state),
            "resumed activity clears the stalled overlay"
        );
    }

    #[test]
    fn not_stalled_without_any_stale_node() {
        // A plain mid-execution run (running node, no stale) is not stalled.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "healthy" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
        ];
        assert!(!is_stalled(&project(&events).unwrap()));
    }

    #[test]
    fn not_stalled_when_paused() {
        // A paused run with a stale node is intentionally idle, not stalled.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "paused" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStale, Some("worker"), Some(1)),
            make_event(EventKind::RunPaused, None, None),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Paused);
        assert!(!is_stalled(&state), "a paused run is never stalled");
    }

    #[test]
    fn a_retired_resolver_event_does_not_hold_off_the_stale_verdict() {
        // The merge resolver is retired (ADR-0082): an archived `MergeResolverStarted`
        // is history, not forward progress.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "merging" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeStale, Some("worker"), Some(1)),
            make_event_with_payload(
                EventKind::MergeResolverStarted,
                None,
                serde_json::json!({ "conflicting_node_id": "worker", "iter": 1 }),
            ),
        ];
        let state = project(&events).unwrap();
        assert!(
            is_stalled(&state),
            "a retired resolver's event (ADR-0082) no longer counts as progress"
        );
    }

    #[test]
    fn not_stalled_when_completed() {
        // A completed run has no stale nodes and a terminal status.
        let events = vec![
            make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "done" }),
            ),
            make_event(EventKind::NodeStarted, Some("worker"), Some(1)),
            make_event(EventKind::NodeCompleted, Some("worker"), Some(1)),
            make_event(EventKind::RunCompleted, None, None),
        ];
        let state = project(&events).unwrap();
        assert_eq!(state.status, RunStatus::Completed);
        assert!(!is_stalled(&state));
    }

    /// One representative event log that exercises every projection concern in a
    /// single run: run lifecycle (start/pause/resume/rename/complete), node
    /// transitions (waiting/started/completed/failed/auto-completed/stopped/
    /// stale/invalidated/awaiting-user/frontmatter-retry), switch routing, a
    /// bounded loop region, two foreach barriers, the merge resolver, the
    /// passive pipeline events, and the command dispatcher (end_region,
    /// resume_run, unknown). Used by `projection_golden` to pin the full
    /// projected `RunState` across the per-concern decomposition (#238).
    fn golden_event_log() -> Vec<Event> {
        fn ev(
            kind: EventKind,
            node_id: Option<&str>,
            iter: Option<i64>,
            ts: &str,
            payload: Option<serde_json::Value>,
        ) -> Event {
            Event {
                id: None,
                run_id: "run-golden".into(),
                ts: ts.into(),
                kind,
                node_id: node_id.map(String::from),
                iter,
                payload,
            }
        }

        vec![
            ev(
                EventKind::RunStarted,
                None,
                None,
                "2026-02-01T00:00:00.000Z",
                Some(serde_json::json!({
                    "pipeline_name": "golden-pipe",
                    "pipeline_id": "lib-golden-pipe",
                    "name": "Golden Run",
                    "input": "exercise every concern",
                    "image_filenames": ["screenshot.png"],
                    "target_repo": "Loulen/PDO-v2",
                    "source_branch": "main",
                    "triggered_by": "trigger-7",
                    "node_defs": [
                        start_node_def(),
                        end_node_def(),
                        node_def("planner"),
                        node_def("worker"),
                        node_def("auto"),
                        node_def("stopped"),
                        node_def("stale"),
                        node_def("temp"),
                        node_def("interactive"),
                        node_def("sw"),
                    ],
                    "edges": [
                        edge_info("start", "planner"),
                        edge_info("planner", "worker"),
                        edge_info("worker", "end"),
                    ],
                })),
            ),
            // Loop region region1: iter started, break received, max reached
            // (informational), then done.
            ev(
                EventKind::LoopIterStarted,
                None,
                None,
                "2026-02-01T00:00:01.000Z",
                Some(serde_json::json!({ "loop_node_id": "region1", "iter": 2, "max_iter": 3 })),
            ),
            ev(
                EventKind::LoopBreakReceived,
                None,
                None,
                "2026-02-01T00:00:02.000Z",
                Some(serde_json::json!({ "loop_node_id": "region1" })),
            ),
            ev(
                EventKind::LoopMaxReached,
                None,
                None,
                "2026-02-01T00:00:03.000Z",
                Some(serde_json::json!({ "loop_node_id": "region1" })),
            ),
            ev(
                EventKind::LoopDone,
                None,
                None,
                "2026-02-01T00:00:04.000Z",
                Some(serde_json::json!({ "loop_node_id": "region1" })),
            ),
            // ForEach fe1: started -> break received -> done.
            ev(
                EventKind::ForEachStarted,
                None,
                None,
                "2026-02-01T00:00:05.000Z",
                Some(serde_json::json!({ "foreach_node_id": "fe1", "total_items": 2 })),
            ),
            ev(
                EventKind::ForEachBreakReceived,
                None,
                None,
                "2026-02-01T00:00:06.000Z",
                Some(serde_json::json!({ "foreach_node_id": "fe1" })),
            ),
            ev(
                EventKind::ForEachDone,
                None,
                None,
                "2026-02-01T00:00:07.000Z",
                Some(serde_json::json!({ "foreach_node_id": "fe1" })),
            ),
            // ForEach fe2: empty list short-circuits to done.
            ev(
                EventKind::ForEachEmpty,
                None,
                None,
                "2026-02-01T00:00:08.000Z",
                Some(serde_json::json!({ "foreach_node_id": "fe2" })),
            ),
            // Collection region fan1: started -> done (ADR-0011 / #269), and
            // fan2: empty list short-circuits to done.
            ev(
                EventKind::CollectionStarted,
                None,
                None,
                "2026-02-01T00:00:09.000Z",
                Some(
                    serde_json::json!({ "region_id": "fan1", "entry": "worker", "total_items": 2 }),
                ),
            ),
            ev(
                EventKind::CollectionDone,
                None,
                None,
                "2026-02-01T00:00:10.000Z",
                Some(serde_json::json!({ "region_id": "fan1" })),
            ),
            ev(
                EventKind::CollectionEmpty,
                None,
                None,
                "2026-02-01T00:00:11.000Z",
                Some(serde_json::json!({ "region_id": "fan2" })),
            ),
            // planner: waiting -> started -> completed, plus a frontmatter retry.
            ev(
                EventKind::NodeWaiting,
                Some("planner"),
                Some(1),
                "2026-02-01T00:01:00.000Z",
                None,
            ),
            ev(
                EventKind::NodeStarted,
                Some("planner"),
                Some(1),
                "2026-02-01T00:01:01.000Z",
                None,
            ),
            ev(
                EventKind::FrontmatterRetryPending,
                Some("planner"),
                Some(1),
                "2026-02-01T00:01:02.000Z",
                None,
            ),
            ev(
                EventKind::NodeCompleted,
                Some("planner"),
                Some(1),
                "2026-02-01T00:01:03.000Z",
                None,
            ),
            // worker: iter1 fails (with violations), iter2 completes -> the
            // node-level status follows the latest iter.
            ev(
                EventKind::NodeStarted,
                Some("worker"),
                Some(1),
                "2026-02-01T00:02:00.000Z",
                None,
            ),
            ev(
                EventKind::NodeFailed,
                Some("worker"),
                Some(1),
                "2026-02-01T00:02:01.000Z",
                Some(serde_json::json!({
                    "reason": "output validation failed",
                    "violations": [
                        { "port": "out", "field": "verdict", "reason": "not allowed" }
                    ]
                })),
            ),
            ev(
                EventKind::NodeStarted,
                Some("worker"),
                Some(2),
                "2026-02-01T00:02:02.000Z",
                None,
            ),
            ev(
                EventKind::NodeCompleted,
                Some("worker"),
                Some(2),
                "2026-02-01T00:02:03.000Z",
                None,
            ),
            // auto: auto-completed. stopped: stopped. stale: stale.
            ev(
                EventKind::NodeStarted,
                Some("auto"),
                Some(1),
                "2026-02-01T00:03:00.000Z",
                None,
            ),
            ev(
                EventKind::NodeAutoCompleted,
                Some("auto"),
                Some(1),
                "2026-02-01T00:03:01.000Z",
                None,
            ),
            ev(
                EventKind::NodeStarted,
                Some("stopped"),
                Some(1),
                "2026-02-01T00:03:02.000Z",
                None,
            ),
            ev(
                EventKind::NodeStopped,
                Some("stopped"),
                Some(1),
                "2026-02-01T00:03:03.000Z",
                Some(serde_json::json!({ "reason": "user killed it" })),
            ),
            ev(
                EventKind::NodeStarted,
                Some("stale"),
                Some(1),
                "2026-02-01T00:03:04.000Z",
                None,
            ),
            ev(
                EventKind::NodeStale,
                Some("stale"),
                Some(1),
                "2026-02-01T00:03:05.000Z",
                None,
            ),
            // temp: started then invalidated -> removed from state entirely.
            ev(
                EventKind::NodeStarted,
                Some("temp"),
                Some(1),
                "2026-02-01T00:03:06.000Z",
                None,
            ),
            ev(
                EventKind::NodeInvalidated,
                Some("temp"),
                None,
                "2026-02-01T00:03:07.000Z",
                None,
            ),
            // interactive: started -> awaiting user -> completed.
            ev(
                EventKind::NodeStarted,
                Some("interactive"),
                Some(1),
                "2026-02-01T00:04:00.000Z",
                None,
            ),
            ev(
                EventKind::NodeAwaitingUser,
                Some("interactive"),
                Some(1),
                "2026-02-01T00:04:01.000Z",
                None,
            ),
            ev(
                EventKind::NodeCompleted,
                Some("interactive"),
                Some(1),
                "2026-02-01T00:04:02.000Z",
                None,
            ),
            // switch routing -> synthetic completed node + switch_state.
            ev(
                EventKind::SwitchRouted,
                Some("sw"),
                Some(1),
                "2026-02-01T00:05:00.000Z",
                Some(serde_json::json!({ "node_id": "sw", "chosen_branch": "pass" })),
            ),
            // merge resolver: conflict -> started -> completed.
            ev(
                EventKind::MergeConflictDetected,
                Some("worker"),
                Some(2),
                "2026-02-01T00:06:00.000Z",
                Some(serde_json::json!({ "reason": "conflict merging worker" })),
            ),
            ev(
                EventKind::MergeResolverStarted,
                None,
                None,
                "2026-02-01T00:06:01.000Z",
                Some(serde_json::json!({
                    "conflicting_node_id": "worker",
                    "iter": 2,
                    "session_name": "pdo-run-golden-__merge_resolver__-iter-2"
                })),
            ),
            ev(
                EventKind::MergeResolverCompleted,
                None,
                None,
                "2026-02-01T00:06:02.000Z",
                None,
            ),
            // passive pipeline events (informational / terminal-safe).
            ev(
                EventKind::PipelineLint,
                None,
                None,
                "2026-02-01T00:07:00.000Z",
                None,
            ),
            ev(
                EventKind::PipelineModified,
                None,
                None,
                "2026-02-01T00:07:01.000Z",
                None,
            ),
            // pause/resume round-trip mid-run.
            ev(
                EventKind::RunPaused,
                None,
                None,
                "2026-02-01T00:08:00.000Z",
                None,
            ),
            ev(
                EventKind::RunResumed,
                None,
                None,
                "2026-02-01T00:08:01.000Z",
                None,
            ),
            // command dispatcher: end_region (creates a closed region2 loop
            // state), resume_run (no-op on a Running run), unknown (no-op).
            ev(
                EventKind::CommandIssued,
                None,
                None,
                "2026-02-01T00:09:00.000Z",
                Some(serde_json::json!({ "command": "end_region", "region_id": "region2" })),
            ),
            ev(
                EventKind::CommandIssued,
                None,
                None,
                "2026-02-01T00:09:01.000Z",
                Some(serde_json::json!({ "command": "resume_run" })),
            ),
            ev(
                EventKind::CommandIssued,
                None,
                None,
                "2026-02-01T00:09:02.000Z",
                Some(serde_json::json!({ "command": "totally_unknown" })),
            ),
            // rename then terminal completion.
            ev(
                EventKind::RunRenamed,
                None,
                None,
                "2026-02-01T00:10:00.000Z",
                Some(serde_json::json!({ "name": "Golden Run (final)" })),
            ),
            ev(
                EventKind::RunCompleted,
                None,
                None,
                "2026-02-01T00:11:00.000Z",
                None,
            ),
        ]
    }

    /// Golden characterization (#238, AC#3): the full projected `RunState` for a
    /// representative event log, pinned byte-for-byte across the per-concern
    /// decomposition. We compare `serde_json::to_value(&state)` (a `BTreeMap`-
    /// backed, sorted-key `Value` — `serde_json` has no `preserve_order` here, so
    /// `HashMap` iteration order cannot flake the comparison) against an inline
    /// expected literal captured against the pre-refactor monolith. If this
    /// snapshot ever changes, the projection's behavior changed — investigate
    /// rather than re-baseline. The expected literal is intentionally exhaustive
    /// (every concern's contribution to the state is present) so that any
    /// per-applier regression surfaces here.
    #[test]
    fn projection_golden() {
        let state = project(&golden_event_log()).unwrap();
        let actual = serde_json::to_value(&state).unwrap();
        let expected = serde_json::json!({
            "completed_at": "2026-02-01T00:11:00.000Z",
            "edges": [
                { "source_node": "start", "source_port": "out", "target_node": "planner", "target_port": "task" },
                { "source_node": "planner", "source_port": "out", "target_node": "worker", "target_port": "task" },
                { "source_node": "worker", "source_port": "out", "target_node": "end", "target_port": "task" }
            ],
            "end_node": {
                "id": "end",
                "ports": [
                    { "fired_at": "2026-02-01T00:11:00.000Z", "port_name": "result", "reason": null, "status": "received" }
                ]
            },
            "foreach_states": {
                "fe1": { "break_received": true, "done": true, "foreach_node_id": "fe1", "total_items": 2 },
                "fe2": { "break_received": false, "done": true, "foreach_node_id": "fe2", "total_items": 0 }
            },
            "collection_states": {
                // #453: `fan1`'s CollectionStarted payload predates `members`
                // (it carries `entry` only) — the projection falls back to the
                // entry alone, which is the whole region for a single-member
                // collection. `fan2` never fanned out (CollectionEmpty), so its
                // shape is unknown and both fields stay empty.
                "fan1": { "done": true, "region_id": "fan1", "total_items": 2, "entry": "worker", "members": ["worker"] },
                "fan2": { "done": true, "region_id": "fan2", "total_items": 0, "entry": "", "members": [] }
            },
            "input": "exercise every concern",
            "loop_states": {
                "region1": { "break_received": true, "current_iter": 2, "done": true, "loop_node_id": "region1", "max_iter": 3 },
                "region2": { "break_received": false, "current_iter": 1, "done": true, "loop_node_id": "region2", "max_iter": 0 }
            },
            "name": "Golden Run (final)",
            // The golden log's `PortBrief`s still carry their retired `side`: it
            // reads back without error and is dropped.
            "node_defs": [
                { "id": "start", "inputs": [], "node_type": "start", "outputs": [ { "name": "user_prompt" } ], "view_x": null, "view_y": null },
                { "id": "end", "inputs": [ { "name": "result" } ], "node_type": "end", "outputs": [], "view_x": null, "view_y": null },
                { "id": "planner", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null },
                { "id": "worker", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null },
                { "id": "auto", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null },
                { "id": "stopped", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null },
                { "id": "stale", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null },
                { "id": "temp", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null },
                { "id": "interactive", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null },
                { "id": "sw", "inputs": [ { "name": "task" } ], "node_type": "agent", "isolated_worktree": false, "outputs": [ { "name": "out" } ], "view_x": null, "view_y": null }
            ],
            "nodes": {
                "auto": {
                    "completed_at": "2026-02-01T00:03:01.000Z", "failure_reason": null, "frontmatter_retries": 0, "iter": 1,
                    "iterations": [ { "completed_at": "2026-02-01T00:03:01.000Z", "iter": 1, "started_at": "2026-02-01T00:03:00.000Z", "status": "completed" } ],
                    "node_id": "auto", "started_at": "2026-02-01T00:03:00.000Z", "status": "completed"
                },
                "interactive": {
                    "completed_at": "2026-02-01T00:04:02.000Z", "failure_reason": null, "frontmatter_retries": 0, "iter": 1,
                    "iterations": [ { "completed_at": "2026-02-01T00:04:02.000Z", "iter": 1, "started_at": "2026-02-01T00:04:00.000Z", "status": "completed" } ],
                    "node_id": "interactive", "started_at": "2026-02-01T00:04:00.000Z", "status": "completed"
                },
                "planner": {
                    "completed_at": "2026-02-01T00:01:03.000Z", "failure_reason": null, "frontmatter_retries": 1, "iter": 1,
                    "iterations": [ { "completed_at": "2026-02-01T00:01:03.000Z", "iter": 1, "started_at": "2026-02-01T00:01:01.000Z", "status": "completed" } ],
                    "node_id": "planner", "started_at": "2026-02-01T00:01:01.000Z", "status": "completed"
                },
                "stale": {
                    "completed_at": null, "failure_reason": null, "frontmatter_retries": 0, "iter": 1,
                    "iterations": [ { "completed_at": null, "iter": 1, "started_at": "2026-02-01T00:03:04.000Z", "status": "stale" } ],
                    "node_id": "stale", "started_at": "2026-02-01T00:03:04.000Z", "status": "stale"
                },
                "stopped": {
                    "completed_at": "2026-02-01T00:03:03.000Z", "failure_reason": "user killed it", "frontmatter_retries": 0, "iter": 1,
                    "iterations": [ { "completed_at": "2026-02-01T00:03:03.000Z", "iter": 1, "started_at": "2026-02-01T00:03:02.000Z", "status": "stopped" } ],
                    "node_id": "stopped", "started_at": "2026-02-01T00:03:02.000Z", "status": "stopped"
                },
                "sw": {
                    "completed_at": "2026-02-01T00:05:00.000Z", "failure_reason": null, "frontmatter_retries": 0, "iter": 1,
                    "iterations": [ { "completed_at": "2026-02-01T00:05:00.000Z", "iter": 1, "started_at": "2026-02-01T00:05:00.000Z", "status": "completed" } ],
                    "node_id": "sw", "started_at": "2026-02-01T00:05:00.000Z", "status": "completed"
                },
                // #490: `worker` failed iter 1 on a frontmatter mismatch, then
                // succeeded on iter 2. It carries NO `frontmatter_violations` any
                // more — `NodeStarted` purges the evidence vectors, so a green node
                // no longer shows the violations of the attempt it recovered from.
                // This is the ONE justified edit to this golden: `missing_outputs`
                // is `skip_serializing_if`-empty everywhere, so every other byte is
                // unchanged — which is the wire-compatibility proof.
                "worker": {
                    "completed_at": "2026-02-01T00:02:03.000Z", "failure_reason": null, "frontmatter_retries": 0,
                    "iter": 2,
                    "iterations": [
                        { "completed_at": "2026-02-01T00:02:01.000Z", "iter": 1, "started_at": "2026-02-01T00:02:00.000Z", "status": "failed" },
                        { "completed_at": "2026-02-01T00:02:03.000Z", "iter": 2, "started_at": "2026-02-01T00:02:02.000Z", "status": "completed" }
                    ],
                    "node_id": "worker", "started_at": "2026-02-01T00:02:02.000Z", "status": "completed"
                }
            },
            "pipeline_id": "lib-golden-pipe",
            "pipeline_name": "golden-pipe",
            "run_id": "run-golden",
            "sessions_spawned": 8,
            "source_branch": "main",
            "start_node": {
                "input_files": [],
                "input_images": [ "screenshot.png" ],
                "input_path": "_input/output.md",
                "started_at": "2026-02-01T00:00:00.000Z",
                "target_node_ids": [ "planner" ]
            },
            "started_at": "2026-02-01T00:00:00.000Z",
            "status": "completed",
            "switch_states": {
                "sw": { "chosen_branch": "pass", "evaluated_at": "2026-02-01T00:05:00.000Z", "switch_node_id": "sw" }
            },
            "target_repo": "Loulen/PDO-v2",
            "triggered_by": "trigger-7",
            "sandbox": "off"
        });
        assert_eq!(actual, expected);
    }

    // Each sub-applier folds one event into a bare `RunState` in isolation — no
    // full run, no `RunStarted` bootstrap — proving the decomposition is
    // independently unit-testable as the issue requires.

    #[test]
    fn apply_loop_event_accounts_a_lap_without_a_full_run() {
        // AC#2's named example: loop-lap accounting without a full run. Fold a
        // single `LoopIterStarted` into a bare state and assert the loop_state,
        // then close it with `LoopDone` — all with no surrounding run.
        let mut state = RunState::new("r".into(), String::new());
        apply_loop_event(
            &mut state,
            &make_event_with_payload(
                EventKind::LoopIterStarted,
                None,
                serde_json::json!({ "loop_node_id": "L", "iter": 3, "max_iter": 5 }),
            ),
        );
        let ls = &state.loop_states["L"];
        assert_eq!(ls.current_iter, 3);
        assert_eq!(ls.max_iter, 5);
        assert!(!ls.done);

        apply_loop_event(
            &mut state,
            &make_event_with_payload(
                EventKind::LoopDone,
                None,
                serde_json::json!({ "loop_node_id": "L" }),
            ),
        );
        assert!(state.loop_states["L"].done);
    }

    #[test]
    fn apply_node_event_opens_an_iteration_in_isolation() {
        let mut state = RunState::new("r".into(), String::new());
        apply_node_event(
            &mut state,
            &make_event(EventKind::NodeStarted, Some("n"), Some(1)),
        );
        assert_eq!(state.nodes["n"].status, NodeStatus::Running);
        assert_eq!(state.sessions_spawned, 1);
        assert_eq!(state.nodes["n"].iterations.len(), 1);
    }

    #[test]
    fn apply_foreach_event_tracks_total_items_in_isolation() {
        let mut state = RunState::new("r".into(), String::new());
        apply_foreach_event(
            &mut state,
            &make_event_with_payload(
                EventKind::ForEachStarted,
                None,
                serde_json::json!({ "foreach_node_id": "fe", "total_items": 4 }),
            ),
        );
        assert_eq!(state.foreach_states["fe"].total_items, 4);
        assert!(!state.foreach_states["fe"].done);
    }

    #[test]
    fn apply_command_event_end_region_closes_region_in_isolation() {
        let mut state = RunState::new("r".into(), String::new());
        apply_command_event(
            &mut state,
            &make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "end_region", "region_id": "R" }),
            ),
        );
        assert!(state.loop_states["R"].done);
    }

    #[test]
    fn set_region_max_iter_folds_an_absolute_override_last_write_wins() {
        // #600: `set_region_max_iter` is absolute and last-write-wins (unlike the
        // additive `bump_region`), keyed by region id.
        let mut state = RunState::new("r".into(), String::new());
        apply_command_event(
            &mut state,
            &make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "set_region_max_iter", "region_id": "R", "max_iter": 8 }),
            ),
        );
        assert_eq!(state.region_max_iter_overrides.get("R"), Some(&8));
        apply_command_event(
            &mut state,
            &make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "set_region_max_iter", "region_id": "R", "max_iter": 3 }),
            ),
        );
        assert_eq!(
            state.region_max_iter_overrides.get("R"),
            Some(&3),
            "last write wins, not accumulated"
        );
    }

    #[test]
    fn set_region_max_iter_ignores_a_non_positive_cap() {
        let mut state = RunState::new("r".into(), String::new());
        apply_command_event(
            &mut state,
            &make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "set_region_max_iter", "region_id": "R", "max_iter": 0 }),
            ),
        );
        assert!(state.region_max_iter_overrides.is_empty());
    }

    fn fold_cost_cap(state: &mut RunState, value: serde_json::Value) {
        apply_command_event(
            state,
            &make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "set_region_max_cost", "region_id": "R", "max_cost_usd": value }),
            ),
        );
    }

    #[test]
    fn set_region_max_cost_folds_an_absolute_override_last_write_wins_and_null_removes() {
        let mut state = RunState::new("r".into(), String::new());
        fold_cost_cap(&mut state, serde_json::json!(8.0));
        assert_eq!(state.region_max_cost_overrides.get("R"), Some(&Some(8.0)));
        fold_cost_cap(&mut state, serde_json::json!(4));
        assert_eq!(
            state.region_max_cost_overrides.get("R"),
            Some(&Some(4.0)),
            "last write wins, not accumulated; no floor"
        );
        fold_cost_cap(&mut state, serde_json::Value::Null);
        assert_eq!(
            state.region_max_cost_overrides.get("R"),
            Some(&None),
            "null removes the cap, and the removal is kept"
        );
    }

    #[test]
    fn set_region_max_cost_ignores_a_non_positive_or_non_numeric_cap() {
        let mut state = RunState::new("r".into(), String::new());
        for bad in [
            serde_json::json!(0),
            serde_json::json!(-1.5),
            serde_json::json!("five"),
        ] {
            fold_cost_cap(&mut state, bad);
        }
        assert!(state.region_max_cost_overrides.is_empty());
    }

    #[test]
    fn a_runs_cost_cap_overrides_are_absent_on_the_wire_until_one_is_set() {
        let mut state = RunState::new("r".into(), String::new());
        let wire = serde_json::to_value(&state).unwrap();
        assert!(wire.get("region_max_cost_overrides").is_none(), "{wire}");
        fold_cost_cap(&mut state, serde_json::Value::Null);
        let wire = serde_json::to_value(&state).unwrap();
        assert_eq!(
            wire["region_max_cost_overrides"],
            serde_json::json!({ "R": null })
        );
    }

    #[test]
    fn force_route_folds_a_forced_target_keyed_by_source() {
        // #600: a `force_route` is keyed by its source (node OR region id) → target.
        let mut state = RunState::new("r".into(), String::new());
        apply_command_event(
            &mut state,
            &make_event_with_payload(
                EventKind::CommandIssued,
                None,
                serde_json::json!({ "command": "force_route", "from": "rev", "target": "end" }),
            ),
        );
        assert_eq!(state.forced_routes.get("rev"), Some(&"end".to_string()));
    }

    #[test]
    fn a_skip_completion_creates_a_never_started_node_as_skipped() {
        // #600/#620: skipping a node that never started (pruned as structurally
        // unreachable) marks it satisfied — the applier creates it directly as
        // terminal, never a session-less Running window. #620: the status is
        // `Skipped` (not `Completed`), so the canvas greys the pruned node, and the
        // prune `reason` is lifted onto `skip_reason` at node level.
        let mut state = RunState::new("r".into(), String::new());
        apply_node_event(
            &mut state,
            &make_event_with_payload(
                EventKind::NodeCompleted,
                Some("orphan"),
                serde_json::json!({ "skipped": true, "reason": "unreachable" }),
            ),
        );
        assert_eq!(state.nodes["orphan"].status, NodeStatus::Skipped);
        assert_eq!(
            state.nodes["orphan"].skip_reason.as_deref(),
            Some("unreachable"),
            "the prune reason reads at node level"
        );
        assert_eq!(state.nodes["orphan"].iterations.len(), 1);
        assert_eq!(
            state.nodes["orphan"].iterations[0].status,
            NodeStatus::Skipped
        );
        // A `Skipped` node is a settled completion — it satisfies the run-completion
        // gate exactly like `Completed`, so the run can still terminate.
        assert!(
            state.all_nodes_completed(&["orphan".into()]),
            "a pruned node counts as done for run completion"
        );
    }

    #[test]
    fn only_the_reachability_sweep_prunes_a_node_and_its_restart_revives_it() {
        // ADR-0082: the sweep's skip (`auto_skip_unreachable`) prunes the node —
        // dead for routing. The operator's skip of a never-started node
        // (`skip_node`) settles it as if it had run: `Skipped`, not pruned.
        let mut state = RunState::new("r".into(), String::new());
        apply_node_event(
            &mut state,
            &make_event_with_payload(
                EventKind::NodeCompleted,
                Some("untaken"),
                serde_json::json!({
                    "source": "auto_skip_unreachable", "skipped": true, "reason": "unreachable"
                }),
            ),
        );
        apply_node_event(
            &mut state,
            &make_event_with_payload(
                EventKind::NodeCompleted,
                Some("operator"),
                serde_json::json!({
                    "source": "skip_node", "skipped": true,
                    "reason": "skipped locally by operator"
                }),
            ),
        );
        assert_eq!(state.nodes["untaken"].status, NodeStatus::Skipped);
        assert!(state.is_pruned("untaken"));
        assert_eq!(state.nodes["operator"].status, NodeStatus::Skipped);
        assert!(!state.is_pruned("operator"));
        assert!(
            serde_json::to_value(&state.nodes["operator"])
                .unwrap()
                .get("pruned")
                .is_none(),
            "absent from the wire when false"
        );

        // Two sweeps that raced past the guard append the same prune twice:
        // the duplicate leaves the node pruned and `Skipped`.
        apply_node_event(
            &mut state,
            &make_event_with_payload(
                EventKind::NodeCompleted,
                Some("untaken"),
                serde_json::json!({
                    "source": "auto_skip_unreachable", "skipped": true, "reason": "unreachable"
                }),
            ),
        );
        assert_eq!(state.nodes["untaken"].status, NodeStatus::Skipped);
        assert!(state.is_pruned("untaken"));

        // The ▶ of the pruned node runs its branch as if it was taken.
        apply_node_event(
            &mut state,
            &make_event(EventKind::NodeStarted, Some("untaken"), Some(2)),
        );
        assert!(!state.is_pruned("untaken"));
    }

    /// One event of `worker`, on `iter`.
    fn on_worker(kind: EventKind, iter: i64, payload: serde_json::Value) -> Event {
        let mut event = make_event(kind, Some("worker"), Some(iter));
        event.payload = Some(payload);
        event
    }

    fn operator_skip_of(iter: i64) -> Event {
        on_worker(
            EventKind::NodeCompleted,
            iter,
            serde_json::json!({
                "source": "skip_node", "skipped": true,
                "reason": "skipped locally by operator"
            }),
        )
    }

    /// A Run whose log holds `events`, all of `worker`.
    fn run_of_worker(events: Vec<Event>) -> RunState {
        let mut log = vec![make_event_with_payload(
            EventKind::RunStarted,
            None,
            serde_json::json!({ "pipeline_name": "p" }),
        )];
        log.extend(events);
        project(&log).unwrap()
    }

    /// `worker` fanned out over two laps, both started.
    fn two_laps_started() -> Vec<Event> {
        let none = || serde_json::json!({});
        vec![
            make_event_with_payload(
                EventKind::CollectionStarted,
                None,
                serde_json::json!({
                    "region_id": "fan", "entry": "worker", "members": ["worker"],
                    "total_items": 2, "items": ["a", "b"]
                }),
            ),
            on_worker(EventKind::NodeStarted, 1, none()),
            on_worker(EventKind::NodeStarted, 2, none()),
        ]
    }

    fn laps(run: &RunState) -> Vec<(i64, NodeStatus)> {
        run.nodes["worker"]
            .iterations
            .iter()
            .map(|it| (it.iter, it.status.clone()))
            .collect()
    }

    #[test]
    fn the_operator_skip_of_an_ended_iteration_reads_skipped_with_its_reason() {
        for ended in [EventKind::NodeStopped, EventKind::NodeInterrupted] {
            let run = run_of_worker(vec![
                on_worker(EventKind::NodeStarted, 1, serde_json::json!({})),
                on_worker(
                    ended.clone(),
                    1,
                    serde_json::json!({ "reason": "why it ended", "missing": ["out"] }),
                ),
                operator_skip_of(1),
            ]);
            let node = &run.nodes["worker"];
            assert_eq!(node.status, NodeStatus::Skipped, "{ended:?}");
            assert_eq!(laps(&run), [(1, NodeStatus::Skipped)]);
            assert_eq!(
                node.skip_reason.as_deref(),
                Some("skipped locally by operator")
            );
            assert_eq!(node.failure_reason, None);
            assert!(node.missing_outputs.is_empty());
            assert!(node.completed_at.is_some());
            assert!(!run.is_pruned("worker"));
            assert_eq!(run.status, RunStatus::Running);
        }
    }

    #[test]
    fn the_operator_skip_of_a_node_interrupted_before_it_started_opens_its_iteration() {
        let mut log = vec![
            on_worker(
                EventKind::NodeInterrupted,
                1,
                serde_json::json!({ "reason": "spawn_aborted: no binary" }),
            ),
            operator_skip_of(1),
        ];
        let run = run_of_worker(log.clone());
        assert_eq!(run.nodes["worker"].status, NodeStatus::Skipped);
        assert_eq!(laps(&run), [(1, NodeStatus::Skipped)]);

        // The same skip again is a duplicate, for the guard and the replay.
        assert!(matches!(
            crate::domain::transition_guard::validate_transition(Some(&run), &operator_skip_of(1)),
            crate::domain::transition_guard::Verdict::NoOp { .. }
        ));
        log.push(operator_skip_of(1));
        assert_eq!(laps(&run_of_worker(log)), [(1, NodeStatus::Skipped)]);
    }

    #[test]
    fn the_operator_skip_of_a_stopped_lap_counts_beside_a_completed_one() {
        let mut log = two_laps_started();
        log.extend([
            on_worker(EventKind::NodeStopped, 2, serde_json::json!({})),
            on_worker(EventKind::NodeCompleted, 1, serde_json::json!({})),
        ]);
        assert_eq!(
            run_of_worker(log.clone()).nodes["worker"].status,
            NodeStatus::Completed,
            "the last lap to complete gives the node its status"
        );
        log.push(operator_skip_of(2));
        assert_eq!(
            laps(&run_of_worker(log)),
            [(1, NodeStatus::Completed), (2, NodeStatus::Skipped)]
        );
    }

    #[test]
    fn a_lap_completed_after_another_was_skipped_leaves_no_skip_reason() {
        let mut log = two_laps_started();
        log.extend([
            on_worker(EventKind::NodeStopped, 2, serde_json::json!({})),
            operator_skip_of(2),
            on_worker(EventKind::NodeCompleted, 1, serde_json::json!({})),
        ]);
        let run = run_of_worker(log);
        assert_eq!(run.nodes["worker"].status, NodeStatus::Completed);
        assert_eq!(run.nodes["worker"].skip_reason, None);
    }

    #[test]
    fn the_operator_skip_of_one_interrupted_lap_leaves_the_run_waiting_for_the_other() {
        let interrupted = |iter| {
            on_worker(
                EventKind::NodeInterrupted,
                iter,
                serde_json::json!({ "reason": "boot_recovery: its session is gone" }),
            )
        };
        for (first, second) in [(1, 2), (2, 1)] {
            let mut log = two_laps_started();
            log.extend([interrupted(1), interrupted(2), operator_skip_of(first)]);
            let run = run_of_worker(log.clone());
            assert_eq!(run.status, RunStatus::AwaitingUser, "lap {second} is dead");
            assert_eq!(run.awaiting_reason_code.as_deref(), Some("boot_recovery"));

            log.push(operator_skip_of(second));
            let run = run_of_worker(log);
            assert_eq!(run.status, RunStatus::Running);
            assert_eq!(run.nodes["worker"].status, NodeStatus::Skipped);
        }
    }

    #[test]
    fn the_operator_skip_of_an_old_iteration_leaves_the_node_on_its_current_one() {
        // The Start of a stopped node opens its next iteration.
        let run = run_of_worker(vec![
            on_worker(EventKind::NodeStarted, 1, serde_json::json!({})),
            on_worker(EventKind::NodeStopped, 1, serde_json::json!({})),
            on_worker(EventKind::NodeStarted, 2, serde_json::json!({})),
            operator_skip_of(1),
        ]);
        assert_eq!(run.nodes["worker"].status, NodeStatus::Running);
        assert_eq!(
            laps(&run),
            [(1, NodeStatus::Skipped), (2, NodeStatus::Running)]
        );
    }

    #[test]
    fn the_operator_skip_of_a_failed_or_a_running_node_still_reads_completed() {
        for failed in [true, false] {
            let mut log = vec![on_worker(EventKind::NodeStarted, 1, serde_json::json!({}))];
            if failed {
                log.push(on_worker(EventKind::NodeFailed, 1, serde_json::json!({})));
            }
            log.push(operator_skip_of(1));
            let run = run_of_worker(log);
            assert_eq!(run.nodes["worker"].status, NodeStatus::Completed);
            assert_eq!(laps(&run), [(1, NodeStatus::Completed)]);
            assert_eq!(run.nodes["worker"].skip_reason, None);
        }
    }

    #[test]
    fn a_plain_completion_of_a_never_started_node_is_a_projection_noop() {
        // Without the skip marker, a stray NodeCompleted for an absent node stays a
        // no-op (the transition guard rejects it upstream; this proves the applier
        // does not silently materialise phantom Completed nodes).
        let mut state = RunState::new("r".into(), String::new());
        apply_node_event(
            &mut state,
            &make_event(EventKind::NodeCompleted, Some("ghost"), Some(1)),
        );
        assert!(!state.nodes.contains_key("ghost"));
    }

    #[test]
    fn apply_merge_event_projects_nothing_for_the_retired_resolver() {
        // ADR-0082: the events stay readable, and move no state.
        let mut state = RunState::new("r".into(), String::new());
        apply_merge_event(
            &mut state,
            &make_event_with_payload(
                EventKind::MergeResolverStarted,
                None,
                serde_json::json!({ "conflicting_node_id": "x", "iter": 1 }),
            ),
        );
        apply_merge_event(
            &mut state,
            &make_event(EventKind::MergeResolverCompleted, None, None),
        );
        assert!(state.nodes.is_empty());
        assert_eq!(state.status, RunStatus::Running);
    }

    #[test]
    fn appliers_never_panic_on_a_misrouted_kind() {
        // D5 hard rule: an applier must never panic, even if handed a kind it
        // does not own — its inner match's `_ => {}` swallows it. `project()`
        // relies on this never crashing, because it also runs inside
        // `append_event` before the transition guard. Here `apply_run_event` is
        // handed a `NodeStarted` (owned by `apply_node_event`): it must no-op.
        let mut state = RunState::new("r".into(), String::new());
        apply_run_event(
            &mut state,
            &make_event(EventKind::NodeStarted, Some("n"), Some(1)),
        );
        assert!(state.nodes.is_empty(), "misrouted kind must be a no-op");
        assert_eq!(state.status, RunStatus::Running);
    }

    /// `IterationInfo::waited_ms`: the closed declared waits of each iteration,
    /// projected with the rule Stats › Performance uses.
    mod waited_ms {
        use super::*;
        use crate::domain::declared_wait::declared_waits;
        use pretty_assertions::assert_eq;

        fn at(kind: EventKind, iter: i64, minute: u32) -> Event {
            make_event_ts(
                kind,
                Some("n"),
                Some(iter),
                &format!("2026-01-01T00:{minute:02}:00.000Z"),
            )
        }

        fn awaiting(iter: i64, minute: u32, cause: &str) -> Event {
            let mut event = at(EventKind::NodeAwaitingUser, iter, minute);
            event.payload = Some(serde_json::json!({ "cause": cause }));
            event
        }

        fn project_node(body: Vec<Event>) -> NodeState {
            let mut events = vec![make_event_with_payload(
                EventKind::RunStarted,
                None,
                serde_json::json!({ "pipeline_name": "test" }),
            )];
            events.extend(body);
            project(&events).unwrap().nodes["n"].clone()
        }

        fn waited(node: &NodeState, iter: i64) -> i64 {
            node.iterations
                .iter()
                .find(|i| i.iter == iter)
                .expect("iteration projected")
                .waited_ms
        }

        const MINUTE: i64 = 60_000;

        #[test]
        fn a_single_declared_wait_is_counted() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 2, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 5),
                at(EventKind::NodeCompleted, 1, 9),
            ]);
            assert_eq!(waited(&node, 1), 3 * MINUTE);
        }

        #[test]
        fn several_waits_add_up_and_a_refreshed_question_is_the_same_wait() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 3),
                awaiting(1, 4, AWAITING_CAUSE_DECLARED),
                awaiting(1, 5, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 8),
                at(EventKind::NodeCompleted, 1, 10),
            ]);
            assert_eq!(waited(&node, 1), 6 * MINUTE);
        }

        #[test]
        fn completion_not_released_counts_until_the_release() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 2, AWAITING_CAUSE_COMPLETION_NOT_RELEASED),
                at(EventKind::NodeCompletionReleased, 1, 6),
                at(EventKind::NodeCompleted, 1, 7),
            ]);
            assert_eq!(waited(&node, 1), 4 * MINUTE);
        }

        #[test]
        fn a_wait_closed_by_a_terminal_event_counts() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 2, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeStopped, 1, 7),
            ]);
            assert_eq!(waited(&node, 1), 5 * MINUTE);
        }

        #[test]
        fn children_pending_is_not_a_wait() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, "children_pending"),
                at(EventKind::NodeResumed, 1, 8),
                at(EventKind::NodeCompleted, 1, 9),
            ]);
            assert_eq!(waited(&node, 1), 0);
        }

        #[test]
        fn each_iteration_has_its_own_waits() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 3),
                at(EventKind::NodeCompleted, 1, 4),
                at(EventKind::NodeStarted, 2, 5),
                awaiting(2, 6, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 2, 7),
                at(EventKind::NodeCompleted, 2, 8),
            ]);
            assert_eq!(waited(&node, 1), 2 * MINUTE);
            assert_eq!(waited(&node, 2), MINUTE);
        }

        #[test]
        fn a_restart_on_the_same_iteration_resets_its_waits() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 4),
                at(EventKind::NodeStopped, 1, 5),
                at(EventKind::NodeStarted, 1, 6),
                at(EventKind::NodeCompleted, 1, 9),
            ]);
            assert_eq!(waited(&node, 1), 0);
        }

        #[test]
        fn a_session_back_with_its_runner_keeps_its_start_and_its_waits() {
            let clock = |kind, clock: &str| {
                make_event_ts(
                    kind,
                    Some("n"),
                    Some(1),
                    &format!("2026-01-01T{clock}:00.000Z"),
                )
            };
            let declared = |at: &str| {
                let mut event = clock(EventKind::NodeAwaitingUser, at);
                event.payload = Some(serde_json::json!({ "cause": AWAITING_CAUSE_DECLARED }));
                event
            };
            let mut back = clock(EventKind::NodeStarted, "11:05");
            back.payload = Some(serde_json::json!({ "attempt": 1, "back": true }));
            let node = project_node(vec![
                clock(EventKind::NodeStarted, "10:00"),
                declared("10:10"),
                clock(EventKind::NodeResumed, "10:30"),
                clock(EventKind::NodeInterrupted, "11:00"),
                back,
                declared("11:10"),
                clock(EventKind::NodeResumed, "11:12"),
                clock(EventKind::NodeCompleted, "11:20"),
            ]);
            assert_eq!(
                node.iterations[0].started_at.as_deref(),
                Some("2026-01-01T10:00:00.000Z")
            );
            assert_eq!(waited(&node, 1), 22 * MINUTE);
        }

        #[test]
        fn an_open_wait_is_not_counted() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 2),
                awaiting(1, 3, AWAITING_CAUSE_DECLARED),
            ]);
            assert_eq!(node.status, NodeStatus::AwaitingUser);
            assert_eq!(waited(&node, 1), MINUTE);
        }

        #[test]
        fn the_open_wait_starts_at_its_first_marker() {
            // A refreshed question is the same wait: `awaiting.since` moves,
            // the open wait does not.
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                awaiting(1, 5, AWAITING_CAUSE_DECLARED),
            ]);
            assert_eq!(
                node.iterations[0].open_wait_since.as_deref(),
                Some("2026-01-01T00:01:00.000Z")
            );
        }

        #[test]
        fn no_open_wait_once_lifted_nor_for_children_pending() {
            let lifted = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 2),
            ]);
            assert_eq!(lifted.iterations[0].open_wait_since, None);
            let orchestrating = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, "children_pending"),
            ]);
            assert_eq!(orchestrating.iterations[0].open_wait_since, None);
        }

        #[test]
        fn waited_ms_is_on_the_wire_only_when_there_was_a_wait() {
            let node = project_node(vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 2),
                at(EventKind::NodeStarted, 2, 3),
            ]);
            let waited = serde_json::to_value(&node.iterations[0]).unwrap();
            assert_eq!(waited["waited_ms"], MINUTE);
            let never_waited = serde_json::to_value(&node.iterations[1]).unwrap();
            assert!(never_waited.get("waited_ms").is_none());
            let legacy: IterationInfo = serde_json::from_value(serde_json::json!({
                "iter": 1, "status": "running", "started_at": null, "completed_at": null
            }))
            .unwrap();
            assert_eq!(legacy.waited_ms, 0);
        }

        #[test]
        fn the_projection_agrees_with_the_shared_rule() {
            let events = vec![
                at(EventKind::NodeStarted, 1, 0),
                awaiting(1, 1, AWAITING_CAUSE_DECLARED),
                at(EventKind::NodeResumed, 1, 4),
                at(EventKind::NodeCompleted, 1, 6),
            ];
            let node = project_node(events.clone());
            let rule = declared_waits(&events);
            assert_eq!(waited(&node, 1) as f64, rule[&("n".to_string(), 1)]);
        }
    }
}
