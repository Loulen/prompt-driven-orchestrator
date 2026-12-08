//! What the Runner does with each message of the daemon.

use std::sync::Arc;

use tracing::info;

use super::{ClonedRun, RunnerSide};
use crate::adapters::files;
use crate::adapters::remote::{ALREADY_LAUNCHED, HARNESS_MISSING};
use crate::application::sandboxes::Sandboxes;
use crate::application::sessions::Sessions;
use crate::application::workspaces::Workspaces;
use crate::application::{LaunchError, Runner};
use crate::domain::contract::wire::{WireEnsured, WireSubWorktreeState};
use crate::domain::contract::{
    negotiate, negotiate_revision, FromRunner, NodeTail, PrepareRun, Reply, RunPrepared,
    RunnerRequest, SessionOp, ToRunner, Welcome, PROTOCOL_REVISION, SPOKEN_PROTOCOLS,
    TRANSCRIPT_RELAY_REVISION,
};

/// One message of the daemon: a request runs on a blocking thread and is
/// answered; the rest is applied at once.
pub(super) fn dispatch(side: &Arc<RunnerSide>, message: ToRunner) {
    match message {
        ToRunner::Request { id, request } => {
            let side = side.clone();
            tokio::spawn(async move {
                let reply = match *request {
                    RunnerRequest::DeliverNode(deliver) => {
                        Reply::from_result(super::deliver::deliver_node(&side, deliver).await)
                    }
                    request => {
                        let side2 = side.clone();
                        tokio::task::spawn_blocking(move || handle(&side2, request))
                            .await
                            .unwrap_or_else(|e| Reply::err(format!("the request panicked: {e}")))
                    }
                };
                side.send(&FromRunner::Reply { id, reply });
            });
        }
        ToRunner::Ack { seq } => side.embedded.ack(seq),
        ToRunner::AgentReply(reply) => {
            let waiting = side
                .calls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&reply.id);
            if let Some(waiting) = waiting {
                let _ = waiting.send(reply);
            }
        }
        ToRunner::TerminalInput { stream, bytes } => side.terminals.input(stream, &bytes),
        ToRunner::TerminalResize { stream, cols, rows } => {
            side.terminals.resize(stream, cols, rows)
        }
        ToRunner::TerminalClose { stream } => side.terminals.close(stream),
        ToRunner::TranscriptLength(answer) => side.transcripts.told(&answer),
    }
}

