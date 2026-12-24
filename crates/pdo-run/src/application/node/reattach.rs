//! Re-attach an interrupted node's session in place (ADR-0049 §3).

use tracing::warn;

use crate::application::admission_count::count_global_live_sessions_excluding;
use crate::application::events::append_event;
use crate::application::node::launch::find_launch_effort;
use crate::application::node::launch::find_launch_harness;
use crate::application::node::launch::find_launch_node_started_payload;
use crate::application::node::launch::find_launch_session_id;
use crate::application::node::launch::find_node_type;
use crate::application::node::launch::node_run_isolation;
use crate::application::sandbox as run_sandbox;
use crate::application::settings::stored_autocomplete_turn_end;
use crate::application::settings::stored_session_cap;
use crate::domain::admission;
use crate::domain::{event, state};
use crate::Runs;
use pdo_runner::domain::contract::{ResumeCommand, SandboxSpec};
use pdo_session::domain::pane::ReattachOutcome;

/// Which Tentative a resumed session runs (ADR-0050 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reentry {
    /// The Tentative it resumes, keeping its attempt: a resume in place, or
    /// on another Runner after a Mise de côté.
    SameTentative,
    /// A new Tentative of the iteration: a node resumed after the loss of its
    /// Runner (« Relaunch node », ADR-0133). The Runner stops the sessions of
    /// the earlier Tentatives before resuming, so a session an earlier one
    /// left alive (a Runner only presumed lost) is never adopted.
    NewTentative,
    /// The Tentative whose session lived on, on a provided Runner back
    /// (CORE-502): its attempt kept, its `NodeStarted` marked `back`, so its
    /// clock runs on from its first start.
    SessionBack,
}

impl Reentry {
    /// A new Tentative when the node resumes after the loss of its Runner
    /// (ADR-0050 §2), else the same.
    pub fn after_runner_loss(lost_runner: bool) -> Self {
        if lost_runner {
            Self::NewTentative
        } else {
            Self::SameTentative
        }
    }
}

