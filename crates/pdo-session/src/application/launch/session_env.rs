//! What a Node's session carries: its environment (build cache, the
//! extensions' variables, its Tentative) and the creation that poses its
//! Tentative in tmux.

use std::path::Path;

use anyhow::Result;

use crate::application::ports::Tmux;
use crate::domain::launch::{build_cache_env, ATTEMPT_ENV, RUSTC_WRAPPER, SCCACHE};

/// The session of a Tentative: its number posed in the session's
/// environment by the creation itself ([`ATTEMPT_ENV`], ADR-0050 §2), so the
/// next launch of the node tells it apart. `None` (a session that runs no
/// Tentative): a plain session.
pub(super) fn new_attempt_session(
    tmux: &dyn Tmux,
    session_name: &str,
    working_dir: &Path,
    script: &str,
    what: Option<&str>,
    attempt: Option<u32>,
) -> Result<()> {
    match attempt {
        Some(attempt) => tmux.new_session_with_env(
            session_name,
            working_dir,
            script,
            what,
            &[(ATTEMPT_ENV, &attempt.to_string())],
        ),
        None => tmux.new_session(session_name, working_dir, script, what),
    }
}

/// What a Node's session exports on top of the core's variables: the
/// build-cache variables ([`build_cache_env`], an execution operation of the
/// embedded Runner), then the extensions' (`extension_env`), then its
/// Tentative ([`ATTEMPT_ENV`]), which no extension overwrites. Exported
/// after, an extension's `RUSTC_WRAPPER` wins over the one the core would set.
pub(super) fn node_env(
    tmux: &dyn Tmux,
    session_path: &str,
    sandboxed: bool,
    extension_env: &[(String, String)],
    attempt: Option<u32>,
) -> Vec<(String, String)> {
    let mut env = build_cache_env(
        sandboxed,
        tmux.inherits_var(RUSTC_WRAPPER),
        sccache_on(session_path),
    );
    env.extend(
        extension_env
            .iter()
            .filter(|(name, _)| {
                let taken = attempt.is_some() && name == ATTEMPT_ENV;
                if taken {
                    tracing::warn!(
                        "an extension's variable `{name}` is the core's: not overwritten"
                    );
                }
                !taken
            })
            .cloned(),
    );
    if let Some(attempt) = attempt {
        env.push((ATTEMPT_ENV.to_string(), attempt.to_string()));
    }
    env
}

/// Whether sccache is on the `PATH` the session runs with: `session_path`, or
/// when it is empty (the session then keeps the one tmux hands it) the
/// daemon's own.
fn sccache_on(session_path: &str) -> bool {
    let inherited = std::env::var("PATH").unwrap_or_default();
    let path = if session_path.is_empty() {
        inherited.as_str()
    } else {
        session_path
    };
    !path.is_empty() && pdo_harness::adapters::binary_path::path_contains_binary(path, SCCACHE)
}
