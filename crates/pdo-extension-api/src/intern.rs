//! Strings that outlive the value they were read into.
//!
//! A few declarations carry a `&'static str` (the id of a hosted location): a
//! compiled extension writes a literal. The same declaration read back from the
//! JSON of the Canal d'extension has no literal to point to, so it is interned:
//! each distinct string is leaked once, whatever the number of handshakes. The
//! set is bounded by the ids installed extensions declare.

use std::collections::BTreeSet;
use std::sync::Mutex;

static INTERNED: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());

/// `text` as a `&'static str`, leaked the first time it is seen.
pub(crate) fn intern(text: &str) -> &'static str {
    let mut interned = INTERNED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(known) = interned.get(text) {
        return known;
    }
    let leaked: &'static str = Box::leak(text.to_string().into_boxed_str());
    interned.insert(leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_is_leaked_once() {
        let first = intern("demo/panel");
        let second = intern(&String::from("demo/panel"));
        assert!(std::ptr::eq(first, second));
    }
}