/// Re-attach a node's dead-but-non-terminal session in place (ADR-0049 §3(a)).
/// `first_message` is what the resumed agent reads first, `None` for a plain
/// resume (ADR-0133: why it resumes on another Runner). `reentry` says
/// whether it re-enters its Tentative or opens the next one.
///
/// Pure of the *response* shape: it performs the resume mechanics and returns a
/// [`ReattachOutcome`] the caller renders. The caller must have already ruled out a
/// live/terminal iteration — this is only reached for the latest, non-terminal,
/// non-pending one.
#[allow(clippy::too_many_arguments)]
pub async fn reattach_node_session(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    repo_root: &std::path::Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    session_name: &str,
    first_message: Option<String>,
    reentry: Reentry,
    launch: Option<ResumedLaunch>,
) -> ReattachOutcome {
    let node_type = find_node_type(run_state, node_id).unwrap_or("agent");
    // #248 / ADR-0017: never resume a `script` node via `claude --continue`.
    if node_type == "script" {
        return ReattachOutcome::ScriptNode;
    }

    // #653: the FROZEN isolation of this iteration — re-attaching has to open the
    // directory the session actually runs in, not the one the document now names.
    let working_dir = crate::application::paths::node_working_dir(
        state,
        run_state,
        node_id,
        iter,
        node_run_isolation(events, run_state, node_id, iter),
    );
    // On a provided Runner the directory is the Runner's: an isolated node's
    // sub-worktree has no copy in the daemon's mirror, and a resume that
    // finds none there fails saying so.
    if state.runners().runner_of(run_id).is_none() && !working_dir.exists() {
        return ReattachOutcome::WorkingDirMissing;
    }

    // A resume restores the model but loses the effort level, so re-pose the level
    // the node was LAUNCHED with, and resume by the pinned session id.
    let launch_effort = find_launch_effort(events, node_id, iter);
    let launch_session_id = find_launch_session_id(events, node_id, iter);
    // Re-pose the harness FROZEN at spawn, resolved against the embedded floor merged
    // with the disk descriptor tier. A name that WAS frozen but no longer resolves
    // REFUSES — never a silent `claude` relaunch, which would run a different agent in
    // this node's worktree. A row with NO frozen harness keeps the `claude` floor.
    let launch_harness = find_launch_harness(events, node_id, iter);
    let harness_home_root = state.runner().host_home();
    let descriptor = match launch_harness.as_deref() {
        Some(name) => {
            match pdo_harness::adapters::descriptor_file::load(&harness_home_root).resolve(name) {
                Some(d) => d,
                None => {
                    return ReattachOutcome::FrozenHarnessGone {
                        harness: name.to_string(),
                    }
                }
            }
        }
        None => pdo_harness::registry::claude(),
    };
    // A harness with no resume tail cannot be re-attached (ADR-0045).
    if !descriptor.can_resume() {
        return ReattachOutcome::CannotResume;
    }
    // Re-resolve turn-end auto-completion FRESH.
    let inject_hook = stored_autocomplete_turn_end(state).await;

    // #708: the frozen harness's staging set is already on disk (filled at the first
    // spawn, marker present) — `stage_harness_set` returns its env idempotently, which
    // the re-entered container session carries. Best-effort: never block a recovery.
    let set_env = if run_state.sandbox.is_off() {
        Vec::new()
    } else {
        run_sandbox::stage_harness_set(
            state,
            run_state,
            &descriptor.name,
            crate::application::paths::sandbox_trust_root(
                repo_root,
                &crate::application::paths::run_dir(state, run_state),
            ),
        )
            .unwrap_or_else(|e| {
                warn!("reattach run {run_id} node {node_id}: staging `{}` set failed (best-effort): {e:#}", descriptor.name);
                Vec::new()
            })
    };
    // API 0.8, CORE-382: the resumed agent re-carries what the extensions
    // give its launch and the declared variables as they stand now; asked
    // once, by the caller when it had to know them first (CORE-528).
    let launch = match launch {
        Some(launch) => launch,
        None => {
            resumed_launch(
                state,
                run_state,
                (node_id, iter),
                (&working_dir, repo_root),
                (&descriptor.env, &set_env),
            )
            .await
        }
    };
    // A resurrection IS a (re)spawn: pass the admission gate and leave a
    // `NodeStarted` trace before the slower tmux relaunch.
    let key = match enter_tentative(
        state,
        events,
        run_id,
        (node_id, iter),
        reentry,
        Some(&launch),
    )
    .await
    {
        Ok(key) => key,
        Err(refused) => return refused,
    };
    // CORE-497: the turn end's wait is re-armed as the iteration was launched
    // (ADR-0007: never the current YAML); a payload without it reads not interactive.
    let launch_interactive = find_launch_node_started_payload(events, node_id, iter)
        .as_ref()
        .and_then(|p| p.get("interactive"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let command = ResumeCommand {
        key,
        session: session_name.to_string(),
        working_dir: working_dir.clone(),
        harness: Box::new(descriptor),
        effort: launch_effort,
        session_id: launch_session_id,
        // A resumed sandboxed session re-enters its container.
        sandbox: (!run_state.sandbox.is_off()).then_some(SandboxSpec { set_env }),
        turn_end_hook: inject_hook,
        interactive: launch_interactive,
        session_env: crate::application::node::extension_launch::env_pairs(&launch.env),
        message: first_message,
    };
    if let Err(e) = state.runner().resume_node(&command) {
        return ReattachOutcome::ResumeFailed {
            error: e.to_string(),
        };
    }
    // CORE-61: the resumed session is a session started again, by the Run's
    // creator.
    state
        .sessions()
        .started_named(session_name, run_state.created_by.clone());
    // CORE-400: a resumed harness may block on a dialog at start too, as a
    // launched one: on another Runner (ADR-0133), Claude Code asks again to
    // trust its managed settings, and the node stayed « Running » on it.
    state
        .dialog_watch()
        .watch(command.key, session_name, &command.harness.name);
    ReattachOutcome::Resumed
}

/// Re-enter the current Tentative of `node_id` iteration `iter`, whose
/// session lived on, on a Runner back (CORE-502): see [`enter_tentative`].
pub(crate) async fn enter_same_tentative(
    state: &Runs,
    events: &[event::Event],
    run_id: &str,
    node_id: &str,
    iter: i64,
) -> Result<(), ReattachOutcome> {
    enter_tentative(
        state,
        events,
        run_id,
        (node_id, iter),
        Reentry::SessionBack,
        None,
    )
    .await
    .map(|_| ())
}

/// Enter the Tentative `reentry` names for `node_id` iteration `iter`: pass
/// the admission gate, then append the `NodeStarted` that re-carries the
/// payload it resumes, the lock held across check-and-reserve exactly as
/// `spawn_node` orders it. The same Tentative keeps its attempt; a new one
/// records the next attempt in that payload (ADR-0050 §2), and the
/// `CLAUDE_CONFIG_DIR` of `launch`, what its session is given now (CORE-528:
/// on another Runner, it reads and writes its conversation there). `Ok`: the
/// key of the Tentative entered. `Err`: the cap is reached
/// ([`ReattachOutcome::CapReached`]) or the journal refuses the trace
/// ([`ReattachOutcome::TraceRefused`]); nothing recorded.
pub(crate) async fn enter_tentative(
    state: &Runs,
    events: &[event::Event],
    run_id: &str,
    (node_id, iter): (&str, i64),
    reentry: Reentry,
    launch: Option<&ResumedLaunch>,
) -> Result<pdo_runner::AttemptKey, ReattachOutcome> {
    let _admission = state.admission_lock.lock().await;
    // CORE-527: the cap bounds the daemon's machine only.
    let on_daemon_machine = crate::domain::projection::project(events)
        .is_none_or(|run| admission::runs_on_daemon_machine(&run));
    if on_daemon_machine {
        let cap = crate::adapters::env::configured_cap_with(stored_session_cap(state).await);
        let live = count_global_live_sessions_excluding(
            state,
            Some(admission::SlotExclusion {
                run_id,
                node_id,
                iter,
            }),
        )
        .await;
        if !admission::can_admit(live, cap) {
            return Err(ReattachOutcome::CapReached { live, cap });
        }
    }
    let mut payload = find_launch_node_started_payload(events, node_id, iter);
    let key = match reentry {
        Reentry::SameTentative => {
            crate::domain::attempt::current_key(events, run_id, node_id, iter)
        }
        Reentry::SessionBack => {
            let mut fields = match payload.take() {
                Some(serde_json::Value::Object(map)) => map,
                _ => serde_json::Map::new(),
            };
            fields.insert("back".into(), true.into());
            payload = Some(serde_json::Value::Object(fields));
            crate::domain::attempt::current_key(events, run_id, node_id, iter)
        }
        Reentry::NewTentative => {
            let attempt = crate::domain::attempt::next_attempt(events, node_id, iter);
            let mut fields = match payload.take() {
                Some(serde_json::Value::Object(map)) => map,
                _ => serde_json::Map::new(),
            };
            fields.insert("attempt".into(), attempt.into());
            if let Some(launch) = launch {
                launch.freeze_config_dir(&mut fields);
            }
            payload = Some(serde_json::Value::Object(fields));
            pdo_runner::AttemptKey::new(run_id, node_id, iter, attempt)
        }
    };
    let started = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::NodeStarted,
        node_id: Some(node_id.to_string()),
        iter: Some(iter),
        payload,
    };
    // CORE-679: a launch follows, its session en lancement from now on, as a
    // spawn's (`reserve.rs`); a session back is not launched again.
    if !matches!(reentry, Reentry::SessionBack) {
        let session = pdo_session::domain::names::node_session_name(run_id, node_id, iter);
        state.runner().expect_launch(&key, &session);
    }
    // The guard also enforces run-liveness on this append; a refusal means
    // the event log has no room for this session.
    append_event(state, &started)
        .await
        .map(|_| key)
        .map_err(|e| ReattachOutcome::TraceRefused {
            error: e.to_string(),
        })
}

/// What a resumed session is launched with (API 0.8, CORE-382): what the
/// extensions give its launch, then the declared variables it receives.
pub struct ResumedLaunch {
    pub env: pdo_kernel::extension_host::NodeContribution,
    /// The declared variables the session receives (to freeze).
    pub declared: Vec<pdo_workspace::domain::declared_env::ResolvedVar>,
}

impl ResumedLaunch {
    /// The `projects/` root of the `CLAUDE_CONFIG_DIR` the session is given,
    /// `None` for the store's own: where it reads its conversation.
    pub fn claude_root(&self) -> Option<std::path::PathBuf> {
        self.env
            .env
            .get(crate::application::node::extension_launch::CLAUDE_CONFIG_DIR)
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| std::path::PathBuf::from(dir).join("projects"))
    }

    /// The `claude_config_dir` of a new Tentative's `NodeStarted`, frozen as a
    /// launch freezes it: the one its session is given now, none when it is
    /// given none or when it is a declared secret (never the one of the Runner
    /// it left).
    fn freeze_config_dir(&self, fields: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::application::node::extension_launch::CLAUDE_CONFIG_DIR;
        let secret = self
            .declared
            .iter()
            .any(|var| var.secret && var.name == CLAUDE_CONFIG_DIR);
        match self.env.env.get(CLAUDE_CONFIG_DIR) {
            Some(dir) if !secret => {
                fields.insert("claude_config_dir".into(), dir.clone().into());
            }
            _ => {
                fields.remove("claude_config_dir");
            }
        }
    }
}

