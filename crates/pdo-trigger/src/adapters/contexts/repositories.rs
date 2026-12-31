//! The repositories a Trigger names, through the workspace's git port and the
//! Run's write-boundary rule.

use std::path::PathBuf;
use std::sync::Arc;

use pdo_kernel::extension_host::{ExtensionHost, GitOperationKind};
use pdo_kernel::Actor;
use pdo_run::application::create_run::needed_remote_refusal;
use pdo_run::application::run_queue::refusal_text;
use pdo_workspace::application::ports::Git;
use pdo_workspace::application::target_repo::required_target_repo;
use pdo_workspace::application::{cut_after, fetch_for, FETCH_TIMEOUT};
use pdo_workspace::domain::remote_reads::{CutOutcome, CutReads};
use tokio::task::JoinSet;
use tracing::warn;

use crate::application::ports::{BoxFuture, FetchTarget, Repositories, RunNotStarted};

/// The repositories on this host, reached with git (the workspace's port),
/// with the credentials the extensions provide.
#[derive(Clone)]
pub struct GitRepositories {
    git: Arc<dyn Git>,
    host: Arc<dyn ExtensionHost>,
}

impl GitRepositories {
    pub fn new(git: Arc<dyn Git>, host: Arc<dyn ExtensionHost>) -> Self {
        Self { git, host }
    }
}

impl Repositories for GitRepositories {
    fn required(&self, field: Option<&str>) -> Result<PathBuf, String> {
        required_target_repo(field)
    }

    fn refresh<'a>(
        &'a self,
        targets: &'a [FetchTarget],
        editor: &'a Actor,
        project: Option<&'a str>,
    ) -> BoxFuture<'a, Result<CutReads, RunNotStarted>> {
        Box::pin(self.fetch_before_cut(targets, editor, project))
    }
}

impl GitRepositories {
    /// Fetch every remote of every repository a Trigger fire will cut from, before
    /// the cut (#804, ADR-0070 §1), for `editor`: the repositories side by side,
    /// as their remotes are, so a silent host holds the tick for one fetch timeout.
    /// Answers what the **primary**'s reads leave the Run to say.
    ///
    /// The one failure that stops the fire is a repository with several remotes
    /// whose branch comes from one that was not read, as at any creation of a Run.
    /// Any other failure NEVER does: the Run is cut from the last state known
    /// locally and carries the reason, because losing a scheduled fire to a network
    /// blip is the worse outcome by far (spec #801, story 21).
    /// Never a fast-forward either, in any of these repos: there is nobody at a
    /// Trigger to arbitrate one (ADR-0070 §2). A refused fetch names whose
    /// credentials were refused.
    ///
    /// A secondary's failure is logged, not surfaced: its base ref is pinned to a SHA
    /// the moment after, and the Run detail states freshness for the source branch —
    /// one repo, one sentence. A path that is not a repository is skipped rather than
    /// reported, because the create chokepoint is about to refuse the fire naming that
    /// very path, and a git-remote error here would bury that message under a fetch
    /// one.
    async fn fetch_before_cut(
        &self,
        targets: &[FetchTarget],
        editor: &Actor,
        project: Option<&str>,
    ) -> Result<CutReads, RunNotStarted> {
        let mut fetches = JoinSet::new();
        for (index, target) in targets.iter().cloned().enumerate() {
            let (this, editor) = (self.clone(), editor.clone());
            let project = project.map(str::to_string);
            fetches.spawn(async move {
                let outcome = this.fetch_one(&target, &editor, project.as_deref()).await;
                (index, outcome)
            });
        }
        let mut outcomes: Vec<Option<CutOutcome>> = vec![None; targets.len()];
        while let Some(fetched) = fetches.join_next().await {
            if let Ok((index, outcome)) = fetched {
                outcomes[index] = outcome;
            }
        }

        let mut primary = CutReads::default();
        for (index, outcome) in outcomes.into_iter().enumerate() {
            let reads = match outcome {
                None => continue,
                Some(Ok(reads)) => reads,
                Some(Err(unread)) => {
                    let refusal = needed_remote_refusal(&unread);
                    let reason = refusal_text(&refusal.reason, refusal.remedy.as_deref());
                    return Err(RunNotStarted::refused(reason));
                }
            };
            if index == 0 {
                primary = reads;
                continue;
            }
            let path = &targets[index].repo;
            if let Some(error) = &reads.error {
                warn!(
                    "trigger fire: pre-cut fetch of secondary repo {path} failed: {}",
                    error.message
                );
            }
            for remote in &reads.unread {
                warn!(
                    "trigger fire: remote `{}` of secondary repo {path} was not read: {}",
                    remote.remote, remote.message
                );
            }
        }
        Ok(primary)
    }

    /// Fetch `target`; `None` when it is no repository.
    async fn fetch_one(
        &self,
        target: &FetchTarget,
        editor: &Actor,
        project: Option<&str>,
    ) -> Option<CutOutcome> {
        let repo = self.git.validate_repository(&target.repo).ok()?;
        let reads = fetch_for(
            &*self.git,
            &*self.host,
            &repo,
            editor,
            GitOperationKind::TriggerFetch,
            project,
            FETCH_TIMEOUT,
        )
        .await;
        Some(cut_after(
            &*self.git,
            &repo,
            target.branch.as_deref(),
            &reads,
        ))
    }
}
