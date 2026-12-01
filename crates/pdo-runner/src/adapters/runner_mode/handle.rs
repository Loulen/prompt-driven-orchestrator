//! What the Runner does with each message of the daemon.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Context};
use tracing::info;

use super::{ClonedRun, RunnerSide};
use crate::adapters::files;
use crate::adapters::remote::{ALREADY_LAUNCHED, HARNESS_MISSING};
use crate::application::sessions::Sessions;
use crate::application::workspaces::Workspaces;
use crate::application::{LaunchError, Runner};
use crate::domain::contract::wire::{WireEnsured, WireSubWorktreeState};
use crate::domain::contract::{
    negotiate, FromRunner, PrepareRun, Reply, RunPrepared, RunnerRequest, SessionOp, ToRunner,
    Welcome, PROTOCOL_VERSION,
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
    }
}

fn handle(side: &Arc<RunnerSide>, request: RunnerRequest) -> Reply {
    match request {
        RunnerRequest::Hello(hello) => match negotiate(&hello, &[PROTOCOL_VERSION]) {
            Ok(protocol) => Reply::ok(Welcome {
                protocol,
                runner: side.options.name.clone(),
            }),
            Err(mismatch) => Reply::err(mismatch),
        },
        RunnerRequest::PrepareRun(prepare) => Reply::from_result(prepare_run(side, prepare)),
        RunnerRequest::CreateSecondarySnapshot {
            url,
            dest,
            sha,
            git_env,
        } => Reply::from_result(clone_secondary(&url, &dest, &sha, &git_env)),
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
            let resumed = side.embedded.resume_node(&command);
            if resumed.is_ok() {
                side.track(&command.session, &command.key);
            }
            Reply::from_result(resumed)
        }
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
            side.untrack_key(&key);
            side.embedded.release(&key);
            Reply::ok(())
        }
        RunnerRequest::ForgetRun { run_id } => {
            side.embedded.forget_run(&run_id);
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
    let workspace_root = clone_run(&side.options.root, &prepare)?;
    side.runs.lock().unwrap_or_else(|e| e.into_inner()).insert(
        prepare.run_id.clone(),
        ClonedRun {
            workspace_root: workspace_root.clone(),
            url: prepare.clone_url.clone(),
            git_env: prepare.git_env.clone(),
        },
    );
    info!(
        "run {}: cloned from {} under {}",
        prepare.run_id,
        prepare.clone_url,
        workspace_root.display()
    );
    Ok(RunPrepared { workspace_root })
}

/// Clone the Run under `root`: the branch the daemon pushed, checked out as
/// the Run's worktree at the same place relative to the clone as the daemon's
/// is to its repository. An existing clone (a relaunch on the same Runner) is
/// moved to the pushed branch instead, and reset to the commit the daemon
/// names ([`PrepareRun::reset_to`]): what it committed but never pushed, and
/// the untracked files it left, are dropped. Where the Run is cloned.
pub(super) fn clone_run(root: &Path, prepare: &PrepareRun) -> anyhow::Result<PathBuf> {
    let workspace_root = root.join(&prepare.run_id);
    let worktree = pdo_workspace::domain::worktree_layout::worktree_dir_for_run(
        &workspace_root,
        &prepare.run_id,
    );
    if worktree.join(".git").exists() {
        files::follow_branch(
            &worktree,
            &prepare.clone_url,
            &prepare.branch,
            &prepare.git_env,
        )?;
        if let Some(head) = &prepare.reset_to {
            files::git(&worktree, &["reset", "--hard", "--quiet", head], &[])
                .context("reset the Run's clone to the last pushed commit")?;
            // What the node left untracked goes too; `.pdo` (its artifacts)
            // and what the repository ignores stay.
            files::git(&worktree, &["clean", "-fdq", "-e", ".pdo"], &[])
                .context("clean the Run's clone")?;
            info!(
                "run {}: its clone reset to {head}, the last pushed commit",
                prepare.run_id
            );
        }
    } else {
        let _ = std::fs::remove_dir_all(&workspace_root);
        files::git(
            root,
            &[
                "clone",
                "--quiet",
                "--no-checkout",
                &prepare.clone_url,
                &workspace_root.to_string_lossy(),
            ],
            &prepare.git_env,
        )
        .context("clone the Run's repository")?;
        files::git(
            &workspace_root,
            &[
                "branch",
                "--quiet",
                &prepare.branch,
                &format!("origin/{}", prepare.branch),
            ],
            &[],
        )?;
        files::git(
            &workspace_root,
            &[
                "worktree",
                "add",
                "--quiet",
                &worktree.to_string_lossy(),
                &prepare.branch,
            ],
            &[],
        )
        .context("check the Run's branch out")?;
    }
    Ok(workspace_root)
}

/// A secondary repository, cloned and detached at its pin.
fn clone_secondary(
    url: &str,
    dest: &Path,
    sha: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    if !dest.join(".git").exists() {
        let parent = dest
            .parent()
            .ok_or_else(|| anyhow!("{} has no parent", dest.display()))?;
        std::fs::create_dir_all(parent)?;
        files::git(
            parent,
            &[
                "clone",
                "--quiet",
                "--no-checkout",
                url,
                &dest.to_string_lossy(),
            ],
            env,
        )
        .with_context(|| format!("clone the secondary repository {url}"))?;
    }
    files::git(dest, &["checkout", "--quiet", "--detach", sha], &[])
        .with_context(|| format!("check {sha} out in {}", dest.display()))?;
    Ok(())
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
            Reply::ok(
                side.embedded
                    .reap_node_session(&root, &run_id, &node_id, iter, false),
            )
        }
    }
}
