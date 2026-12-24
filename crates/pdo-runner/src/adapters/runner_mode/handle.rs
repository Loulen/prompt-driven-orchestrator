//! What the Runner does with each message of the daemon.

use std::sync::Arc;

use tracing::{info, warn};

use super::transcripts::Stopping;
use super::{ClonedRun, RunnerSide};
use crate::application::sandboxes::Sandboxes;
use crate::application::sessions::Sessions;
use crate::application::workspaces::Workspaces;
use crate::application::Runner;
use crate::domain::contract::wire::{check_message, WireEnsured, WireSubWorktreeState};
use crate::domain::contract::{
    FromRunner, PrepareRun, Reply, RunPrepared, RunnerRequest, SessionOp, ToRunner,
};

/// One message of the daemon: a request runs on a blocking thread and is
/// answered; the rest is applied at once.
pub(super) fn dispatch(side: &Arc<RunnerSide>, message: ToRunner) {
    match message {
        ToRunner::Request { id, request } => {
            // In the order of the link: a list of entrusted Runs never tidies
            // a Run whose launch came after it (ADR-0136).
            side.entrusting.touch(&request);
            if let RunnerRequest::PortOpen(open) = *request {
                super::ports::Ports::open(side, id, open);
                return;
            }
            if let RunnerRequest::EntrustedRuns { runs } = *request {
                side.entrusted(runs);
                side.send(&FromRunner::Reply {
                    id,
                    reply: Reply::ok(()),
                });
                return;
            }
            // Before each launch of a node, the harnesses are probed again.
            if matches!(
                *request,
                RunnerRequest::LaunchNode(_) | RunnerRequest::ResumeNode(_)
            ) {
                side.probe_harnesses_soon();
            }
            let side = side.clone();
            // Its place among the gestures on its session, in the order they
            // arrived (CORE-506).
            let ticket =
                super::gestures::gesture_on(&request).map(|session| side.gestures.take(session));
            tokio::spawn(async move {
                let reply = match *request {
                    RunnerRequest::DeliverNode(deliver) => {
                        Reply::from_result(super::deliver::deliver_node(&side, deliver).await)
                    }
                    request => {
                        let side2 = side.clone();
                        tokio::task::spawn_blocking(move || handle(&side2, request, ticket))
                            .await
                            .unwrap_or_else(|e| Reply::err(format!("the request panicked: {e}")))
                    }
                };
                let reply = within_a_frame(id, reply);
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
        ToRunner::Drained => side.drain.drained(),
        ToRunner::Port(frame) => side.ports.receive(frame),
    }
}

/// `request`, in its turn among the gestures on its session (CORE-506).
fn handle(
    side: &Arc<RunnerSide>,
    request: RunnerRequest,
    ticket: Option<super::gestures::Ticket>,
) -> Reply {
    match ticket {
        Some(ticket) => ticket.run(|| handle_now(side, request)),
        None => handle_now(side, request),
    }
}

fn handle_now(side: &Arc<RunnerSide>, request: RunnerRequest) -> Reply {
    if side.drain.draining() && super::drain::refuses_while_draining(&request) {
        return Reply::err(format!(
            "the Runner `{}` is draining: it takes no new launch",
            side.options.name
        ));
    }
    match request {
        RunnerRequest::Hello(hello) => super::link::welcome(side, &hello),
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
            skills,
        } => Reply::from_result(side.run(&run_id).and_then(|run| {
            super::seed::seed(&run.workspace_root, &run_id, &blobs, skills.as_ref())
        })),
        RunnerRequest::LaunchNode(command) => super::tentative::launch(side, command),
        RunnerRequest::LaunchInfra(mut command) => {
            side.own_daemon_url(&mut command.prompt, &mut command.session_env);
            let launched = side
                .embedded
                .launch_infra_session(&command)
                .and_then(|()| side.not_forgotten(&command.key.run_id, &command.session));
            if launched.is_ok() {
                side.sessions
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(command.session.clone());
            }
            Reply::from_result(launched)
        }
        RunnerRequest::ResumeNode(command) => super::tentative::resume(side, command),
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
            side.forgotten
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(run_id.clone());
            side.end_sessions(Some(&run_id));
            side.tidy_run(&run_id, crate::domain::end_of_run::RunTidy::Gone);
            info!("run {run_id}: forgotten");
            Reply::ok(())
        }
        // Answered in `dispatch`, in the order of the link: never here.
        RunnerRequest::EntrustedRuns { .. } => Reply::err("the Runs entrusted are told, not asked"),
        RunnerRequest::PortOpen(_) => Reply::err("a port stream opens in the order of the link"),
        RunnerRequest::PurgeCaches { run_id } => Reply::ok(side.purge_caches(&run_id)),
        RunnerRequest::CloneState { run_id, pushed } => {
            Reply::ok(side.clone_state(&run_id, &pushed))
        }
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
        SessionOp::StopDeclared { attempt } => {
            let stopped = side.embedded.runs_declared(session, attempt);
            if stopped {
                side.untrack(session);
                tmux.kill(session);
            }
            Reply::ok(stopped)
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
            // What the harness writes in stopping goes as a last delta (CORE-581).
            let proc_root = std::path::Path::new(crate::adapters::processes::PROC);
            Reply::ok(side.transcripts.around_reap(
                (&run_id, &node_id, iter),
                &|m| side.send(m),
                Stopping {
                    tree: &|| {
                        crate::adapters::processes::session_tree(
                            &tmux.pane_pids(session),
                            proc_root,
                        )
                    },
                    exited: &|tree| crate::adapters::processes::all_exited(proc_root, tree),
                },
                || {
                    side.embedded
                        .reap_node_session(&run_dir, &run_id, &node_id, iter, false)
                },
            ))
        }
    }
}

/// `reply` to request `id`, or, past what the link carries (where it would
/// be refused), the error that says so: the daemon reads why instead of
/// waiting for an answer that never comes.
fn within_a_frame(id: u64, reply: Reply) -> Reply {
    match check_message(&reply) {
        Ok(()) => reply,
        Err(refused) => {
            warn!("the reply to request {id} not sent: {refused}");
            Reply::err(refused)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::contract::wire::MAX_FRAME_BYTES;

    #[test]
    fn a_reply_past_a_frame_becomes_the_error_that_says_so() {
        let huge = Reply::ok("x".repeat(MAX_FRAME_BYTES as usize));
        let Reply::Err { message } = within_a_frame(7, huge) else {
            panic!("a reply past a frame is not sent");
        };
        assert!(message.contains("not sent"), "{message}");

        let small = Reply::ok("done");
        assert_eq!(
            serde_json::to_value(within_a_frame(8, small.clone())).unwrap(),
            serde_json::to_value(small).unwrap()
        );
    }
}
