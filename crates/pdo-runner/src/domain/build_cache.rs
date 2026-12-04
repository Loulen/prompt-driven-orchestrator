//! The *Cache de build* and the *Purge des caches* (CONTEXT.md, ADR-0112):
//! what marks a directory as a cache, and what a purge reports. Pure: the walk
//! of the disk is the Runner's (`adapters::disk`), on the daemon's disk for
//! the embedded Runner, on its cloned workspace for a provided one.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// The file that marks a directory as a cache (Cache Directory Tagging,
/// <https://bford.info/cachedir/>).
pub const CACHEDIR_TAG: &str = "CACHEDIR.TAG";

/// What a valid `CACHEDIR.TAG` begins with, byte for byte. The norm says
/// nothing of what follows (Cargo writes a comment line).
pub const CACHEDIR_TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// Whether the first bytes of a `CACHEDIR.TAG` carry the norm's signature. A tag
/// without it marks nothing: its directory is not a *Cache de build*.
pub fn is_valid_cachedir_tag(head: &[u8]) -> bool {
    head.starts_with(CACHEDIR_TAG_SIGNATURE)
}

/// What one purge did: the caches removed, the bytes they held, and the
/// directories it could not remove or read (the purge goes on past them).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurgeReport {
    pub bytes_freed: u64,
    pub purged: Vec<PathBuf>,
    pub errors: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_with_the_signature_marks_a_cache_whatever_follows() {
        assert!(is_valid_cachedir_tag(
            b"Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n"
        ));
        assert!(is_valid_cachedir_tag(CACHEDIR_TAG_SIGNATURE));
    }

    #[test]
    fn a_tag_without_the_exact_signature_marks_nothing() {
        assert!(!is_valid_cachedir_tag(b""));
        assert!(!is_valid_cachedir_tag(b"not a cache"));
        // One hex digit off, a leading blank, a truncated signature.
        assert!(!is_valid_cachedir_tag(
            b"Signature: 8a477f597d28d172789f06886806bc56"
        ));
        assert!(!is_valid_cachedir_tag(
            b" Signature: 8a477f597d28d172789f06886806bc55"
        ));
        assert!(!is_valid_cachedir_tag(b"Signature: 8a477f597d28d172789f"));
    }
}
