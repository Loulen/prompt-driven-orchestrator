//! Why a gesture on the installed extensions did nothing.

use std::fmt;

/// The file name `--file <folder>` looks for in a folder.
pub const EXECUTABLE_NAME: &str = "extension";

/// Why a gesture on the installed extensions did nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The daemon is not started enough to run extensions.
    Unavailable,
    /// The path names nothing readable.
    NotFound(String),
    /// The folder holds no executable named [`EXECUTABLE_NAME`].
    NoExecutable(String),
    /// The executable did not start, or did not answer its handshake.
    Handshake(String),
    /// The manifest the executable declares is refused (invalid id,
    /// incompatible API, a channel this daemon does not speak).
    Invalid(String),
    /// The id is a word of `pdo ext`.
    Reserved(String),
    /// The id is already an extension of the instance.
    IdTaken { id: String, compiled: bool },
    /// No installed extension has that id.
    UnknownId(String),
    /// The extension is compiled into the binary: there is nothing to remove.
    Compiled(String),
    /// The daemon's own files could not be read or written.
    Disk(String),
    /// The new version was refused (what it declares, its handshake or its
    /// start); the previous one runs.
    UpdateRefused(String),
    /// The extension is installed: its data cannot be purged.
    StillInstalled(String),
    /// No data folder is kept for this id.
    NoData(String),
    /// The gesture changes what an extension that answers authorization or
    /// identity decides, or may lose content: it needs the Administrator's
    /// confirmation first.
    Consequences(Vec<String>),
}

impl Refusal {
    /// The stable slug of the refusal, in `error` of its HTTP answer.
    pub fn slug(&self) -> &'static str {
        match self {
            Refusal::Unavailable => "extensions_unavailable",
            Refusal::NotFound(_) => "file_not_found",
            Refusal::NoExecutable(_) => "no_executable",
            Refusal::Handshake(_) => "handshake_failed",
            Refusal::Invalid(_) => "invalid_extension",
            Refusal::Reserved(_) => "reserved_id",
            Refusal::IdTaken { .. } => "id_taken",
            Refusal::UnknownId(_) => "extension_not_installed",
            Refusal::Compiled(_) => "compiled_extension",
            Refusal::Disk(_) => "disk_error",
            Refusal::UpdateRefused(_) => "update_refused",
            Refusal::StillInstalled(_) => "extension_installed",
            Refusal::NoData(_) => "no_data_kept",
            Refusal::Consequences(_) => "consequences_to_confirm",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Unavailable => write!(f, "the daemon is not ready to run extensions yet"),
            Refusal::NotFound(path) => write!(f, "`{path}` does not exist on the daemon's machine"),
            Refusal::NoExecutable(path) => write!(
                f,
                "`{path}` holds no executable named `{EXECUTABLE_NAME}`: give the folder of the \
                 extension, or its executable"
            ),
            Refusal::Handshake(why) => {
                write!(f, "the extension did not answer its handshake: {why}")
            }
            Refusal::Invalid(why) => write!(f, "the extension is refused: {why}"),
            Refusal::Reserved(id) => write!(
                f,
                "`{id}` cannot be the id of an installed extension: `pdo ext {id}` is a command of \
                 the instance"
            ),
            Refusal::IdTaken { id, compiled: true } => {
                write!(
                    f,
                    "`{id}` is already the id of an extension compiled into this PDO"
                )
            }
            Refusal::IdTaken {
                id,
                compiled: false,
            } => {
                write!(f, "`{id}` is already the id of an installed extension")
            }
            Refusal::UnknownId(id) => write!(f, "no extension `{id}` is installed"),
            Refusal::Compiled(id) => write!(
                f,
                "`{id}` is compiled into this PDO: it is not an installed extension and cannot be \
                 removed or restarted"
            ),
            Refusal::Disk(why) | Refusal::UpdateRefused(why) => write!(f, "{why}"),
            Refusal::StillInstalled(id) => {
                write!(f, "`{id}` is installed: remove it before purging its data")
            }
            Refusal::NoData(id) => write!(f, "no data is kept for `{id}`"),
            Refusal::Consequences(what) => {
                write!(f, "needs your confirmation first: {}", what.join(" "))
            }
        }
    }
}

impl std::error::Error for Refusal {}
