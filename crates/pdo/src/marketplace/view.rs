//! What the Marketplace screen and the `pdo ext` gestures show: the same JSON
//! for both.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::installed::{ExtensionState, KeptData, Powers};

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
    /// The Source: `owner/name` of a GitHub repository, or the https address
    /// of its index.
    pub repo: String,
    pub access: SourceAccess,
    /// How many extensions its index lists.
    pub extension_count: u32,
    /// When it was last read (RFC 3339), once it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub last_read_at: Option<String>,
    /// Why it cannot be read (unreachable, refused token, no index, an index
    /// that does not hold).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub error: Option<String>,
    /// A Source par défaut: the instance listed it from its first start (or
    /// the start after the version that declared it). Removed, it does not
    /// come back; added again by hand, it is an ordinary Source.
    pub default: bool,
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

/// What a version adds to PDO besides running, as its index entry lists it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AddsView {
    pub screens: Vec<String>,
    pub settings_pages: Vec<String>,
    pub commands: Vec<String>,
    pub web_addresses: Vec<String>,
    pub skills: Vec<String>,
}

impl AddsView {
    pub fn of(adds: &super::index::Adds) -> Self {
        Self {
            screens: adds.screens.clone(),
            settings_pages: adds.settings_pages.clone(),
            commands: adds.commands.clone(),
            web_addresses: adds.web_addresses.clone(),
            skills: adds.skills.clone(),
        }
    }
}

/// One version of an extension an index lists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct VersionView {
    pub version: String,
    /// When it was published (RFC 3339).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub published_at: Option<String>,
    /// The Version de contrat it is built against, as the index says.
    pub contract: String,
    pub compatible: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub incompatibility: Option<Incompatibility>,
    /// What it will do in PDO (« Capabilities » on screen), written by the
    /// core from its hooks and what it adds, with the warning.
    pub powers: Powers,
    /// The hooks it declares; absent when it declares none (it is sent every
    /// hook).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub hooks: Option<Vec<String>>,
    pub adds: AddsView,
    /// The instance still holds this version's executable (it ran before):
    /// choosing it needs no download.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub on_disk: bool,
}

/// An extension listed by the same Source.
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
    /// What the running version does in PDO, as it declared it: a version
    /// that does more asks the Administrator to confirm what it adds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub powers: Option<Powers>,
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
    /// Name and description are those of the newest version.
    pub name: String,
    pub description: String,
    /// Its Source: `owner/name`, or the https address of its index.
    pub source: String,
    pub versions: Vec<VersionView>,
    /// The full address of its README, from the index.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub readme: Option<String>,
    /// The other extensions the same Source lists.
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
    /// The address it was read at: its relative links and images resolve
    /// against it.
    pub base: String,
}

#[derive(Debug, Clone, Deserialize, TS)]
#[ts(export)]
pub struct AddSourceRequest {
    /// `owner/name`, the URL of a GitHub repository, or the https address of
    /// an index.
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
    /// The Administrator saw what it will do in PDO (its Pouvoirs déclarés)
    /// and confirms. Without it the install is refused with them.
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
    /// answers authorization or identity, a version that does more) and
    /// confirms. Without it the change
    /// is refused with them when there are any.
    #[serde(default)]
    pub confirmed: bool,
}
