//! The inherited `PDO_*` strip of the `it` binary (CORE-596).
//!
//! Run from a PDO node without `make`, the suite inherited the node's identity
//! (`PDO_TOKEN`, `PDO_DAEMON_URL`, `PDO_RUN_ID`, `PDO_NODE_ID`...) and handed it
//! to its in-process daemons and to every child (`pdo` CLI, tmux, extensions).
//! `tests/it.rs` calls [`scrub_inherited_pdo_env`] at process start, before
//! `main` and any test thread: a test that sets a `PDO_*` sets it after, so it
//! keeps it. The Makefile's `NO_PDO_ENV` strips the same set, as defence in
//! depth; the Playwright side is `frontend/e2e/e2e-home.ts`.

/// The only inherited `PDO_*` kept: the build knobs. An allow-list, so a new
/// node variable is stripped with no change here.
pub const KEPT_PDO_VARS: &[&str] = &[
    "PDO_FRONTEND_DIST",
    "PDO_SKIP_FRONTEND_BUILD",
    "PDO_FRONTEND_EMBED_DIR",
];

/// The keys among `keys` the strip removes.
pub fn inherited_node_vars(keys: impl IntoIterator<Item = String>) -> Vec<String> {
    keys.into_iter()
        .filter(|key| key.starts_with("PDO_") && !KEPT_PDO_VARS.contains(&key.as_str()))
        .collect()
}

/// Set once the strip ran, inherited by every child. A child that re-runs this
/// binary (`main_with`, `delivery_identity`, the provided Runners) or the demo
/// daemon (`scripts/demo-daemon`) gets its instructions through `PDO_*` its
/// parent set: it finds the marker and keeps them. Outside `PDO_*`, so neither
/// the strip nor the Makefile's `NO_PDO_ENV` removes it.
pub const SCRUBBED_MARKER: &str = "IT_HOST_ENV_SCRUBBED";

/// Removes every inherited `PDO_*` but [`KEPT_PDO_VARS`] from this process,
/// unless a stripped parent already did (its `PDO_*` are then its own).
/// Single-threaded only: called once, at process start.
pub fn scrub_inherited_pdo_env() {
    if std::env::var_os(SCRUBBED_MARKER).is_some() {
        return;
    }
    let keys = std::env::vars_os().filter_map(|(key, _)| key.into_string().ok());
    for key in inherited_node_vars(keys) {
        std::env::remove_var(key);
    }
    std::env::set_var(SCRUBBED_MARKER, "1");
}
