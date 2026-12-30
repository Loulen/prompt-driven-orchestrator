//! The inherited `PDO_*` strip of the `it` binary (CORE-596).
//!
//! Run from a PDO node without `make`, the suite inherited the node's identity
//! (`PDO_TOKEN`, `PDO_DAEMON_URL`, `PDO_RUN_ID`, `PDO_NODE_ID`...) and handed it
//! to its in-process daemons and to every child (`pdo` CLI, tmux, extensions).
//! `tests/it.rs` calls [`scrub_inherited_pdo_env`] at process start, before
//! `main` and any test thread: a test that sets a `PDO_*` sets it after, so it
//! keeps it. The Makefile's `NO_PDO_ENV` strips the same set, as defence in
//! depth; the Playwright side is `frontend/e2e/e2e-home.ts`.

use std::path::{Path, PathBuf};

/// The harnesses a daemon probes at its boot (`pdo-harness`, `registry/builtins.rs`).
pub const HOST_HARNESSES: &[&str] = &["claude", "opencode", "copilot", "pi"];

/// Gives this process the environment of the CI's runner: no real harness on the
/// `PATH`, and no `$SHELL`, whose interactive rc files would put them back (ADR-0055).
///
/// nextest runs one process per test, and each test daemon probed the harnesses of the
/// developer's machine at its boot: an interactive shell, then up to seven `node` and
/// `bun` processes, 1263 times over. A test that needs a harness installs a fake one.
///
/// A folder of the `PATH` holding a harness is replaced by one of links to its other
/// executables (`~/.local/bin` or an nvm `bin` hold much more than a harness), under
/// `cache` (the target folder), made once per state of the folder.
fn hide_host_harnesses(cache: &Path) {
    std::env::remove_var("SHELL");
    let Some(path) = std::env::var_os("PATH") else {
        return;
    };
    let dirs = std::env::split_paths(&path).filter_map(|dir| without_harnesses(&dir, cache));
    if let Ok(path) = std::env::join_paths(dirs) {
        std::env::set_var("PATH", path);
    }
}

/// `dir` when it holds no harness, else its shadow under `cache`; `None` when the shadow
/// cannot be made: the folder then leaves the `PATH`.
pub fn without_harnesses(dir: &Path, cache: &Path) -> Option<PathBuf> {
    if !HOST_HARNESSES.iter().any(|name| dir.join(name).exists()) {
        return Some(dir.to_path_buf());
    }
    let mut key = std::collections::hash_map::DefaultHasher::new();
    std::hash::Hash::hash(&dir, &mut key);
    let modified = std::fs::metadata(dir).and_then(|m| m.modified()).ok()?;
    std::hash::Hash::hash(&modified, &mut key);
    let shadow = cache.join(format!("path-{:016x}", std::hash::Hasher::finish(&key)));
    if shadow.is_dir() {
        return Some(shadow);
    }
    // Filled aside then renamed: two test processes may make it at the same time.
    let draft = cache.join(format!("path-draft-{}", std::process::id()));
    std::fs::create_dir_all(&draft).ok()?;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name();
        if !HOST_HARNESSES.iter().any(|harness| name == *harness) {
            let _ = std::os::unix::fs::symlink(entry.path(), draft.join(&name));
        }
    }
    if std::fs::rename(&draft, &shadow).is_err() {
        let _ = std::fs::remove_dir_all(&draft);
    }
    shadow.is_dir().then_some(shadow)
}

/// The only inherited `PDO_*` kept: the build knobs. An allow-list, so a new
/// node variable is stripped with no change here.
pub const KEPT_PDO_VARS: &[&str] = &[
    "PDO_FRONTEND_DIST",
    "PDO_SKIP_FRONTEND_BUILD",
    "PDO_FRONTEND_EMBED_DIR",
];

/// The git configuration a PDO node names for its agent. git reads it instead
/// of `$HOME/.gitconfig`, so the one a test writes in its Runner's home was
/// ignored: the clone it makes the Runner refuse went through.
pub const NODE_GIT_CONFIG: &str = "GIT_CONFIG_GLOBAL";

/// The keys among `keys` the strip removes: the node's `PDO_*` and
/// [`NODE_GIT_CONFIG`].
pub fn inherited_node_vars(keys: impl IntoIterator<Item = String>) -> Vec<String> {
    keys.into_iter()
        .filter(|key| {
            key == NODE_GIT_CONFIG
                || key.starts_with("PDO_") && !KEPT_PDO_VARS.contains(&key.as_str())
        })
        .collect()
}

/// Set once the strip ran, to the PID of the process that set it. A child that
/// re-runs this binary (`main_with`, `delivery_identity`, the provided Runners)
/// or the demo daemon (`scripts/demo-daemon`, its own PID) gets its
/// instructions through `PDO_*` its parent set: its parent's PID is the
/// marker, so it keeps them. A descendant further down (a test daemon's tmux
/// session, an agent running the suite in it) inherits the marker too, but not
/// as its parent's: it strips again. Outside `PDO_*`, so neither the strip nor
/// the Makefile's `NO_PDO_ENV` removes it.
pub const SCRUBBED_MARKER: &str = "IT_HOST_ENV_SCRUBBED";

/// Whether the marker comes from this process's own parent.
fn parent_stripped() -> bool {
    let parent = std::os::unix::process::parent_id().to_string();
    std::env::var(SCRUBBED_MARKER).is_ok_and(|marker| marker == parent)
}

/// Removes every inherited `PDO_*` but [`KEPT_PDO_VARS`], and
/// [`NODE_GIT_CONFIG`], from this process, unless its parent already did (what
/// it hands over is then its own).
/// Single-threaded only: called once, at process start.
pub fn scrub_inherited_pdo_env() {
    if !parent_stripped() {
        let keys = std::env::vars_os().filter_map(|(key, _)| key.into_string().ok());
        for key in inherited_node_vars(keys) {
            std::env::remove_var(key);
        }
        hide_host_harnesses(Path::new(env!("CARGO_TARGET_TMPDIR")));
    }
    std::env::set_var(SCRUBBED_MARKER, std::process::id().to_string());
}
