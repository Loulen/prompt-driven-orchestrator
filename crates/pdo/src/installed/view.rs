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
    /// The process ended on its own and the daemon starts it again after a
    /// delay (`restart` says which try, and when).
    Restarting,
    /// It could not be kept running: it stopped after too many crashes, or a
    /// start was refused. `Restart` in its menu tries again.
    Failed,
}

/// How a crashing extension is being brought back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct RestartView {
    /// The crash this is: 1 for the first one.
    pub attempt: u32,
    /// How many crashes the daemon puts up with before it stops trying.
    pub max: u32,
    /// Milliseconds until the next start, while `state` is `restarting`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_try_in_ms: Option<u64>,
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
    /// Why it failed or crashed, when it did (the exit status).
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
    /// The crashes the process had, while it is restarted or after the daemon
    /// gave up.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub restart: Option<RestartView>,
    /// The folder of its data, which a removal keeps (installed extensions).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub data_dir: Option<String>,
    /// It declares the hooks that decide who is who or who may do what
    /// (`identify`, `admit`, `authorize`): replacing or removing it changes
    /// what those requests answer, so the screen asks first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub answers_rights: bool,
    /// What it does in PDO, written by the core from what it declares, the
    /// same for a compiled and an installed extension. Absent while an
    /// installed one has not declared anything yet (no handshake).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub powers: Option<super::Powers>,
}

/// The data folder a removed extension left, which an install finds again and
/// a purge deletes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct KeptData {
    /// The folder, as the daemon's machine names it.
    pub path: String,
    /// What the files under it weigh.
    #[ts(type = "number")]
    pub bytes: u64,
}

/// The Version de contrat of the instance: what `pdo ext contract` and the
/// header of Settings › Extensions show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ContractView {
    /// `MAJOR.MINOR`, « Extension API 1.0 » in the interface.
    pub contract: String,
    /// The oldest major the instance still runs (the previous one during a
    /// transition, else the current one).
    pub oldest_major: u32,
}

impl ContractView {
    /// What this build speaks.
    pub fn current() -> Self {
        Self {
            contract: pdo_extension_api::CONTRACT_VERSION.to_string(),
            oldest_major: pdo_extension_api::OLDEST_ACCEPTED_MAJOR,
        }
    }
}