/// Variables of a session's launch, as `(name, value)`.
type Vars<'a> = &'a [(String, String)];

/// What the resumed session of `(node_id, iter)`, working in `working_dir`,
/// is launched with: the extensions' contribution, then the declared
/// variables as they stand now, but those its harness (`harness_env`) or its
/// sandbox (`set_env`) set.
pub(crate) async fn resumed_launch(
    state: &Runs,
    run_state: &state::RunState,
    (node_id, iter): (&str, i64),
    (working_dir, repo_root): (&std::path::Path, &std::path::Path),
    (harness_env, set_env): (Vars<'_>, Vars<'_>),
) -> ResumedLaunch {
    use crate::application::node::declared_env::{apply, session_names, DeclaredLayers};
    let mut env = crate::application::node::extension_launch::contribution(
        state,
        run_state,
        node_id,
        iter,
        pdo_extension_api::NodeKind::Agent,
    )
    .await;
    let pipeline_path = crate::application::paths::resolve_run_pipeline_path(state, run_state);
    let layers = DeclaredLayers::read(state, run_state, node_id, &pipeline_path).await;
    let resolved = layers.resolve(&run_state.run_id, node_id, iter, working_dir, repo_root);
    let taken = session_names(Some(harness_env), false, set_env);
    let declared = apply(&mut env, &resolved, run_state, &taken);
    ResumedLaunch { env, declared }
}

