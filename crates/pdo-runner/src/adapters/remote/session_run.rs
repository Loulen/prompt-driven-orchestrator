//! The Run of a session an extension opened, on a provided Runner (revision
//! 13): an older one would launch its agent as a node's.

use anyhow::bail;

use super::RemoteRunner;
use crate::application::registry::CannotHost;
use crate::domain::contract::{HostedLaunch, SESSION_RUN_REVISION};
use crate::domain::placement::Placement;

impl RemoteRunner {
    /// Whether the Runner launches the agent of a session. One that cannot be
    /// reached is not refused here: its preparation says why it failed.
    pub(super) fn hosts_sessions(&self) -> Result<(), CannotHost> {
        match self.too_old_for_sessions() {
            Ok(Some(why)) => Err(CannotHost::too_old(why)),
            Ok(None) | Err(_) => Ok(()),
        }
    }

    /// The launch of the agent of a session as the Runner reads it, refused on
    /// one that would take it for a node's; nothing for a node's own launch.
    pub(super) fn hosted_to_runner(
        &self,
        p: &Placement,
        hosted: Option<&mut HostedLaunch>,
    ) -> anyhow::Result<()> {
        let Some(hosted) = hosted else {
            return Ok(());
        };
        if let Some(why) = self.too_old_for_sessions()? {
            bail!("the Runner `{}` cannot take it: {why}", self.name);
        }
        hosted.files_in = p.to_runner(&hosted.files_in);
        hosted.live_dir = p.to_runner(&hosted.live_dir);
        Ok(())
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
