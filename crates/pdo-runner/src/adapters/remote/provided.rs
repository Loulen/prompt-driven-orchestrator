//! What only a provided Runner does: clone a Run, relay its completions,
//! its terminals, its loss.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Context};
use pdo_extension_api::{Actor, RunnerId};
use pdo_session::application::ports::{RemoteTerminal, Tmux};
use pdo_workspace::domain::remote::shown_remote;
use tracing::{info, warn};

use super::runs::RunOnRunner;
use super::RemoteRunner;
use crate::adapters::files;
use crate::application::registry::ProvidedRunner;
use crate::application::{BoxFuture, ProvidedDisk, RunnerPurge};
use crate::domain::contract::{
    carries_disk, AgentReply, ConversationQuery, PrepareRun, PurgeReport, RunPrepared, RunnerEvent,
    RunnerRequest, Sequenced, ToRunner,
};
use crate::domain::placement::Placement;

impl ProvidedRunner for RemoteRunner {
    fn id(&self) -> &RunnerId {
        &self.id
    }

    /// Asked as a probe: a Runner that does not know the request (an older
    /// build) leaves it unanswered, and the caller cannot tell.
    fn conversation(&self, query: &ConversationQuery) -> anyhow::Result<Option<PathBuf>> {
        let p = self.placement(&query.run_id)?;
        let mut on_runner = query.clone();
        on_runner.working_dir = p.to_runner(&query.working_dir);
        on_runner.claude_root = query.claude_root.as_deref().map(|root| p.to_runner(root));
        let timeout = self
            .wiring
            .timeouts
            .probe
            .max(std::time::Duration::from_secs(10));
        let answer = self.request(RunnerRequest::Conversation(on_runner), timeout)?;
        Ok(serde_json::from_value(answer)?)
    }

    fn can_host(&self, repo: &Path) -> Result<(), String> {
        files::push_url(repo).map(|_| ()).ok_or_else(|| {
            format!(
                "{} has no `origin` remote: the Run's branch could not be pushed",
                repo.display()
            )
        })
    }

    fn adopt(&self, run_id: &str, actor: Option<Actor>) {
        self.state().runs.insert(
            run_id.to_string(),
            RunOnRunner {
                actor,
                ..Default::default()
            },
        );
    }

    fn drop_affectation(&self, run_id: &str) {
        self.state().runs.remove(run_id);
    }

    fn unpush_run(&self, run_id: &str, daemon_root: &Path) {
        let Some(url) = self.run_url(run_id) else {
            return;
        };
        let branch = format!("pdo/run-{run_id}");
        let env = self.git_env(run_id, &url, false);
        match files::delete_remote_branch(daemon_root, &url, &branch, &env) {
            Ok(()) => info!("run {run_id}: not created; its branch {branch} deleted from {url}"),
            Err(e) => warn!("run {run_id}: not created; its branch {branch} left on {url}: {e:#}"),
        }
    }

    fn restore(&self, run_id: &str, daemon_root: &Path, workspace_root: &Path) {
        let mut state = self.state();
        let run = state.runs.entry(run_id.to_string()).or_default();
        run.placement = Some(Placement::new(daemon_root, workspace_root));
        run.url = files::push_url(daemon_root);
    }

    fn workspace_root(&self, run_id: &str) -> Option<PathBuf> {
        self.placement(run_id).ok().map(|p| p.runner_root)
    }

    fn prepared(&self, run_id: &str) -> Option<RunPrepared> {
        self.state().runs.get(run_id)?.prepared.clone()
    }