fn handle(side: &Arc<RunnerSide>, request: RunnerRequest) -> Reply {
    match request {
        RunnerRequest::Hello(hello) => match negotiate(&hello, SPOKEN_PROTOCOLS) {
            Ok(protocol) => {
                // The Welcome already goes in that version.
                side.link.settle(protocol);
                let revision = negotiate_revision(&hello, PROTOCOL_REVISION);
                side.transcripts
                    .enable(revision >= TRANSCRIPT_RELAY_REVISION);
                Reply::ok(Welcome {
                    protocol,
                    runner: side.options.name.clone(),
                    revision,
                })
            }
            Err(mismatch) => Reply::err(mismatch),
        },
        RunnerRequest::PrepareRun(prepare) => Reply::from_result(prepare_run(side, prepare)),
        RunnerRequest::CreateSecondarySnapshot {
            url,
            dest,
            sha,
            git_env,
        } => Reply::from_result(super::clone::clone_secondary(
            &side.references,
            &url,
            &dest,
            &sha,
            &git_env,
        )),
        RunnerRequest::RemoveSecondarySnapshot { dest } => {
            let _ = std::fs::remove_dir_all(&dest);
            Reply::ok(())
        }
        RunnerRequest::Seed {
            run_id,
            files: blobs,
        } => Reply::from_result(
            side.run(&run_id)
                .and_then(|run| files::write_all(&run.workspace_root, &blobs)),
        ),
        RunnerRequest::LaunchNode(mut command) => {
            if let Some(reason) = super::liveness::harness_missing(side, &command) {
                return Reply::err(format!("{HARNESS_MISSING}{reason}"));
            }
            side.own_daemon_url(&mut command.prompt, &mut command.session_env);
            if let crate::domain::contract::NodeTail::Script { env, .. } = &mut command.tail {
                let mut none = String::new();
                side.own_daemon_url(&mut none, env);
            }
            side.launched
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    (command.key.run_id.clone(), command.key.node_id.clone()),
                    command.key.clone(),
                );
            match side.embedded.launch_node(&command) {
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
                Err(LaunchError::AlreadyLaunched { reason }) => {
                    Reply::err(format!("{ALREADY_LAUNCHED}{reason}"))
                }
                Err(LaunchError::HarnessMissing { reason }) => {
                    Reply::err(format!("{HARNESS_MISSING}{reason}"))
                }
                // Nothing runs: the failure is the reply.
                Err(LaunchError::Failed(e)) => Reply::err(e),
            }
        }
        RunnerRequest::LaunchInfra(mut command) => {
            side.own_daemon_url(&mut command.prompt, &mut command.session_env);
            let launched = side.embedded.launch_infra_session(&command);
            if launched.is_ok() {
                side.sessions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(command.session.clone());
            }
            Reply::from_result(launched)
        }
        RunnerRequest::ResumeNode(mut command) => {
            let mut none = String::new();
            side.own_daemon_url(&mut none, &mut command.session_env);
            // This Runner carries the Tentative now, launched here or not (a
            // node resumed from a lost Runner, ADR-0133): its completion
            // goes with its outputs.
            side.launched
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(
                    (command.key.run_id.clone(), command.key.node_id.clone()),
                    command.key.clone(),
                );
            let resumed = side.embedded.resume_node(&command);
            if resumed.is_ok() {
                side.track(&command.session, &command.key);
                side.transcripts.follow(
                    &command.key,
                    &command.harness.name,
                    &command.working_dir,
                    command.session_id.as_deref(),
                );
            }
            Reply::from_result(resumed)
        }
        RunnerRequest::Conversation(query) => Reply::ok(super::conversation::conversation_at(
            &side.embedded.transcript_locations(&query.run_id, false),
            &query,
        )),
        RunnerRequest::PushResumePoint {
            run_id,
            working_dir,
            git_ref,
            message,
            conversation,
        } => Reply::from_result(super::resume_point::push(
            side,
            &run_id,
            (&working_dir, &git_ref, &message),
            conversation.as_ref(),
        )),
        RunnerRequest::RestoreResumePoint {
            run_id,
            working_dir,
            refs,
        } => Reply::from_result(super::resume_point::restore(
            side,
            &run_id,
            &working_dir,
            &refs,
        )),
        RunnerRequest::WriteConversation {
            run_id,
            harness,
            working_dir,
            claude_root,
            files: blobs,
        } => Reply::from_result(super::resume_point::write_conversation(
            side,
            &run_id,
            &harness,
            (&working_dir, claude_root.as_deref()),
            &blobs,
        )),
        RunnerRequest::EnsureSubWorktree {
            repo,
            dir,
            sub_branch,
            base_branch,
            previous_base_sha,
        } => Reply::from_result(
            side.embedded
                .ensure_sub_worktree(
                    &repo,
                    &dir,
                    &sub_branch,
                    &base_branch,
                    previous_base_sha.as_deref(),
                )
                .map(|e| WireEnsured::from(&e)),
        ),
        RunnerRequest::ClassifySubWorktree {
            repo,
            dir,
            sub_branch,
            base_branch,
        } => Reply::ok(WireSubWorktreeState::from(
            &side
                .embedded
                .classify_sub_worktree(&repo, &dir, &sub_branch, &base_branch),
        )),
        RunnerRequest::ReapOrphanSubWorktree {
            repo,
            dir,
            sub_branch,
        } => {
            side.embedded
                .reap_orphan_sub_worktree(&repo, &dir, &sub_branch);
            Reply::ok(())
        }
        RunnerRequest::ProvisionNodeWorktree {
            repo,
            worktree,
            inherited,
            node_rules,
            git_ref,
        } => Reply::from_result(side.embedded.provision_node_worktree(
            &repo,
            &worktree,
            &inherited,
            &node_rules,
            &git_ref,
        )),
        RunnerRequest::ProvisionMissing {
            repo,
            worktree,
            plan,
        } => Reply::from_result(side.embedded.provision_missing(&repo, &worktree, &plan)),
        RunnerRequest::DeliverNode(_) => Reply::err("a delivery is awaited, never blocking"),
        RunnerRequest::Session { session, op } => session_op(side, &session, op),
        RunnerRequest::Inventory { candidates } => Reply::ok(side.embedded.inventory(&candidates)),
        RunnerRequest::Release { key } => {
            side.transcripts.unfollow(&key);
            side.untrack_key(&key);
            side.embedded.release(&key);
            Reply::ok(())
        }
        RunnerRequest::ForgetRun { run_id } => {
            side.embedded.forget_run(&run_id);
            side.transcripts.unfollow_run(&run_id);
            side.end_sessions(Some(&run_id));
            let removed = side
                .runs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&run_id);
            if let Some(run) = removed {
                let _ = std::fs::remove_dir_all(&run.workspace_root);
                info!("run {run_id}: forgotten, its clone removed");
            }
            Reply::ok(())
        }
        RunnerRequest::PurgeCaches { run_id } => Reply::ok(side.purge_caches(&run_id)),
        RunnerRequest::ResendUnacknowledged => {
            side.embedded.resend_unacknowledged();
            Reply::ok(())
        }
        RunnerRequest::TerminalOpen {
            stream,
            session,
            cols,
            rows,
        } => {
            side.terminals.open(side, stream, &session, cols, rows);
            Reply::ok(())
        }
    }
}

