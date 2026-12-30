//! Writing the guard of a Trigger: `trigger` × `write_guard`, asked beside the
//! Operation on the Trigger itself. A guard is a command that runs on the
//! daemon's machine, so an extension may let someone edit a Trigger without
//! letting them say what it runs there.
//!
//! It is asked when a guard is set (a Trigger created with one included),
//! changed, removed or tried, and when the Trigger that has one changes
//! repository, the place the guard runs in ([`moves_guard`]). Never when both
//! are left as they are: whoever may edit the Trigger renames or reschedules
//! it, and its guard keeps running, whoever wrote it. Setting, changing,
//! removing and trying each leave their own row in the audit journal.

use std::path::Path;

use pdo_kernel::{Actor, Operation, Verb};
use pdo_platform::domain::audit::ActorHint;
use serde_json::json;

use super::{operation, TriggerError, WRITE_GUARD};
use crate::domain::rules;
use crate::domain::trigger::Trigger;
use crate::Triggers;

/// What a gesture does to a Trigger's guard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GuardChange {
    before: Option<String>,
    after: Option<String>,
}

impl GuardChange {
    /// From the guard `before` to `after`, a blank one being none; `None` when
    /// they are the same, byte for byte.
    pub(crate) fn between(before: Option<&str>, after: Option<&str>) -> Option<Self> {
        let guard = |raw: Option<&str>| rules::non_blank(raw.map(str::to_string));
        let (before, after) = (guard(before), guard(after));
        (before != after).then_some(Self { before, after })
    }

    /// The guard the Trigger has once it is made.
    pub(crate) fn after(&self) -> Option<String> {
        self.after.clone()
    }

    /// Its row in the audit journal.
    fn action(&self) -> &'static str {
        match (&self.before, &self.after) {
            (None, _) => "trigger.guard_set",
            (Some(_), Some(_)) => "trigger.guard_changed",
            (Some(_), None) => "trigger.guard_removed",
        }
    }
}

/// Whether the edit takes the guard of `existing` to another repository.
/// `target_repo` is the one it asks for, `None` when it leaves it. A blank one
/// is no move: the edit is refused for it.
pub(crate) fn moves_guard(existing: &Trigger, target_repo: Option<&str>) -> bool {
    let guarded = rules::non_blank(existing.guard_command.clone()).is_some();
    let asked = target_repo.map(str::trim).filter(|repo| !repo.is_empty());
    let stored = existing.target_repo.as_deref().map(Path::new);
    guarded && asked.is_some_and(|repo| stored != Some(Path::new(repo)))
}

/// `trigger` × `write_guard`, aimed at `id` when the Trigger exists, in
/// `projects`.
fn write_guard(id: Option<&str>, projects: Vec<String>) -> Operation {
    operation(Verb::Action(WRITE_GUARD.to_string()), id).in_projects(projects)
}

impl Triggers {
    /// Whether `actor` may write the guard of the Trigger `id` (`None`: one
    /// being created) in `projects`.
    pub(crate) fn authorize_guard(
        &self,
        actor: &Actor,
        id: Option<&str>,
        projects: Vec<String>,
    ) -> Result<(), TriggerError> {
        Ok(self.authorize(actor, &write_guard(id, projects))?)
    }

    /// Whether `actor` may try a guard in `projects`: the same question, not
    /// recorded as applied, since a try writes no guard.
    pub(crate) fn authorize_guard_try(
        &self,
        actor: &Actor,
        projects: Vec<String>,
    ) -> Result<(), TriggerError> {
        self.extensions()
            .authorize(actor, &write_guard(None, projects))
            .into_result()
            .map_err(TriggerError::Refused)
    }

    /// Journal `change`, made to the Trigger `id`, once it is stored.
    pub(crate) async fn journal_guard(&self, hint: ActorHint, id: &str, change: &GuardChange) {
        let guard = |command: &Option<String>| {
            command
                .as_ref()
                .map(|command| json!({ "guard_command": command }))
        };
        self.journal(
            hint,
            change.action(),
            ("trigger", Some(id)),
            guard(&change.before),
            guard(&change.after),
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guard_left_as_it_is_is_no_change() {
        assert_eq!(GuardChange::between(Some("exit 0"), Some("exit 0")), None);
        assert_eq!(GuardChange::between(None, Some("  ")), None);
        assert_eq!(GuardChange::between(Some(""), None), None);
    }

    #[test]
    fn each_change_has_its_row() {
        let action = |before, after| GuardChange::between(before, after).unwrap().action();
        assert_eq!(action(None, Some("exit 0")), "trigger.guard_set");
        assert_eq!(
            action(Some("exit 0"), Some("exit 0 ")),
            "trigger.guard_changed"
        );
        assert_eq!(action(Some("exit 0"), Some(" ")), "trigger.guard_removed");
    }
}
