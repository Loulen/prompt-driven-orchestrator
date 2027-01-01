//! A Run without a repository on a provided Runner (revision 12): nothing is
//! pushed nor cloned, the Runner makes its folder; the daemon's copy is the
//! Run's own run dir, whose artifacts and conversations are mirrored as those
//! of any other Run.

use std::path::Path;

use tracing::info;

use super::RemoteRunner;
use crate::application::registry::CannotHost;
use crate::domain::contract::{PrepareRun, RunPrepared, RunnerRequest, NO_REPOSITORY_REVISION};
use crate::domain::placement::{run_of_path, without_repository, Placement};

impl RemoteRunner {
    /// Whether the Runner can carry `run_id`, a Run without a repository
    /// rooted at `run_dir`. One that cannot be reached is not refused here:
    /// its preparation says why it failed.
    pub(super) fn hosts_without_repository(
        &self,
        run_id: &str,
        run_dir: &Path,
    ) -> Result<(), CannotHost> {
        if !without_repository(run_dir, run_id) || run_of_path(run_dir).as_deref() != Some(run_id) {
            return Err(CannotHost::never(format!(
                "the Run keeps its folder in {}, which no other machine can stand for",
                run_dir.display()
            )));
        }
        match self.revision_too_old() {
            Ok(Some(why)) => Err(CannotHost::too_old(why)),
            Ok(None) | Err(_) => Ok(()),
        }
    }

    /// Why the Runner is too old for a Run without a repository, its link
    /// opened when there is none; `None` when it is not.
    fn revision_too_old(&self) -> anyhow::Result<Option<String>> {
        self.link()?;
        let revision = self.state().revision;
        Ok((revision < NO_REPOSITORY_REVISION).then(|| {
            format!(
                "its pdo is too old for a Run without a repository (runner contract revision \
                 {revision}, {NO_REPOSITORY_REVISION} needed)"
            )
        }))
    }

    /// Have the Runner make the folder of `run_id`, rooted here at `run_dir`;
    /// one it has there keeps its files when the Run never left it (`stayed`).
    pub(super) fn prepare_without_repository(
        &self,
        run_id: &str,
        run_dir: &Path,
        stayed: bool,
    ) -> anyhow::Result<()> {
        if let Some(why) = self.revision_too_old()? {
            anyhow::bail!("the Runner `{}` cannot take it: {why}", self.name);
        }
        let value = self.request(
            RunnerRequest::PrepareRun(PrepareRun {
                run_id: run_id.to_string(),
                clone_url: None,
                branch: String::new(),
                fork_sha: None,
                git_env: Vec::new(),
                identity: Default::default(),
                reset_to: None,
                keep_folder: stayed,
            }),
            self.wiring.timeouts.long,
        )?;
        let prepared: RunPrepared = serde_json::from_value(value)?;
        info!(
            "run {run_id}: its folder {} on Runner `{}` under {}{}",
            if prepared.kept_folder { "kept" } else { "made" },
            self.name,
            prepared.workspace_root.display(),
            prepared.how()
        );
        let mut state = self.state();
        let run = state.runs.entry(run_id.to_string()).or_default();
        run.placement = Some(Placement::new(run_dir, &prepared.workspace_root));
        run.address = None;
        run.prepared = Some(prepared);
        run.secrets_sent = false;
        Ok(())
    }
}
