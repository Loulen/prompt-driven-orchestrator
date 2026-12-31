//! Re-attach an interrupted node's session in place (ADR-0049 §3).

use tracing::warn;

use crate::application::admission_count::count_global_live_sessions_excluding;
use crate::application::events::append_event;
use crate::application::node::late_launch::stop_if_moved_on;
use crate::application::node::launch::find_launch_effort;
use crate::application::node::launch::find_launch_harness;
use crate::application::node::launch::find_launch_node_started_payload;
use crate::application::node::launch::find_launch_session_id;
use crate::application::node::launch::find_node_type;
use crate::application::node::launch::node_run_isolation;
use crate::application::node::lives_on::lives_on;
use crate::application::node::resumed_launch::{resumed_launch, ResumedLaunch};
use crate::application::reopen::IssuedCommand;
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

    /// The key of the Tentative of `(node_id, iter)` it enters, in a Run whose
    /// log is `events` before it does.
    pub(crate) fn key(
        self,
        events: &[event::Event],
        run_id: &str,
        node_id: &str,
        iter: i64,
    ) -> pdo_runner::AttemptKey {
        match self {
            Self::SameTentative | Self::SessionBack => {
                crate::domain::attempt::current_key(events, run_id, node_id, iter)
            }
            Self::NewTentative => {
                let attempt = crate::domain::attempt::next_attempt(events, node_id, iter);
                pdo_runner::AttemptKey::new(run_id, node_id, iter, attempt)
            }
        }
    }
}

/// The directory a re-attached session of `node_id` opens, or why the node
/// cannot be re-attached: what is known before its container is brought up.
pub(crate) fn reentry_dir(
    state: &Runs,
    events: &[event::Event],
    run_state: &state::RunState,
    node_id: &str,
    iter: i64,
) -> Result<std::path::PathBuf, ReattachOutcome> {
    let node_type = find_node_type(run_state, node_id).unwrap_or("agent");
    // #248 / ADR-0017: never resume a `script` node via `claude --continue`.
    if node_type == "script" {
        return Err(ReattachOutcome::ScriptNode);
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
    if state.runners().runner_of(&run_state.run_id).is_none() && !working_dir.exists() {
        return Err(ReattachOutcome::WorkingDirMissing);
    }
    Ok(working_dir)
}

/// Re-attach a node's dead-but-non-terminal session in place (ADR-0049 §3(a)).
/// `first_message` is what the resumed agent reads first (ADR-0133: why its
/// session was resumed, and what it does now), `None` when a person opens its
/// terminal. `reentry` says whether it re-enters its Tentative or opens the
/// next one. `issued` is the audit of the command that asked, and what it does
/// to a Run that ended: written with the re-open it embeds (ADR-0049) once the re-attach is
/// admitted, so a refusal writes nothing.
/// `None`: an ended Run is not re-opened.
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
    issued: Option<IssuedCommand>,
) -> ReattachOutcome {
    let working_dir = match reentry_dir(state, events, run_state, node_id, iter) {
        Ok(dir) => dir,
        Err(refused) => return refused,
    };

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
        issued,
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

    if first_message.is_some() && !descriptor.reads_a_message_on_resume() {
        warn!(
            "{key}: `{}` takes no message on a resume, its agent is not told that its session \
             was resumed",
            descriptor.name
        );
    }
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
    // CORE-690: answered once its node moved on (a Retry, a Stop), it is
    // stopped, as a launch's.
    if stop_if_moved_on(state, &command.key, session_name).await {
        return ReattachOutcome::Resumed;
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
/// on another Runner, it reads and writes its conversation there). `issued`,
/// the audit of a command, goes in just before, after the re-open it embeds in
/// an ended Run. `Ok`: the key of the Tentative entered. `Err`: the cap is
/// reached ([`ReattachOutcome::CapReached`]), or the command leaves an ended
/// Run as it is or the journal refuses the trace
/// ([`ReattachOutcome::TraceRefused`]); nothing recorded.
pub(crate) async fn enter_tentative(
    state: &Runs,
    events: &[event::Event],
    run_id: &str,
    (node_id, iter): (&str, i64),
    reentry: Reentry,
    launch: Option<&ResumedLaunch>,
    issued: Option<IssuedCommand>,
) -> Result<pdo_runner::AttemptKey, ReattachOutcome> {
    let key = reentry.key(events, run_id, node_id, iter);
    let session = pdo_session::domain::names::node_session_name(run_id, node_id, iter);
    // CORE-740: a re-attach asked while the session still lives resumes nothing
    // (the resume below fails on it): traced as a session back, or the
    // background work it still runs would read as killed (ADR-0113 §6).
    let traced = match reentry {
        Reentry::SameTentative if lives_on(state, &key, &session) => Reentry::SessionBack,
        reentry => reentry,
    };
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
    let carried = find_launch_node_started_payload(events, node_id, iter);
    let payload = reentered_payload(carried, traced, key.attempt, launch);
    let started = event::Event {
        id: None,
        run_id: run_id.to_string(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::NodeStarted,
        node_id: Some(node_id.to_string()),
        iter: Some(iter),
        payload,
    };
    if let Some(issued) = issued {
        issued
            .write(state, run_id)
            .await
            .map_err(|e| ReattachOutcome::TraceRefused {
                error: e.to_string(),
            })?;
    }
    // CORE-679: a launch follows, its session en lancement from now on, as a
    // spawn's (`reserve.rs`); a session back is not launched again.
    if !matches!(reentry, Reentry::SessionBack) {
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

/// The payload of the `NodeStarted` that enters a Tentative again, from the
/// one it carries over. `back` says how that one was entered: only a session
/// back is marked with it, whatever the start it carries over says.
fn reentered_payload(
    carried: Option<serde_json::Value>,
    reentry: Reentry,
    attempt: u32,
    launch: Option<&ResumedLaunch>,
) -> Option<serde_json::Value> {
    let mut fields = match carried {
        Some(serde_json::Value::Object(map)) => map,
        other if reentry == Reentry::SameTentative => return other,
        _ => serde_json::Map::new(),
    };
    fields.remove(event::BACK);
    match reentry {
        Reentry::SameTentative => {}
        Reentry::SessionBack => {
            fields.insert(event::BACK.into(), true.into());
        }
        Reentry::NewTentative => {
            fields.insert("attempt".into(), attempt.into());
            if let Some(launch) = launch {
                launch.freeze_config_dir(&mut fields);
            }
        }
    }
    Some(serde_json::Value::Object(fields))
}

#[cfg(test)]
mod tests {
    use super::{reentered_payload, Reentry};
    use serde_json::json;

    #[test]
    fn only_a_resume_after_a_runner_loss_opens_a_new_tentative() {
        assert_eq!(Reentry::after_runner_loss(true), Reentry::NewTentative);
        assert_eq!(Reentry::after_runner_loss(false), Reentry::SameTentative);
    }

    #[test]
    fn only_a_session_back_is_marked_back() {
        let entered = |reentry, attempt| {
            let carried = json!({ "session_id": "s", "attempt": 1, "back": true });
            reentered_payload(Some(carried), reentry, attempt, None).unwrap()
        };
        assert_eq!(
            entered(Reentry::SameTentative, 1),
            json!({ "session_id": "s", "attempt": 1 })
        );
        assert_eq!(
            entered(Reentry::NewTentative, 2),
            json!({ "session_id": "s", "attempt": 2 })
        );
        assert_eq!(
            entered(Reentry::SessionBack, 1),
            json!({ "session_id": "s", "attempt": 1, "back": true })
        );
    }
}
