//! The Secrets confiés of a Run on a provided Runner (revision 11): sent over
//! its link as they are given, and all again to a Runner that takes the Run
//! (its first launch there, a Reprise), from the copy the daemon's machine
//! keeps. The Runner erases its own, told that the Run ended.

use anyhow::{bail, Context};

use super::RemoteRunner;
use crate::application::secrets::Secrets;
use crate::domain::contract::{RunnerRequest, SecretOp, SecretValue, PRIVATE_DIR_REVISION};

impl RemoteRunner {
    fn secret_op(&self, run_id: &str, op: SecretOp) -> anyhow::Result<serde_json::Value> {
        // Its revision is known once its link is open.
        self.link()?;
        let revision = self.state().revision;
        if revision < PRIVATE_DIR_REVISION {
            bail!(
                "the Runner `{}` is too old to keep a Run's secrets (runner contract revision \
                 {revision}, {PRIVATE_DIR_REVISION} needed): update its pdo",
                self.name
            );
        }
        let request = RunnerRequest::Secrets {
            run_id: run_id.to_string(),
            op,
        };
        self.request(request, self.wiring.timeouts.command)
    }

    fn secrets_sent(&self, run_id: &str, sent: bool) {
        if let Some(run) = self.state().runs.get_mut(run_id) {
            run.secrets_sent = sent;
        }
    }

    /// Before a launch: every secret of the Run on the Runner, unless this
    /// daemon knows they are since it was cloned there.
    pub(super) fn send_secrets(&self, run_id: &str) -> anyhow::Result<()> {
        let sent = self
            .state()
            .runs
            .get(run_id)
            .is_some_and(|r| r.secrets_sent);
        if sent {
            return Ok(());
        }
        // Said first: one given meanwhile that fails says it otherwise.
        self.secrets_sent(run_id, true);
        let kept = self.wiring.local.secrets_kept(run_id)?;
        for (name, value) in kept {
            self.secret_op(
                run_id,
                SecretOp::Put {
                    name: name.clone(),
                    value,
                },
            )
            .with_context(|| format!("send the Run's secret {name}"))
            .inspect_err(|_| self.secrets_sent(run_id, false))?;
        }
        Ok(())
    }

    /// Whether the Run is cloned on the Runner: before, its secrets wait on
    /// the daemon's machine for its first launch.
    fn holds(&self, run_id: &str) -> bool {
        self.placement(run_id).is_ok()
    }
}

impl Secrets for RemoteRunner {
    fn put_secret(&self, run_id: &str, name: &str, value: &SecretValue) -> anyhow::Result<()> {
        if !self.holds(run_id) {
            return Ok(());
        }
        let op = SecretOp::Put {
            name: name.to_string(),
            value: value.clone(),
        };
        self.secret_op(run_id, op)
            .map(|_| ())
            // The next launch sends the daemon's copy.
            .inspect_err(|_| self.secrets_sent(run_id, false))
    }

    fn secret_names(&self, run_id: &str) -> anyhow::Result<Vec<String>> {
        if !self.holds(run_id) {
            return self.wiring.local.secret_names(run_id);
        }
        Ok(serde_json::from_value(
            self.secret_op(run_id, SecretOp::Names)?,
        )?)
    }

    /// Its own, once told that the Run ended.
    fn remove_secrets(&self, _run_id: &str) -> anyhow::Result<()> {
        Ok(())
    }

    fn secrets_kept(&self, run_id: &str) -> anyhow::Result<Vec<(String, SecretValue)>> {
        self.wiring.local.secrets_kept(run_id)
    }
}
