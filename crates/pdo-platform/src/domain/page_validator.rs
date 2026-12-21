//! The HTTP validator of a file served beneath a mount de répertoire: an
//! `ETag` drawn from its bytes, so a page open in a browser can ask "have you
//! changed?" (`If-None-Match`) and get a `304` without the file when it has
//! not. Drawn from the content, not the date: a file rewritten with the same
//! bytes, or a mount replaced by a copy of it, stays unchanged.

use sha2::{Digest, Sha256};

/// The strong `ETag` of `contents`, quoted: the first 128 bits of its
/// SHA-256, in hex.
pub fn etag(contents: &[u8]) -> String {
    let digest = Sha256::digest(contents);
    let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

/// Whether an `If-None-Match` header names `etag`: the file the client holds
/// is the one served, so it gets a `304`. `*` matches any; the comparison is
/// weak (RFC 9110 §13.1.2), so `W/"x"` matches `"x"`.
pub fn not_modified(if_none_match: &str, etag: &str) -> bool {
    let opaque = |tag: &str| tag.trim().trim_start_matches("W/").to_string();
    let wanted = opaque(etag);
    if_none_match
        .split(',')
        .any(|tag| tag.trim() == "*" || opaque(tag) == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_etag_is_quoted_and_follows_the_bytes() {
        let one = etag(b"version 1");
        assert!(one.starts_with('"') && one.ends_with('"'), "{one}");
        assert_eq!(one.len(), 34, "32 hex digits between quotes");
        assert_eq!(one, etag(b"version 1"), "the same bytes, the same tag");
        assert_ne!(one, etag(b"version 2"));
    }

    #[test]
    fn a_held_tag_among_others_weak_or_any_is_not_modified() {
        let tag = etag(b"v1");
        assert!(not_modified(&tag, &tag));
        assert!(not_modified(&format!("\"other\", {tag}"), &tag));
        assert!(not_modified(&format!("W/{tag}"), &tag));
        assert!(not_modified("*", &tag));
        assert!(!not_modified("\"other\"", &tag));
        assert!(!not_modified("", &tag));
    }
}
