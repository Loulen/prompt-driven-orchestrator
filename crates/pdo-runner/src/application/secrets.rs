//! The Secrets confiés of a Run (CONTEXT.md, *Secret confié*) on its Runner:
//! files of its Dossier privé, which its nodes read and nobody else does.

use crate::domain::contract::SecretValue;

/// What the decision side asks of a Runner about the secrets given to a Run.
/// No error says a value.
pub trait Secrets: Send + Sync {
    /// Keep the secret `name` of `run_id`, over the one of that name.
    fn put_secret(&self, run_id: &str, name: &str, value: &SecretValue) -> anyhow::Result<()>;

    /// The names of the secrets the nodes of `run_id` can use now, sorted.
    fn secret_names(&self, run_id: &str) -> anyhow::Result<Vec<String>>;

    /// Erase the secrets of `run_id`, the rest of its Dossier privé kept:
    /// done when there is none.
    fn remove_secrets(&self, run_id: &str) -> anyhow::Result<()>;

    /// The secrets of `run_id` with their values, as the daemon's machine
    /// keeps them: what a provided Runner that takes the Run is given.
    fn secrets_kept(&self, run_id: &str) -> anyhow::Result<Vec<(String, SecretValue)>>;
}
