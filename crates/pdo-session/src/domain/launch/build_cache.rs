//! The build-cache variables a Node's session receives at launch (CORE-395):
//! with sccache on the session's `PATH`, `RUSTC_WRAPPER=sccache`, so the
//! dependencies a Run compiles are served from the cache shared across
//! worktrees, and its own `target/` (purged at the end of the Run) is rebuilt
//! cheaply. Pure: the caller probes the `PATH` and the inherited environment.

/// The variable Cargo reads to wrap `rustc`.
pub const RUSTC_WRAPPER: &str = "RUSTC_WRAPPER";

/// The compiler cache the wrapper names.
pub const SCCACHE: &str = "sccache";

/// What a host session exports for the build caches: `RUSTC_WRAPPER=sccache`
/// when sccache is on its `PATH` and it does not inherit `RUSTC_WRAPPER` — an
/// inherited value, even empty, is the operator's choice and stays. A
/// sandboxed session gets nothing: its container has its own `PATH`.
pub fn build_cache_env(
    sandboxed: bool,
    inherits_rustc_wrapper: bool,
    sccache_on_path: bool,
) -> Vec<(String, String)> {
    if sandboxed || inherits_rustc_wrapper || !sccache_on_path {
        return Vec::new();
    }
    vec![(RUSTC_WRAPPER.to_string(), SCCACHE.to_string())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sccache_on_the_path_wraps_rustc() {
        assert_eq!(
            build_cache_env(false, false, true),
            vec![("RUSTC_WRAPPER".to_string(), "sccache".to_string())]
        );
    }

    #[test]
    fn an_inherited_wrapper_no_sccache_or_a_sandbox_export_nothing() {
        assert!(build_cache_env(false, true, true).is_empty(), "inherited");
        assert!(
            build_cache_env(false, false, false).is_empty(),
            "no sccache"
        );
        assert!(build_cache_env(true, false, true).is_empty(), "sandboxed");
    }
}
