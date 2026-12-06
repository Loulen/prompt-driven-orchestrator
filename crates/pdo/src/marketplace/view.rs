//! What the Marketplace screen and the `pdo ext` gestures show: the same JSON
//! for both.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::installed::{ExtensionState, KeptData};

/// How a Source is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum SourceAccess {
    Public,
    /// Read with a token the Administrator entered; the API never returns it.
    Private,
}

/// One Source d'extensions, as Settings › Extensions › Sources shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SourceView {
    /// `owner/name`.
    pub repo: String,
    pub access: SourceAccess,
    /// How many extensions its Releases publish.
    pub extension_count: u32,
    /// When it was last read (RFC 3339), once it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_read_at: Option<String>,
    /// Why it cannot be read (unreachable, refused token, no such repository).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// Releases it could read but not understand (a malformed manifest): the
    /// rest of the Source is listed.
    pub problems: Vec<String>,
}

/// Why a version cannot be installed here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum IncompatibilityKind {
    /// Built for another Version de contrat than this PDO's.
    Contract,
    /// No executable for this platform.
    Platform,
    /// The id is an extension compiled into this PDO.
    Compiled,
    /// The id is a word of `pdo ext`.
    Reserved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Incompatibility {
    pub kind: IncompatibilityKind,
    /// A few words for the row (« No build for this platform »).
    pub short: String,
    /// The whole sentence, for the tooltip and the CLI.
    pub reason: String,
}

/// One version of an extension a Release publishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VersionView {
    pub version: String,
    /// The tag of the Release it comes from.
    pub tag: String,
    /// When the Release was published (RFC 3339).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub published_at: Option<String>,
    /// The Version de contrat it is built against, as its manifest says.
    pub contract: String,
    pub compatible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub incompatibility: Option<Incompatibility>,
    /// The Pouvoirs déclarés (« Capabilities » on screen).
    pub capabilities: Vec<String>,
    pub hooks: Vec<String>,
    /// The instance still holds this version's executable (it ran before):
    /// choosing it needs no download.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub on_disk: bool,
}

/// An extension published by the same repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct SiblingView {
    pub id: String,
    pub name: String,
}

/// Where a change of version stands, for the row and the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum UpdatePhase {
    /// The new version is being downloaded and checked.
    Downloading,
    /// It is downloaded: the old process stops, the new one starts.
    Starting,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct UpdatingView {
    pub version: String,
    pub phase: UpdatePhase,
}

/// What of a listed extension is installed on this instance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct InstalledView {
    pub version: String,
    pub state: ExtensionState,
    /// It declares the hooks that answer authorization or identity: replacing
    /// or removing it asks for a confirmation that says so.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub answers_rights: bool,
    /// A change of version in progress.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub updating: Option<UpdatingView>,
    /// A newer compatible version the Source publishes.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub update_available: Option<String>,
}

/// One extension of one Source, with its versions, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ExtensionListing {
    pub id: String,
    /// Name, description and capabilities are those of the newest version.
    pub name: String,
    pub description: String,
    /// The repository (`owner/name`) of its Source.
    pub source: String,
    pub versions: Vec<VersionView>,
    /// The path of its README in the repository, from the manifest.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub readme: Option<String>,
    /// The other extensions the same repository publishes.
    pub siblings: Vec<SiblingView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub installed: Option<InstalledView>,
    /// Not installed, but the data folder a previous install left is still
    /// there: installing finds it again, a purge deletes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kept_data: Option<KeptData>,
}

/// Everything the Sources publish. A Source that cannot be read is absent
/// here (its error is on its [`SourceView`]); the others are all there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct MarketplaceView {
    pub extensions: Vec<ExtensionListing>,
}

/// The README of a listed extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ReadmeView {
    pub markdown: String,
    /// `false`: the extension has none of its own and this is the
    /// repository's, which publishes `published` extensions.
    pub own: bool,
    pub published: u32,
    /// The tag of the Release it was read at: its relative links and images
    /// resolve in the repository at this tag.
    pub tag: String,
    /// The folder of the README in the repository (`""` for its root), the
    /// base of its relative links.
    pub folder: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct AddSourceRequest {
    /// `owner/name`, or the URL of the repository.
    pub repo: String,
    /// Makes the Source private: read with this token.
    #[serde(default)]
    #[ts(optional)]
    pub token: Option<String>,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct ReplaceTokenRequest {
    pub token: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct InstallRequest {
    pub source: String,
    pub id: String,
    pub version: String,
    /// The Administrator saw the Capabilities and confirms. Without it the
    /// install is refused with them.
    #[serde(default)]
    pub confirmed: bool,
}

/// Run another version of an installed extension: an update, or any published
/// version, an older one included.
#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct SwitchRequest {
    pub source: String,
    pub id: String,
    pub version: String,
    /// The Administrator saw the consequences (a roll back, an extension that
    /// answers authorization or identity) and confirms. Without it the change
    /// is refused with them when there are any.
    #[serde(default)]
    pub confirmed: bool,
}
