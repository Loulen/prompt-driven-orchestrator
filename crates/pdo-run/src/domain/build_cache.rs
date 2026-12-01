//! What makes a directory a *Cache de build* (CONTEXT.md): it holds a valid
//! `CACHEDIR.TAG` (<https://bford.info/cachedir/>), as Cargo's `target/` does.
//! The core names no build tool. Shared by the *Santé du disque* (the part of
//! the caches in an *Empreinte disque*) and the *Purge des caches*.

/// The file whose presence, with a valid signature, marks a cache directory.
pub const CACHEDIR_TAG: &str = "CACHEDIR.TAG";

/// The header a valid `CACHEDIR.TAG` starts with.
pub const CACHEDIR_TAG_SIGNATURE: &[u8] = b"Signature: 8a477f597d28d172789f06886806bc55";

/// Whether `contents`, the start of a `CACHEDIR.TAG`, is a valid tag: it
/// begins with the signature. A homonymous file without it marks nothing.
pub fn is_valid_cachedir_tag(contents: &[u8]) -> bool {
    contents.starts_with(CACHEDIR_TAG_SIGNATURE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_with_the_signature_is_valid() {
        assert!(is_valid_cachedir_tag(CACHEDIR_TAG_SIGNATURE));
        assert!(is_valid_cachedir_tag(
            b"Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n"
        ));
    }

    #[test]
    fn a_homonymous_file_without_the_signature_is_not() {
        assert!(!is_valid_cachedir_tag(b""));
        assert!(!is_valid_cachedir_tag(b"not a tag"));
        assert!(!is_valid_cachedir_tag(
            b"Signature: 8a477f597d28d172789f06886806bc5"
        ));
        assert!(!is_valid_cachedir_tag(
            b"\nSignature: 8a477f597d28d172789f06886806bc55"
        ));
    }
}
