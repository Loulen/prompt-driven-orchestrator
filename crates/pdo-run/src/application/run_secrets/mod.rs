//! The **Secrets confiés** of a Run (CONTEXT.md): given by whoever can answer
//! one of its nodes, kept on the Runner that has the Run (its Dossier privé),
//! listed by name, erased when the Run ends. The log gets the name alone; the
//! value is in no message, no log line and no error.
//!
//! A node asks for one in [`request`]; given, it resumes.
//!
//! What finds a value again in the Transcript gardé is kept apart, longer
//! than the value ([`fingerprints`]): the archive masks it, days after the
//! Run ended.

pub(crate) mod fingerprints;
pub mod request;

use std::sync::Arc;

use axum::response::Response;
use pdo_harness::domain::secret_mask::SHORTEST_DECLARED;
use pdo_kernel::authorization::Denied;
use pdo_kernel::Actor;
use pdo_runner::domain::contract::SecretValue;
use pdo_workspace::domain::declared_env::secret_name_refusal;
use serde::Serialize;
use tracing::warn;

use crate::application::events::{append_event, load_projected, reload_run_state};
use crate::application::gesture;
use crate::application::operations::on_node;
use crate::domain::event::{Event, EventKind};
use crate::domain::state::{GivenSecret, RunState, SecretRequest};
use crate::Runs;

/// The longest value taken: a key file, not a document.
pub const LONGEST_VALUE: usize = 64 * 1024;

/// Why a secret is not taken.
pub enum SecretRefusal {
    Denied(Denied),
    /// No such Run, or its log cannot be read: that answer.
    Unread(Box<Response>),
    /// The name or the value cannot be one.
    Invalid(String),
    /// The Run ended: its secrets are erased, it takes none.
    Ended,
    /// It could not be kept: why, without the value.
    NotKept(String),
}

/// The secrets of a Run, as its nodes can use them.
#[derive(Debug, Serialize)]
pub struct SecretList {
    pub secrets: Vec<ListedSecret>,
    /// Those erased when the Run ended, not given again since.
    pub erased: Vec<String>,
    /// Those its nodes requested, and what became of each request.
    pub requests: Vec<SecretRequest>,
    /// Why the Runner could not be asked: `secrets` is then what the log
    /// says it was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unchecked: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ListedSecret {
    pub name: String,
    /// When and by whom it was given, from the log.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub given_by: Option<Actor>,
}

impl From<GivenSecret> for ListedSecret {
    fn from(given: GivenSecret) -> Self {
        Self {
            name: given.name,
            given_at: Some(given.given_at),
            given_by: given.given_by,
        }
    }
}

/// Why `value` cannot be a secret, without a word of it.
fn value_refusal(value: &str) -> Option<String> {
    if value.trim().is_empty() {
        return Some("the secret is empty".into());
    }
    if value.trim().len() < SHORTEST_DECLARED {
        return Some(format!(
            "the secret is too short: under {SHORTEST_DECLARED} characters it cannot be masked \
             in the transcripts"
        ));
    }
    if value.len() > LONGEST_VALUE {
        return Some(format!(
            "the secret is too long: {} KiB at most",
            LONGEST_VALUE / 1024
        ));
    }
    value
        .contains('\0')
        .then(|| "the secret holds a NUL byte: no variable can carry it".into())
}

impl Runs {
    /// Give `run_id` the secret `name`, over the one of that name: its nodes
    /// can use it once this returned, and those that wait for it resume.
    pub async fn give_secret(
        self: &Arc<Self>,
        actor: &Actor,
        run_id: &str,
        name: &str,
        value: &str,
    ) -> Result<(), SecretRefusal> {
        let loaded = load_projected(self, run_id).await;
        self.may_give(actor, run_id, loaded.as_ref().ok().map(|(_, run)| run))
            .await
            .map_err(SecretRefusal::Denied)?;
        loaded.map_err(SecretRefusal::Unread)?;
        if let Some(refusal) = secret_name_refusal(name).or_else(|| value_refusal(value)) {
            return Err(SecretRefusal::Invalid(refusal));
        }

        // One at a time in a Run, and never while the end of the Run erases.
        let alone = self.secret_locks.of(run_id).write_owned().await;
        let (_, run) = load_projected(self, run_id)
            .await
            .map_err(SecretRefusal::Unread)?;
        if run.status.is_terminal() {
            return Err(SecretRefusal::Ended);
        }
        self.keep_secret(run_id, name, value).await?;
        let given = Event {
            id: None,
            run_id: run_id.to_string(),
            ts: pdo_kernel::clock::now_iso(),
            kind: EventKind::RunSecretGiven,
            node_id: None,
            iter: None,
            payload: Some(serde_json::json!({ "name": name })),
        };
        gesture::by(actor, run_id, append_event(self, &given))
            .await
            .map_err(|e| SecretRefusal::NotKept(format!("{e:#}")))?;

        // It ended meanwhile: whatever tidied it may have come before this one.
        if self.has_ended(run_id).await {
            crate::application::end_of_run::tidy_on_terminal(self, run_id).await;
            self.erase(run_id).await;
            return Err(SecretRefusal::Ended);
        }
        drop(alone);
        self.tell_all(actor, run_id, name).await;
        Ok(())
    }

