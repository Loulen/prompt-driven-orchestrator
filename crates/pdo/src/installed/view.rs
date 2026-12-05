//! What the screen and `pdo ext list` show of an extension of the instance.

use serde::Serialize;
use ts_rs::TS;

/// Whether an extension of the instance is compiled into the binary or was
/// installed while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExtensionKind {
    Compiled,
    Installed,
}

/// Where an extension's process stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum ExtensionState {
    Running,
    Starting,
    Failed,
}

/// One extension of the instance, as the screen and `pdo ext list` show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ExtensionView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: ExtensionKind,
    pub state: ExtensionState,
    /// Why it failed, when it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub detail: Option<String>,
    /// `PDO` for a compiled extension, `From a file` for one installed from a
    /// file.
    pub source: String,
    /// The operating system's id of its process, while it runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pid: Option<u32>,
}