    fn apply_completion(&self, event: &Sequenced) -> BoxFuture<'_, Option<u16>> {
        let RunnerEvent::CompletionRequested { key, call, files } = &event.event else {
            return Box::pin(async { None });
        };
        let (key, call, blobs) = (key.clone(), call.clone(), files.clone());
        Box::pin(async move {
            match self.placement(&key.run_id) {
                Ok(p) => {
                    if let Err(e) = files::write_confined(
                        &p.daemon_root,
                        &super::mirror::artifacts_of(&key.run_id),
                        &blobs,
                    ) {
                        warn!("{key}: the outputs of its completion were not mirrored: {e:#}");
                    }
                }
                Err(e) => warn!("{key}: {e:#}"),
            }
            let call = call?;
            let id = call.id;
            let mut reply = self.wiring.api.call(call).await;
            reply.id = id;
            let status = reply.status;
            self.send(&ToRunner::AgentReply(reply));
            Some(status)
        })
    }

    fn answer_duplicate(&self, event: &Sequenced) {
        if let RunnerEvent::CompletionRequested {
            call: Some(call), ..
        } = &event.event
        {
            self.send(&ToRunner::AgentReply(AgentReply {
                id: call.id,
                status: 200,
                headers: vec![("content-type".into(), "application/json".into())],
                body: br#"{"ok":true,"already_applied":true}"#.to_vec(),
            }));
        }
    }

    fn tmux(&self) -> Arc<dyn Tmux> {
        Arc::new(self.remote_tmux())
    }

    fn open_terminal(&self, session: &str, cols: u16, rows: u16) -> Option<RemoteTerminal> {
        let link = self.link().ok()?;
        let (tx, rx) = tokio::sync::mpsc::channel(256);
        let stream = {
            let mut state = self.state();
            let stream = state.next_stream;
            state.next_stream += 1;
            state.streams.insert(stream, tx);
            stream
        };
        self.notify(
            &link,
            RunnerRequest::TerminalOpen {
                stream,
                session: session.to_string(),
                cols,
                rows,
            },
        );
        let (input, resize, close) = (self.me.clone(), self.me.clone(), self.me.clone());
        Some(RemoteTerminal {
            output: rx,
            input: Box::new(move |bytes: &[u8]| {
                input.upgrade().is_some_and(|r| {
                    r.send(&ToRunner::TerminalInput {
                        stream,
                        bytes: bytes.to_vec(),
                    })
                })
            }),
            resize: Box::new(move |cols, rows| {
                if let Some(r) = resize.upgrade() {
                    r.send(&ToRunner::TerminalResize { stream, cols, rows });
                }
            }),
            close: Box::new(move || {
                if let Some(r) = close.upgrade() {
                    r.state().streams.remove(&stream);
                    r.send(&ToRunner::TerminalClose { stream });
                }
            }),
        })
    }

    fn mark_lost(&self, detail: &str) {
        let (link, pending) = {
            let mut state = self.state();
            state.lost = Some(detail.to_string());
            state.streams.clear();
            (state.link.take(), std::mem::take(&mut state.pending))
        };
        if let Some(link) = link {
            link.close();
        }
        for (_, pending) in pending {
            pending.answer(crate::domain::contract::Reply::err(format!(
                "the Runner `{}` was declared lost: {detail}",
                self.name
            )));
        }
    }

    fn is_lost(&self) -> bool {
        self.state().lost.is_some()
    }

    fn tell_drained(&self) {
        if self.state().revision >= crate::domain::contract::DRAIN_REVISION {
            self.send(&ToRunner::Drained);
        }
    }

    fn take_over(
        &self,
        run_id: &str,
        daemon_root: &Path,
        secondaries: &[(PathBuf, PathBuf, String)],
    ) -> anyhow::Result<()> {
        let url = files::push_url(daemon_root).ok_or_else(|| {
            anyhow!(
                "{} has no `origin` to clone the Run from",
                daemon_root.display()
            )
        })?;
        let branch = format!("pdo/run-{run_id}");
        let worktree =
            pdo_workspace::domain::worktree_layout::worktree_dir_for_run(daemon_root, run_id);
        // The mirror was reset to the last pushed commit: the Runner starts
        // from it too, even from a clone it kept.
        let head = self.wiring.local.rev_parse(&worktree, "HEAD");
        let clone = self.git_credentials(run_id, &url, true);
        let value = self
            .request(
                RunnerRequest::PrepareRun(PrepareRun {
                    run_id: run_id.to_string(),
                    clone_url: url.clone(),
                    branch,
                    fork_sha: head.clone(),
                    git_env: clone.env.clone().into_iter().collect(),
                    identity: Default::default(),
                    reset_to: head,
                }),
                self.wiring.timeouts.long,
            )
            // Its remote refusing the credentials is named (CORE-444).
            .map_err(|e| {
                let doing = format!("cloning {}", shown_remote(&url));
                Self::naming_refusal(&url, &clone, &doing, e)
            })?;
        let prepared: RunPrepared = serde_json::from_value(value)?;
        info!(
            "run {run_id}: cloned again on Runner `{}` under {}{}",
            self.name,
            prepared.workspace_root.display(),
            prepared.how()
        );
        let placement = Placement::new(daemon_root, &prepared.workspace_root);
        {
            let mut state = self.state();
            let run = state.runs.entry(run_id.to_string()).or_default();
            run.placement = Some(placement.clone());
            run.url = Some(url);
            run.prepared = Some(prepared);
        }
        for (repo, snapshot, sha) in secondaries {
            let url = files::secondary_url(repo, sha);
            let clone = self.git_credentials(run_id, &url, true);
            self.request(
                RunnerRequest::CreateSecondarySnapshot {
                    git_env: clone.env.clone().into_iter().collect(),
                    url: url.clone(),
                    dest: placement.to_runner(snapshot),
                    sha: sha.clone(),
                },
                self.wiring.timeouts.long,
            )
            .map_err(|e| {
                let doing = format!("cloning the secondary repository {}", shown_remote(&url));
                Self::naming_refusal(&url, &clone, &doing, e)
            })?;
        }
        Ok(())
    }

    fn purge_caches(&self, run_id: &str) -> RunnerPurge {
        let not_done = |reason: String| RunnerPurge::not_done(&self.name, reason);
        // Opening the link (if it is down) tells which version it speaks.
        let protocol = match self.link() {
            Ok(link) => match self.protocol_of(&link) {
                Some(protocol) => protocol,
                None => return not_done("the link to the Runner closed while it opened".into()),
            },
            Err(e) => return not_done(format!("{e:#}")),
        };
        if !carries_disk(protocol) {
            return not_done(format!(
                "the Runner `{}` speaks protocol {protocol}, which has no purge of the caches",
                self.name
            ));
        }
        let asked = self.request(
            RunnerRequest::PurgeCaches {
                run_id: run_id.to_string(),
            },
            self.wiring.timeouts.long,
        );
        match asked.and_then(|v| Ok(serde_json::from_value::<PurgeReport>(v)?)) {
            Ok(report) => RunnerPurge::done(&self.name, report),
            Err(e) => not_done(self.as_shown(&format!("{e:#}"))),
        }
    }

    fn disk(&self) -> ProvidedDisk {
        let state = self.state();
        let (report, received_at, age) = match &state.disk {
            Some((report, at, instant)) => (
                Some(report.clone()),
                Some(at.clone()),
                Some(instant.elapsed()),
            ),
            None => (None, None, None),
        };
        ProvidedDisk {
            runner: self.name.clone(),
            report,
            received_at,
            age,
            lost: state.lost.is_some(),
        }
    }

    fn take_waiting(
        &self,
        run_id: &str,
        daemon_root: &Path,
        secondaries: &[(PathBuf, PathBuf, String)],
    ) -> anyhow::Result<()> {
        let url = files::push_url(daemon_root).ok_or_else(|| {
            anyhow!(
                "{} has no `origin` to push the Run's branch to",
                daemon_root.display()
            )
        })?;
        let branch = format!("pdo/run-{run_id}");
        let worktree =
            pdo_workspace::domain::worktree_layout::worktree_dir_for_run(daemon_root, run_id);
        let push = self.git_credentials(run_id, &url, false);
        let env: Vec<_> = push.env.clone().into_iter().collect();
        files::push_branch(&worktree, &url, &branch, &env)
            .context("push the Run's branch for its Runner")
            .map_err(|e| {
                let doing = format!("pushing the Run's branch to {}", shown_remote(&url));
                Self::naming_refusal(&url, &push, &doing, e)
            })?;
        // Pushed: a failure from here deletes it again (`unpush_run`).
        self.state().runs.entry(run_id.to_string()).or_default().url = Some(url);
        self.take_over(run_id, daemon_root, secondaries)
            .map_err(|e| e.context(format!("the Runner `{}` could not take the Run", self.name)))
    }

    fn push_resume_point(
        &self,
        run_id: &str,
        working_dir: &Path,
        git_ref: &str,
        message: &str,
        conversation: Option<&ConversationQuery>,
    ) -> anyhow::Result<Option<String>> {
        self.push_resume_point_of(run_id, (working_dir, git_ref, message), conversation)
    }

    fn restore_resume_point(
        &self,
        run_id: &str,
        working_dir: &Path,
        refs: &[String],
    ) -> anyhow::Result<Option<String>> {
        self.restore_resume_point_of(run_id, working_dir, refs)
    }

    fn send_conversation(&self, query: &ConversationQuery) -> anyhow::Result<bool> {
        self.send_conversation_of(query)
    }

    fn delete_resume_points(&self, run_id: &str, daemon_root: &Path) -> anyhow::Result<usize> {
        self.delete_resume_points_of(run_id, daemon_root)
    }

    fn reset_mirror(&self, run_id: &str, daemon_root: &Path) -> anyhow::Result<Option<String>> {
        let Some(url) = files::push_url(daemon_root) else {
            return Ok(None);
        };
        let env = self.git_env(run_id, &url, false);
        let worktree =
            pdo_workspace::domain::worktree_layout::worktree_dir_for_run(daemon_root, run_id);
        let branch = format!("pdo/run-{run_id}");
        files::follow_branch(&worktree, &url, &branch, &env).map(Some)
    }
}
