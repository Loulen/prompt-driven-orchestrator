//! One way to hold an agent: a Run (CORE-748). An agent's tmux session is
//! opened by the Runner that carries its Run, and by nothing else; the shell of
//! a Run is the only session without an agent.
//!
//! The test reads the production code of every crate and refuses, outside the
//! files named here, each name that opens a session: the tmux operation, the
//! launches built on it, and the tmux command itself. So a session held outside
//! any Run cannot come back without this file saying so. The fixtures under
//! `tests/fixtures/session_launches/` prove it catches a faulty file and lets a
//! clean one through.

use std::path::{Path, PathBuf};

use tidy::rust_source::{code_of, names, production_lines, rust_files};

const TMUX_PORT: &str = "crates/pdo-session/src/application/ports/tmux.rs";
const TMUX_ADAPTER: &str = "crates/pdo-session/src/adapters/tmux/mod.rs";
const TMUX_COMMANDS: &str = "crates/pdo-session/src/adapters/tmux/lifecycle.rs";
/// The tmux of each Runner, the daemon's own or a provided one.
const ROUTED_TMUX: &str = "crates/pdo-runner/src/adapters/routed_tmux.rs";
const REMOTE_TMUX: &str = "crates/pdo-runner/src/adapters/remote/tmux.rs";
/// A tmux in memory, for the tests of the crates over the runner contract.
const FAKE_TMUX: &str = "crates/pdo-runner/src/adapters/embedded/testing.rs";
const LAUNCH: &str = "crates/pdo-session/src/application/launch/mod.rs";
const LAUNCH_HOSTED: &str = "crates/pdo-session/src/application/launch/hosted.rs";
const LAUNCH_ENV: &str = "crates/pdo-session/src/application/launch/session_env.rs";
/// The Runner that starts the agents, behind the runner contract.
const RUNNER: &str = "crates/pdo-runner/src/adapters/embedded/launch.rs";
/// The shell of a Run.
const RUN_SHELL: &str = "crates/pdo-session/src/application/open_shell.rs";

/// The files that hold a session open, or carry the operation that does.
const TMUX: &[&str] = &[
    TMUX_PORT,
    TMUX_ADAPTER,
    TMUX_COMMANDS,
    ROUTED_TMUX,
    REMOTE_TMUX,
    FAKE_TMUX,
    LAUNCH,
    LAUNCH_ENV,
];

/// The same, with the variables of the launch: the adapter does both in one.
const TMUX_WITH_ENV: &[&str] = &[
    TMUX_PORT,
    TMUX_ADAPTER,
    ROUTED_TMUX,
    REMOTE_TMUX,
    FAKE_TMUX,
    LAUNCH_ENV,
];

/// A name that opens a session, and the files that may write it.
const OPENS: &[(&str, &[&str])] = &[
    ("new_session", TMUX),
    ("new_session_with_env", TMUX_WITH_ENV),
    ("application::launch", &[RUNNER, RUN_SHELL]),
    (BESIDE, &[]),
    ("launch::spawn", &[RUNNER]),
    ("launch::resume", &[RUNNER]),
    ("spawn_hosted", &[RUNNER, LAUNCH, LAUNCH_HOSTED]),
    ("spawn_shell", &[RUN_SHELL, LAUNCH]),
];

/// The module of the launches, brought in by a grouped `use`.
const GROUPED: &str = "application::{launch}";

/// The same, named from the module beside it.
const BESIDE: &str = "super::launch";

/// The tmux command, in a string.
const COMMAND: &str = "\"new-session\"";

#[derive(Debug, PartialEq, Eq)]
struct Opening {
    file: String,
    line: usize,
    name: &'static str,
}

/// Every opening of a session written in the production code under `dir`, each
/// file named from `root`.
fn openings(root: &Path, dir: &Path) -> Vec<Opening> {
    let mut files: Vec<PathBuf> = Vec::new();
    rust_files(dir, &mut files);
    files.sort();
    let mut found = Vec::new();
    for path in files {
        let file = path.strip_prefix(root).unwrap_or(&path);
        let file = file.to_string_lossy().replace('\\', "/");
        let source = std::fs::read_to_string(&path).unwrap();
        // The braces still open of a `use …::application::{`.
        let mut group = 0i64;
        for (index, line) in production_lines(&source) {
            let code = code_of(line);
            let mut hit = |name| {
                found.push(Opening {
                    file: file.clone(),
                    line: index + 1,
                    name,
                })
            };
            for (name, _) in OPENS {
                if names(&code, name) {
                    hit(*name);
                }
            }
            let literal = line.trim_start().starts_with("//");
            if !literal && line.contains(COMMAND) {
                hit(COMMAND);
            }
            let grouped = match (group, code.split_once("application::{")) {
                (0, None) => continue,
                (0, Some((_, rest))) => {
                    group = 1;
                    rest
                }
                _ => code.as_str(),
            };
            if names(grouped, "launch") {
                hit(GROUPED);
            }
            for c in grouped.chars() {
                group += match c {
                    '{' => 1,
                    '}' if group > 0 => -1,
                    _ => 0,
                };
            }
        }
    }
    found
}

fn allowed(opening: &Opening) -> bool {
    if opening.name == COMMAND {
        return opening.file == TMUX_COMMANDS;
    }
    // Another crate's `super::launch` is a module of its own.
    let its_crate = ["crates/pdo-session/", "faulty/"];
    if opening.name == BESIDE && !its_crate.iter().any(|at| opening.file.starts_with(at)) {
        return true;
    }
    OPENS
        .iter()
        .any(|(name, files)| *name == opening.name && files.contains(&opening.file.as_str()))
}

fn production_sources(root: &Path) -> Vec<PathBuf> {
    let crates = std::fs::read_dir(root.join("crates")).unwrap();
    crates.map(|e| e.unwrap().path().join("src")).collect()
}

#[test]
fn no_agent_is_launched_outside_the_runner_contract() {
    let root = tidy::workspace_root();
    let all: Vec<Opening> = production_sources(&root)
        .iter()
        .flat_map(|src| openings(&root, src))
        .collect();
    let refused: Vec<String> = all
        .iter()
        .filter(|opening| !allowed(opening))
        .map(|o| format!("{}:{} names `{}`", o.file, o.line, o.name))
        .collect();
    assert!(
        refused.is_empty(),
        "a session opens in a Run only: its agent through the runner contract \
         (crates/pdo-runner), its shell through open_shell.rs:\n{}",
        refused.join("\n")
    );
    // A file that no longer opens anything leaves the list.
    for (name, files) in OPENS {
        for file in *files {
            assert!(
                all.iter().any(|o| o.name == *name && o.file == *file),
                "{file} names `{name}` no more: take it off the list"
            );
        }
    }
}

fn of_fixture(name: &str) -> Vec<(usize, &'static str)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/session_launches");
    openings(&root, &root.join(name))
        .iter()
        .inspect(|opening| assert!(!allowed(opening), "{opening:?}"))
        .map(|opening| (opening.line, opening.name))
        .collect()
}

#[test]
fn a_session_opened_elsewhere_is_caught() {
    assert_eq!(
        of_fixture("faulty"),
        [
            (3, "application::launch"),
            (3, "spawn_hosted"),
            (6, GROUPED),
            (11, "new_session"),
            (12, "new_session_with_env"),
            (13, "launch::spawn"),
            (14, BESIDE),
            (14, "launch::resume"),
            (15, COMMAND),
            (19, GROUPED),
        ]
    );
}

#[test]
fn code_that_opens_none_and_test_code_pass() {
    assert_eq!(of_fixture("clean"), []);
}
