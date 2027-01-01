//! What the session context and the run context tell each other of the Run that
//! executes an Agent de support: what it is opened with, where it is, why it was
//! not opened.

use pdo_extension_api::AssignmentRefusal;

/// What the Run of an Agent de support is opened with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportOpening {
    pub harness: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Its first message; `None` when it waits for one.
    pub question: Option<String>,
}

/// Where an Agent de support runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupportPlace {
    /// On the machine of the daemon.
    Here,
    /// On a Runner an extension provides, by its name.
    On(String),
}

/// Why the Run of an Agent de support was not opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotOpened {
    /// No Runner can carry it.
    Nowhere(AssignmentRefusal),
    /// It could not start.
    Failed(String),
}
