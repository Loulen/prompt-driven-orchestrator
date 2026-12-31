//! The launch and the resume of a Tentative on this Runner: the sessions of
//! the Tentatives it supersedes stopped first (ADR-0050 §2), then its
//! completion attributed to it, then its session created and followed.

use super::RunnerSide;
use crate::adapters::remote::refusal_told;
use crate::application::{LaunchError, Runner};
use crate::domain::contract::{
    AttemptKey, Iterations, NodeCommand, NodeTail, Reply, ResumeCommand,
};
use crate::domain::guarantees::Replaced;

/// `LaunchNode`: launch Tentative `command.key`.
pub(super) fn launch(side: &RunnerSide, mut command: NodeCommand) -> Reply {
    if let NodeTail::Agent { harness, .. } = &command.tail {
        let missing = super::liveness::harness_missing(side, harness, command.sandbox.is_some());
        if let Some(missing) = missing {
            return Reply::err(refusal_told(missing));
        }
    }
    side.own_daemon_url(&mut command.prompt, &mut command.session_env);
    if let NodeTail::Script { env, .. } = &mut command.tail {
        let mut none = String::new();
        side.own_daemon_url(&mut none, env);
    }
    let sandboxed = command.sandbox.is_some();
    let replaced = match supersede(side, &command.key, command.iterations, sandboxed) {
        Ok(replaced) => replaced,
        Err(refused) => return refused,
    };
    let launched = side.embedded.launch_node(&command).and_then(|launched| {
        side.not_forgotten(&command.key.run_id, &command.session)
            .map(|()| launched)
            .map_err(LaunchError::Failed)
    });
    if launched.is_err() {
        give_back(side, &command.key, replaced);
    }
    match launched {
        // Probed once it exists, never before: a session not yet
        // created is no death. One that exits at once keeps its
        // pane (`remain-on-exit`) until the next beat reads it.
        Ok(launched) => {
            side.track(&command.session, &command.key);
            if let NodeTail::Agent {
                harness,
                session_id,
                ..
            } = &command.tail
            {
                side.transcripts.follow(
                    &command.key,
                    &harness.name,
                    &command.working_dir,
                    session_id.as_deref(),
                );
            }
            Reply::ok(launched)
        }
        Err(refused) => Reply::err(refusal_told(refused)),
    }
}

/// `ResumeNode`: resume Tentative `command.key` on its conversation. This
/// Runner carries the Tentative now, launched here or not (a node resumed
/// from a lost Runner, ADR-0133): its completion goes with its outputs. A
/// resume after a Runner loss is a new Tentative (ADR-0050 §2): as a launch,
/// it first stops the sessions of the earlier Tentatives of its iteration.
pub(super) fn resume(side: &RunnerSide, mut command: ResumeCommand) -> Reply {
    let missing =
        super::liveness::harness_missing(side, &command.harness, command.sandbox.is_some());
    if let Some(missing) = missing {
        return Reply::err(refusal_told(missing));
    }
    let mut none = String::new();
    side.own_daemon_url(&mut none, &mut command.session_env);
    let sandboxed = command.sandbox.is_some();
    // Its own iteration only: a resume targets the node's latest iteration,
    // and the command does not say how its iterations follow one another.
    let replaced = match supersede(side, &command.key, Iterations::SideBySide, sandboxed) {
        Ok(replaced) => replaced,
        Err(refused) => return refused,
    };
    let resumed = side.embedded.resume_node(&command).and_then(|()| {
        side.not_forgotten(&command.key.run_id, &command.session)
            .map_err(LaunchError::Failed)
    });
    match &resumed {
        Ok(()) => {
            side.track(&command.session, &command.key);
            side.transcripts.follow(
                &command.key,
                &command.harness.name,
                &command.working_dir,
                command.session_id.as_deref(),
            );
        }
        Err(_) => give_back(side, &command.key, replaced),
    }
    match resumed {
        Ok(()) => Reply::ok(()),
        Err(refused) => Reply::err(refusal_told(refused)),
    }
}

/// The sessions of the Tentatives `key` supersedes are stopped first, their
/// ends no deaths: from then on, a `pdo complete` of its iteration completes
/// `key` (its session may call before the launch returns) and never comes
/// from an earlier one; a lap of a collection running beside it completes
/// its own. The refusal when a later Tentative already runs.
fn supersede(
    side: &RunnerSide,
    key: &AttemptKey,
    iterations: Iterations,
    sandboxed: bool,
) -> Result<Replaced, Reply> {
    for superseded in side.untrack_superseded(key, iterations) {
        side.transcripts.unfollow(&superseded);
    }
    if let Err(refused @ LaunchError::AlreadyLaunched { .. }) =
        side.embedded.stop_superseded(key, iterations, sandboxed)
    {
        return Err(Reply::err(refusal_told(refused)));
    }
    Ok(side
        .launched
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .launch(key, iterations))
}

/// A launch or a resume that created nothing gives the node back to the
/// Tentatives it had.
fn give_back(side: &RunnerSide, key: &AttemptKey, replaced: Replaced) {
    side.launched
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .undo(key, replaced);
}