    /// Whoever can answer one of the Run's nodes: the refusal of the last
    /// one asked otherwise. A Run that cannot be read is asked about too, so
    /// that nobody learns from the answer whether it exists.
    async fn may_give(
        &self,
        actor: &Actor,
        run_id: &str,
        run: Option<&RunState>,
    ) -> Result<(), Denied> {
        let mut nodes: Vec<&str> = run
            .into_iter()
            .flat_map(|run| run.node_defs.iter().map(|node| node.id.as_str()))
            .collect();
        if nodes.is_empty() {
            nodes.push("-");
        }
        let mut answer = Ok(());
        for node in nodes {
            answer = self
                .authorize(actor, &on_node("send_text", run_id, node))
                .await;
            if answer.is_ok() {
                break;
            }
        }
        answer
    }

    /// What finds the value again first: a node may print it as soon as the
    /// Runner has it.
    async fn keep_secret(
        &self,
        run_id: &str,
        name: &str,
        value: &str,
    ) -> Result<(), SecretRefusal> {
        let durable = self.durable_run_dir(run_id);
        let runner = self.runner_link().runner().clone();
        let (run_id, name, value) = (run_id.to_string(), name.to_string(), value.to_string());
        let kept = tokio::task::spawn_blocking(move || {
            if let Some(durable) = durable {
                fingerprints::remember(&durable, &value).map_err(|e| {
                    format!("what masks it in the transcripts cannot be written: {e}")
                })?;
            }
            runner
                .put_secret(&run_id, &name, &SecretValue::new(value))
                .map_err(|e| format!("{e:#}"))
        })
        .await;
        kept.map_err(|_| "its writing stopped".to_string())
            .and_then(|kept| kept)
            .map_err(SecretRefusal::NotKept)
    }

    /// The secrets the nodes of `run_id` can use, asked of its Runner.
    pub async fn list_secrets(&self, run_id: &str) -> Result<SecretList, Box<Response>> {
        let (_, run) = load_projected(self, run_id).await?;
        let mut list = SecretList {
            secrets: run.secrets.given.into_iter().map(Into::into).collect(),
            erased: run.secrets.erased,
            requests: run.secrets.requests,
            unchecked: None,
        };
        if run.status.is_terminal() {
            return Ok(list);
        }
        let runner = self.runner_link().runner().clone();
        let id = run_id.to_string();
        let asked = tokio::task::spawn_blocking(move || runner.secret_names(&id)).await;
        match asked {
            Ok(Ok(names)) => {
                let mut given = std::mem::take(&mut list.secrets);
                list.secrets = names
                    .into_iter()
                    .map(|name| match given.iter().position(|s| s.name == name) {
                        Some(at) => given.swap_remove(at),
                        None => ListedSecret {
                            name,
                            given_at: None,
                            given_by: None,
                        },
                    })
                    .collect();
            }
            Ok(Err(e)) => list.unchecked = Some(format!("{e:#}")),
            Err(e) => list.unchecked = Some(e.to_string()),
        }
        Ok(list)
    }

    async fn has_ended(&self, run_id: &str) -> bool {
        reload_run_state(self, run_id)
            .await
            .is_some_and(|(_, run)| run.status.is_terminal())
    }

    /// Erase the secrets of `run_id` on the daemon's machine. The caller
    /// holds the Run's secrets alone and saw it ended.
    async fn erase(&self, run_id: &str) {
        let runner = self.runner_link().runner().clone();
        let id = run_id.to_string();
        match tokio::task::spawn_blocking(move || runner.remove_secrets(&id)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => warn!("run {run_id}: its secrets are not erased: {e:#}"),
            Err(e) => warn!("run {run_id}: the erasing of its secrets stopped: {e}"),
        }
    }
}

/// `run_id` ended: its secrets are erased, unless it was reopened since. The
/// provided Runner that holds the Run erases its own, told that it ended.
pub(crate) async fn erase_on_end(state: &Runs, run_id: &str) {
    let _alone = state.secret_locks.of(run_id).write_owned().await;
    if state.has_ended(run_id).await {
        state.erase(run_id).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_that_cannot_be_kept_or_masked_is_refused_without_a_word_of_it() {
        for refused in ["", "  \n", "abc", "zebra\0zebra", &"zebra".repeat(20_000)] {
            let refusal = value_refusal(refused).expect("refused");
            assert!(!refusal.contains("zebra"), "{refusal}");
        }
        for taken in ["abcd", "line one\nline two\n", " padded "] {
            assert_eq!(value_refusal(taken), None);
        }
    }
}
