//! The Dossier privé of a Run on a provided Runner (revision 11): the Runner
//! writes its path in the environment the daemon marks.

use anyhow::bail;

use super::RemoteRunner;
use crate::domain::contract::private_dir::names_private_dir;
use crate::domain::contract::PRIVATE_DIR_REVISION;

impl RemoteRunner {
    /// Refuse a launch whose environment names the Run's Dossier privé on a
    /// Runner that would hand the mark over as it is: a session started
    /// without its own configuration may well take the machine's.
    pub(super) fn check_private_dir(&self, env: &[(String, String)]) -> anyhow::Result<()> {
        let names = names_private_dir(env);
        if names.is_empty() {
            return Ok(());
        }
        // Its revision is known once its link is open.
        self.link()?;
        let revision = self.state().revision;
        if revision >= PRIVATE_DIR_REVISION {
            return Ok(());
        }
        let named = match names.as_slice() {
            [name] => format!("the variable {name} names"),
            names => format!("the variables {} name", names.join(", ")),
        };
        bail!(
            "the Runner `{}` is too old to give a Run its private folder, which {named} \
             (runner contract revision {revision}, {PRIVATE_DIR_REVISION} needed): update its pdo",
            self.name
        )
    }
}
