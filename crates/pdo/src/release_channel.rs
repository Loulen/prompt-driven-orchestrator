//! The release channel a binary declares: where it checks for updates.

use pdo_platform::domain::release_channel::UpdateChannel;

/// Where a binary checks for its updates, which version it declares installed,
/// and how it updates itself: its release channel.
///
/// A distribution (a binary that calls [`serve`] with its own extensions) is
/// not the vanilla `pdo`: its version is its own, its releases are published
/// elsewhere, and the vanilla upgrade command would replace it with a `pdo`
/// that has none of its extensions. It declares its channel with
/// [`Config::with_release_channel`]; the daemon then never tries to detect how
/// the binary was installed (Homebrew path, cargo-dist receipt).
///
/// ```no_run
/// # async fn start() -> anyhow::Result<()> {
/// let config = pdo::Config::from_cli(None, 5172)?.with_release_channel(pdo::ReleaseChannel {
///     name: "acme-pdo".into(),
///     installed_version: "0.3.0".into(),
///     source_url: Some("https://api.github.com/repos/acme/acme-pdo/releases/latest".into()),
///     upgrade_command: Some("brew update && brew upgrade acme/tap/acme-pdo".into()),
/// });
/// pdo::serve(config, vec![]).await?.wait().await
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseChannel {
    /// Shown in the UI (`acme-pdo`…), next to the version of the core the
    /// binary is built on. `PDO` is the vanilla binary's name.
    pub name: String,
    /// The version compared with the releases of `source_url`: the
    /// distribution's, not the core's.
    pub installed_version: String,
    /// An endpoint in the format of GitHub's `releases/latest` (a JSON object
    /// with a `tag_name`); the release notes are read from the same URL without
    /// its `/latest`. `None`: no version check. The operator's
    /// `PDO_UPDATE_SOURCE_URL` still wins over it.
    pub source_url: Option<String>,
    /// The command the Update button shows and runs, detached from the daemon,
    /// before the service is reinstalled and restarted. `None`: no Update
    /// button, only the reason.
    pub upgrade_command: Option<String>,
}

impl ReleaseChannel {
    /// The platform's view of the channel. Not a `From` impl: that would put a
    /// type of an uncovered crate into the semver-covered surface.
    pub(crate) fn into_update_channel(self) -> UpdateChannel {
        UpdateChannel::declared(
            self.name,
            self.installed_version,
            self.source_url,
            self.upgrade_command,
        )
    }
}
