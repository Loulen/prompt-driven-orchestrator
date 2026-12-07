//! Why a gesture on the Sources or the Marketplace did nothing.

use std::fmt;

use crate::installed::{Powers, Refusal};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarketError {
    /// What was asked is not well formed (a repository that is not `owner/name`).
    Invalid(String),
    /// No such Source, extension or version.
    NotFound(String),
    /// The Source is already there.
    AlreadyAdded(String),
    /// The version does not fit this instance.
    Incompatible(String),
    /// The install was not confirmed: what it will do in PDO (its Pouvoirs
    /// déclarés) and the warning are given for the Administrator to see first.
    ConfirmationRequired { id: String, powers: Box<Powers> },
    /// The Source could not be read, or a download failed.
    Source(String),
    /// The download is not what the index announces.
    Mismatch(String),
    /// The daemon's own files could not be written.
    Disk(String),
    /// The supervisor refused the extension.
    Refused(Refusal),
}

impl MarketError {
    pub fn slug(&self) -> &'static str {
        match self {
            MarketError::Invalid(_) => "invalid_request",
            MarketError::NotFound(_) => "not_found",
            MarketError::AlreadyAdded(_) => "source_already_added",
            MarketError::Incompatible(_) => "incompatible_version",
            MarketError::ConfirmationRequired { .. } => "confirmation_required",
            MarketError::Source(_) => "source_unreadable",
            MarketError::Mismatch(_) => "download_mismatch",
            MarketError::Disk(_) => "disk_error",
            MarketError::Refused(refusal) => refusal.slug(),
        }
    }
}

impl fmt::Display for MarketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MarketError::Invalid(why)
            | MarketError::NotFound(why)
            | MarketError::Incompatible(why)
            | MarketError::Source(why)
            | MarketError::Mismatch(why)
            | MarketError::Disk(why) => write!(f, "{why}"),
            MarketError::AlreadyAdded(repo) => write!(f, "`{repo}` is already a Source"),
            MarketError::ConfirmationRequired { id, powers } => write!(
                f,
                "installing `{id}` needs your confirmation of what it will do in PDO: {}. {}",
                if powers.lines.is_empty() {
                    "nothing declared".to_string()
                } else {
                    powers
                        .lines
                        .iter()
                        .map(|line| line.label.as_str())
                        .collect::<Vec<_>>()
                        .join("; ")
                },
                powers.warning.title
            ),
            MarketError::Refused(refusal) => write!(f, "{refusal}"),
        }
    }
}

impl std::error::Error for MarketError {}

impl From<Refusal> for MarketError {
    fn from(refusal: Refusal) -> Self {
        MarketError::Refused(refusal)
    }
}
