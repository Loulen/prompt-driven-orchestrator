//! A Run that waited for a place (API 0.46) goes to the provided Runner its
//! new Affectation names.

use std::path::{Path, PathBuf};

use pdo_extension_api::RunnerId;

use super::RunnerRegistry;
use crate::application::relay::RunOwner;

impl RunnerRegistry {
    /// A Run that waited for a place now goes to `runner` (its Affectation
    /// recorded by [`Self::assign`]): its branch pushed and cloned there
    /// ([`ProvidedRunner::take_waiting`]). `Err` says why it could not; the
    /// caller abandons it ([`Self::abandon_creation`]).
    pub fn take_waiting(
        &self,
        run_id: &str,
        daemon_root: &Path,
        secondaries: &[(PathBuf, PathBuf, String)],
    ) -> anyhow::Result<()> {
        let provided = self
            .provided_for(run_id)
            .ok_or_else(|| anyhow::anyhow!("run {run_id} is on no provided Runner"))?;
        provided.take_waiting(run_id, daemon_root, secondaries)
    }
}

impl RunnerRegistry {
    /// A Run en préparation (CORE-441) whose daemon restarted: it is assigned
    /// to `runner` again, its git operations made for `owner`, before its
    /// preparation resumes with [`Self::take_waiting`].
    pub fn resume_preparation(&self, run_id: &str, runner: &RunnerId, owner: RunOwner) {
        if let Some(provided) = self.fresh(runner) {
            provided.adopt(run_id, owner);
        }
        self.record(run_id, Some(runner.clone()));
    }
}

impl RunnerRegistry {
    /// Why the waiting Run `run_id` waits, as its provider tells `reader`
    /// ([`RunnerProvider::wait_reason`](pdo_extension_api::RunnerProvider::wait_reason)).
    /// `None` without a provider, or when it has nothing to say (no reason, a
    /// blank one, a panic, with a warning): then the Runners too old for the
    /// Run, if any. A blank remedy or link is left unsaid.
    pub fn wait_reason(
        &self,
        run_id: &str,
        reader: Option<&pdo_extension_api::Actor>,
    ) -> Option<pdo_extension_api::WaitReason> {
        let provider = self.provider.as_ref()?;
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            provider.wait_reason(run_id, reader)
        }))
        .unwrap_or_else(|_| {
            tracing::warn!("the Runner provider panicked saying why run {run_id} waits");
            None
        })
        .and_then(said)
        .or_else(|| {
            let why = self.too_old_for(run_id)?;
            Some(
                pdo_extension_api::WaitReason::new(why)
                    .with_remedy("Update the pdo of that Runner"),
            )
        })
    }
}

/// What the provider said, its blank texts (empty or only whitespace) taken
/// as unsaid: no reason, nothing said; no remedy or link, the reason alone.
/// The words said pass unchanged.
fn said(mut why: pdo_extension_api::WaitReason) -> Option<pdo_extension_api::WaitReason> {
    let blank = |text: &str| text.trim().is_empty();
    if blank(&why.reason) {
        return None;
    }
    why.remedy = why.remedy.filter(|remedy| !blank(remedy));
    why.link = why.link.filter(|link| !blank(link));
    why.link_label = why.link_label.filter(|label| !blank(label));
    Some(why)
}

#[cfg(test)]
mod tests {
    use pdo_extension_api::WaitReason;

    use super::said;

    #[test]
    fn a_blank_reason_says_nothing() {
        for blank in ["", "  \t\n"] {
            assert_eq!(said(WaitReason::new(blank)), None, "{blank:?}");
        }
        let with_remedy = WaitReason::new("   ").with_remedy("Add a Runner");
        assert_eq!(said(with_remedy), None);
    }

    #[test]
    fn a_blank_remedy_or_link_is_left_unsaid() {
        let full = WaitReason::new("Full");
        assert_eq!(said(full.clone().with_remedy("  ")), Some(full.clone()));
        assert_eq!(said(full.clone().with_link("")), Some(full));
    }

    #[test]
    fn words_said_pass_unchanged() {
        let why = WaitReason::new(" Full ")
            .with_remedy("Add")
            .with_link("#/profile");
        assert_eq!(said(why.clone()), Some(why));
    }
}
