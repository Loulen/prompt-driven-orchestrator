//! The Run of a session an extension opened, on a provided Runner (revision
//! 13): an older one would launch its agent as a node's.

use anyhow::bail;

use super::RemoteRunner;
use crate::application::registry::CannotHost;
use crate::domain::contract::SESSION_RUN_REVISION;

impl RemoteRunner {
    /// Whether the Runner launches the agent of a session. One that cannot be
    /// reached is not refused here: its preparation says why it failed.
    pub(super) fn hosts_sessions(&self) -> Result<(), CannotHost> {
        match self.too_old_for_sessions() {
            Ok(Some(why)) => Err(CannotHost::too_old(why)),
            Ok(None) | Err(_) => Ok(()),
        }
    }

    /// Refuse to launch the agent of a session on a Runner that would take it
    /// for a node's.
    pub(super) fn check_session_run(&self) -> anyhow::Result<()> {
        match self.too_old_for_sessions()? {
            Some(why) => bail!("the Runner `{}` cannot take it: {why}", self.name),
            None => Ok(()),
        }
    }

    /// Why the Runner is too old for the Run of a session, its link opened when
    /// there is none; `None` when it is not.
    fn too_old_for_sessions(&self) -> anyhow::Result<Option<String>> {
        self.link()?;
        let revision = self.state().revision;
        Ok((revision < SESSION_RUN_REVISION).then(|| {
            format!(
                "its pdo is too old for the session of an extension (runner contract revision \
                 {revision}, {SESSION_RUN_REVISION} needed)"
            )
        }))
    }
}
