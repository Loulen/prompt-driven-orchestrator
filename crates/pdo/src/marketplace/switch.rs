//! Changing the version of an installed extension: an update, a roll back, any
//! published version. The Source is read, the version checked, the
//! Administrator's confirmation required when the change has consequences,
//! then the supervisor swaps the process (`installed/swap.rs`).

use crate::installed::{is_reserved_id, Candidate, ExtensionKind, ExtensionView, Refusal};

use super::catalogue::{incompatibility, Instance, Published};
use super::error::MarketError;
use super::install::declared_of;
use super::manifest::numbers;
use super::service::Marketplace;
use super::view::{SwitchRequest, UpdatePhase, UpdatingView};

impl Marketplace {
    /// Make the installed extension `request.id` run `request.version` of its
    /// Source: the same data, no restart of PDO. A version that is on disk
    /// (it ran before) is not downloaded again. Refused, the previous version
    /// runs.
    pub async fn switch(&self, request: &SwitchRequest) -> Result<ExtensionView, MarketError> {
        self.read_missing().await?;
        let (_, versions) = self.published(&request.source, &request.id)?;
        let published = versions
            .iter()
            .find(|p| p.manifest.version == request.version)
            .ok_or_else(|| {
                MarketError::NotFound(format!(
                    "`{}` publishes no version {} of `{}`",
                    request.source, request.version, request.id
                ))
            })?;
        let current = self
            .supervisor
            .list()
            .into_iter()
            .find(|e| e.kind == ExtensionKind::Installed && e.id == request.id)
            .ok_or_else(|| MarketError::Refused(Refusal::UnknownId(request.id.clone())))?;
        if current.version == request.version {
            return Err(MarketError::Invalid(format!(
                "`{}` already runs {}",
                request.id, request.version
            )));
        }
        let problem = {
            let is_compiled = |id: &str| self.supervisor.is_compiled(id);
            let instance = Instance {
                target: self.target,
                is_compiled: &is_compiled,
                is_reserved: &is_reserved_id,
            };
            incompatibility(published, &instance)
        };
        if let Some(problem) = problem {
            return Err(MarketError::Incompatible(problem.reason));
        }
        let consequences = consequences(&current, &request.version);
        if !request.confirmed && !consequences.is_empty() {
            return Err(MarketError::Refused(Refusal::Consequences(consequences)));
        }
        self.begin(&request.id, &request.version)?;
        let outcome = self.swap(request, published).await;
        self.updating().remove(&request.id);
        self.supervisor.announce_changed();
        outcome
    }

    /// Show that a change of version of `id` started; refused when one is
    /// already going on.
    fn begin(&self, id: &str, version: &str) -> Result<(), MarketError> {
        {
            let mut updating = self.updating();
            if updating.contains_key(id) {
                return Err(MarketError::Invalid(format!(
                    "`{id}` is already being changed to another version"
                )));
            }
            updating.insert(
                id.to_string(),
                UpdatingView {
                    version: version.to_string(),
                    phase: UpdatePhase::Downloading,
                },
            );
        }
        self.supervisor.announce_changed();
        Ok(())
    }

    async fn swap(
        &self,
        request: &SwitchRequest,
        published: &Published,
    ) -> Result<ExtensionView, MarketError> {
        let on_disk = self
            .supervisor
            .versions_on_disk(&request.id)
            .contains(&request.version);
        if on_disk {
            self.starting(&request.id);
            return Ok(self
                .supervisor
                .switch_version(
                    &request.id,
                    Candidate::OnDisk,
                    &request.source,
                    &published.tag,
                    &declared_of(&published.manifest),
                )
                .await?);
        }
        let token = self.store()?.token(&request.source);
        let staging = self.supervisor.new_staging()?;
        let outcome = async {
            let declared = self
                .download_into(published, token.as_ref(), &staging)
                .await?;
            self.starting(&request.id);
            Ok(self
                .supervisor
                .switch_version(
                    &request.id,
                    Candidate::Staged(staging.clone()),
                    &request.source,
                    &published.tag,
                    &declared,
                )
                .await?)
        }
        .await;
        if outcome.is_err() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        outcome
    }

    fn starting(&self, id: &str) {
        if let Some(updating) = self.updating().get_mut(id) {
            updating.phase = UpdatePhase::Starting;
        }
        self.supervisor.announce_changed();
    }

    pub(super) fn updating(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<String, UpdatingView>> {
        self.updating.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// What the Administrator must confirm before `current` runs `target`: a roll
/// back may leave content the older version cannot read, and an extension that
/// answers authorization or identity refuses those requests while it is replaced.
fn consequences(current: &ExtensionView, target: &str) -> Vec<String> {
    let mut what = Vec::new();
    if let (Some(from), Some(to)) = (numbers(&current.version), numbers(target)) {
        if to < from {
            what.push(format!(
                "Content written by {} may not read in {target}.",
                current.version
            ));
        }
    }
    if current.answers_rights {
        what.push(
            "It decides who may do what: those requests are refused while it is replaced."
                .to_string(),
        );
    }
    what
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::installed::{ExtensionKind, ExtensionState};

    fn view(version: &str, answers_rights: bool) -> ExtensionView {
        ExtensionView {
            id: "x".into(),
            name: "X".into(),
            version: version.into(),
            kind: ExtensionKind::Installed,
            state: ExtensionState::Running,
            detail: None,
            source: "a/b".into(),
            pid: None,
            restart: None,
            data_dir: None,
            answers_rights,
        }
    }

    #[test]
    fn an_update_of_an_ordinary_extension_asks_nothing() {
        assert!(consequences(&view("1.2.0", false), "1.3.0").is_empty());
    }

    #[test]
    fn a_roll_back_names_what_may_not_read() {
        let what = consequences(&view("1.2.0", false), "1.1.4");
        assert_eq!(what, ["Content written by 1.2.0 may not read in 1.1.4."]);
    }

    #[test]
    fn an_extension_that_answers_rights_always_asks() {
        assert_eq!(consequences(&view("1.2.0", true), "1.3.0").len(), 1);
        assert_eq!(consequences(&view("1.2.0", true), "1.0.0").len(), 2);
    }
}