#[cfg(test)]
mod tests {
    use super::Reentry;

    #[test]
    fn a_new_tentative_records_the_config_dir_its_session_is_given_now() {
        use super::ResumedLaunch;
        use pdo_kernel::extension_host::NodeContribution;
        let dir = crate::application::node::extension_launch::CLAUDE_CONFIG_DIR;
        let mut fields = serde_json::Map::new();
        fields.insert("claude_config_dir".into(), "/runner-a/profile".into());
        let mut env = NodeContribution::default();
        env.env
            .insert(dir.to_string(), "/daemon/profile".to_string());
        let launch = ResumedLaunch {
            env,
            declared: Vec::new(),
        };
        assert_eq!(
            launch.claude_root(),
            Some(std::path::PathBuf::from("/daemon/profile/projects"))
        );
        launch.freeze_config_dir(&mut fields);
        assert_eq!(fields["claude_config_dir"], "/daemon/profile");
        let none = ResumedLaunch {
            env: NodeContribution::default(),
            declared: Vec::new(),
        };
        assert_eq!(none.claude_root(), None);
        none.freeze_config_dir(&mut fields);
        assert!(!fields.contains_key("claude_config_dir"));
    }

    #[test]
    fn only_a_resume_after_a_runner_loss_opens_a_new_tentative() {
        assert_eq!(Reentry::after_runner_loss(true), Reentry::NewTentative);
        assert_eq!(Reentry::after_runner_loss(false), Reentry::SameTentative);
    }
}