/// Clone the Run ([`clone_run`]) and hold it.
fn prepare_run(side: &RunnerSide, prepare: PrepareRun) -> anyhow::Result<RunPrepared> {
    let started = std::time::Instant::now();
    let (workspace_root, served) =
        super::clone::clone_run(&side.options.root, &side.references, &prepare)?;
    let took = started.elapsed();
    side.runs.lock().unwrap_or_else(|e| e.into_inner()).insert(
        prepare.run_id.clone(),
        ClonedRun {
            workspace_root: workspace_root.clone(),
            url: prepare.clone_url.clone(),
            git_env: prepare.git_env.clone(),
        },
    );
    info!(
        "run {}: cloned from {} under {} in {:.2} s{}",
        prepare.run_id,
        super::reference::redact(&prepare.clone_url),
        workspace_root.display(),
        took.as_secs_f64(),
        served.map_or(String::new(), |s| format!(
            ", its reference repository {}",
            s.as_str()
        ))
    );
    Ok(RunPrepared {
        workspace_root,
        took_ms: Some(took.as_millis() as u64),
        reference: served.map(|s| s.as_str().to_string()),
    })
}

fn session_op(side: &RunnerSide, session: &str, op: SessionOp) -> Reply {
    let tmux = &side.tmux;
    match op {
        SessionOp::Alive => Reply::ok(tmux.session_exists(session)),
        SessionOp::Capture => Reply::ok(tmux.capture(session)),
        SessionOp::Kill => {
            side.untrack(session);
            tmux.kill(session);
            Reply::ok(())
        }
        SessionOp::SendKeys { text } => {
            tmux.send_keys(session, &text);
            Reply::ok(())
        }
        SessionOp::Paste { text } => {
            tmux.paste(session, &text);
            Reply::ok(())
        }
        SessionOp::PasteWithoutEnter { text } => {
            Reply::ok(tmux.paste_without_enter(session, &text))
        }
        SessionOp::PressEnter => Reply::ok(tmux.press_enter(session)),
        SessionOp::SendKey { key } => Reply::ok(
            pdo_harness::probes::Keystroke::named(&key)
                .is_some_and(|key| tmux.send_keystroke(session, &key)),
        ),
        SessionOp::TypeText { text } => {
            Reply::ok(tmux.send_keystroke(session, &pdo_harness::probes::Keystroke::Text(text)))
        }
        SessionOp::ReapNode {
            run_id,
            node_id,
            iter,
        } => {
            side.untrack(session);
            let root = side
                .run(&run_id)
                .map(|r| r.workspace_root)
                .unwrap_or_else(|_| side.options.root.join(&run_id));
            // The clone's run dir, where its pane snapshot goes.
            let run_dir = pdo_workspace::domain::worktree_layout::default_run_dir(&root, &run_id);
            Reply::ok(
                side.embedded
                    .reap_node_session(&run_dir, &run_id, &node_id, iter, false),
            )
        }
    }
}
