//! The runner contract's frontier (CORE-387): the decision side of a Run —
//! the `run` context — never reaches tmux, git or Docker but through the
//! runner contract (`pdo-runner`). The embedded Runner holds every mechanic.
//!
//! The test reads `crates/pdo-run/src`, test code aside (a `#[cfg(test)]`
//! item, a `tests.rs`, a `tests/` directory). It refuses the modules of the
//! mechanics as wholes (a grouped, multi-line or renamed `use` of them is
//! caught on the line naming the parent), and any process started at all: the
//! decision side starts none. The fixtures under
//! `tests/fixtures/runner_boundary/` prove it catches a faulty file and lets a
//! clean one through.
//!
//! What it cannot see: a git call another crate hides behind its own
//! `application` layer. Such a call reaches `pdo-run` as a function of that
//! crate; review keeps it out (ADR-0114).

use std::path::{Path, PathBuf};

/// A path the decision side must never name, and the Runner operation that
/// replaces it. A parent module is forbidden whole, its harmless children
/// allowed one by one ([`ALLOWED`]).
const FORBIDDEN_PATHS: &[(&str, &str)] = &[
    (
        "pdo_session::application",
        "a session launch, reap or message is the Runner's: the `Runner` and `Sessions` operations",
    ),
    (
        "Tmux",
        "tmux is the Runner's: the `Sessions` operations of the runner contract",
    ),
    (
        "pdo_workspace::adapters",
        "git and the provisioner are the Runner's: the `Workspaces` and `Reads` operations",
    ),
    (
        "pdo_sandbox::adapters",
        "Docker and the staged home are the Runner's: the `Sandboxes` operations",
    ),
    (
        "Command",
        "the decision side starts no process: a mechanic is the Runner's",
    ),
];

/// The children of a forbidden module that are no mechanic of a Run: the
/// session ledger the extensions are told through, the sandbox's instance
/// default read from the environment, its profile store and routes, and the
/// ledger of the artifacts the daemon injected into a Run (a text file of its
/// worktree the seed of a provided Runner reads, CORE-503).
const ALLOWED: &[&str] = &[
    "pdo_session::application::session_ledger",
    "pdo_workspace::adapters::fs::injected_ledger",
    "pdo_sandbox::adapters::env",
    "pdo_sandbox::adapters::sqlite_profiles",
    "pdo_sandbox::adapters::instance_defaults",
    "pdo_sandbox::adapters::http",
];

/// The crates of the mechanics: the decision side may neither rename them
/// nor open them as a group at their root, which would hide a forbidden path.
const MECHANIC_CRATES: &[&str] = &["pdo_session", "pdo_workspace", "pdo_sandbox"];

/// The needle of a renamed or grouped mechanic crate.
const HIDDEN_CRATE: &str = "a renamed or root-grouped mechanic crate";

/// One mechanic named outside the Runner.
#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub file: PathBuf,
    pub line: usize,
    pub needle: &'static str,
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && !path
                .file_name()
                .is_some_and(|n| n == "tests.rs" || n == "test_support.rs")
        {
            out.push(path);
        }
    }
}

/// `line` without its `//` comment and its string literals.
fn code_of(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '/' if chars.peek() == Some(&'/') => break,
            _ => out.push(c),
        }
    }
    out
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Whether `code` names `path` as whole segments: `pdo_sandbox::adapters::x`,
/// `dyn Tmux`, `ports::{Tmux, …}`, but not `TmuxCli` or `my_pdo_sandbox`.
fn names(code: &str, path: &str) -> bool {
    let bytes = code.as_bytes();
    let mut from = 0;
    while let Some(i) = code[from..].find(path) {
        let start = from + i;
        let end = start + path.len();
        let before_ok = start == 0 || !is_ident(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_ident(bytes[end]);
        if before_ok && after_ok {
            return true;
        }
        from = end;
    }
    false
}

/// The lines of `source` that are not test code: a `#[cfg(test)]` item is
/// skipped up to its closing brace (or its `;`).
fn production_lines(source: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut lines = source.lines().enumerate().peekable();
    let mut in_block_comment = false;
    while let Some((index, line)) = lines.next() {
        let trimmed = line.trim_start();
        if in_block_comment {
            if trimmed.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if trimmed.starts_with("/*") {
            in_block_comment = !trimmed.contains("*/");
            continue;
        }
        if let Some(after) = trimmed.strip_prefix("#[cfg(test)]") {
            // Skip the attributed item: count braces from here until they close.
            let mut depth: i64 = 0;
            let mut opened = false;
            let mut rest = code_of(after);
            loop {
                for c in rest.chars() {
                    match c {
                        '{' => {
                            depth += 1;
                            opened = true;
                        }
                        '}' => depth -= 1,
                        _ => {}
                    }
                }
                let ended_without_body = !opened && rest.trim_end().ends_with(';');
                if (opened && depth <= 0) || ended_without_body {
                    break;
                }
                match lines.next() {
                    Some((_, next)) => rest = code_of(next),
                    None => break,
                }
            }
            continue;
        }
        out.push((index, line));
    }
    out
}

/// Every mechanic named under `src_dir`, test code aside.
pub fn boundary_violations(src_dir: &Path) -> Vec<Violation> {
    let mut files = Vec::new();
    rust_files(src_dir, &mut files);
    files.sort();
    let mut found = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        for (index, line) in production_lines(&source) {
            let code = code_of(line);
            let mut hit = |needle: &'static str| {
                found.push(Violation {
                    file: file.clone(),
                    line: index + 1,
                    needle,
                })
            };
            for (path, _) in FORBIDDEN_PATHS {
                if names_forbidden(&code, path) {
                    hit(path);
                }
            }
            let compact: String = code.chars().filter(|c| !c.is_whitespace()).collect();
            if MECHANIC_CRATES.iter().any(|krate| {
                compact.contains(&format!("{krate}::{{"))
                    || (names(&code, krate) && code.contains(" as "))
            }) {
                hit(HIDDEN_CRATE);
            }
        }
    }
    found
}

/// Whether `code` names `path` at a place no [`ALLOWED`] child covers.
fn names_forbidden(code: &str, path: &str) -> bool {
    let bytes = code.as_bytes();
    let mut from = 0;
    while let Some(i) = code[from..].find(path) {
        let start = from + i;
        let end = start + path.len();
        let before_ok = start == 0 || !is_ident(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_ident(bytes[end]);
        let allowed = ALLOWED.iter().any(|ok| {
            ok.starts_with(path)
                && code[start..].starts_with(ok)
                && code[start + ok.len()..]
                    .bytes()
                    .next()
                    .is_none_or(|b| !is_ident(b))
        });
        if before_ok && after_ok && !allowed {
            return true;
        }
        from = end;
    }
    false
}

fn why(needle: &str) -> &'static str {
    FORBIDDEN_PATHS
        .iter()
        .find(|(p, _)| *p == needle)
        .map(|(_, why)| *why)
        .unwrap_or("renaming a mechanic crate, or grouping at its root, hides a forbidden path")
}

#[test]
fn the_decision_side_reaches_no_mechanic_but_through_the_runner_contract() {
    let root = tidy::workspace_root();
    let src = root.join("crates/pdo-run/src");
    let violations: Vec<String> = boundary_violations(&src)
        .iter()
        .map(|v| {
            format!(
                "{}:{} names `{}` ({})",
                v.file.strip_prefix(&root).unwrap_or(&v.file).display(),
                v.line,
                v.needle,
                why(v.needle)
            )
        })
        .collect();
    assert!(
        violations.is_empty(),
        "the run context speaks to tmux, git and Docker only through the runner \
         contract (crates/pdo-runner, CORE-387):\n{}",
        violations.join("\n")
    );
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/runner_boundary")
        .join(name)
}

#[test]
fn a_faulty_file_fails_the_runner_boundary_test() {
    let found: Vec<(usize, &str)> = boundary_violations(&fixture("faulty"))
        .iter()
        .map(|v| (v.line, v.needle))
        .collect();
    assert_eq!(
        found,
        vec![
            (3, "pdo_workspace::adapters"),
            (4, "Tmux"),
            (7, "Command"),
            (12, "pdo_session::application"),
            (15, "pdo_sandbox::adapters"),
            (17, "pdo_workspace::adapters"),
            (18, "pdo_session::application"),
            (21, HIDDEN_CRATE),
            (22, HIDDEN_CRATE),
            (24, "Command"),
            (26, "pdo_sandbox::adapters"),
        ]
    );
}

#[test]
fn a_clean_file_and_test_code_pass_the_runner_boundary_test() {
    assert_eq!(boundary_violations(&fixture("clean")), Vec::new());
}

#[test]
fn only_whole_segments_count() {
    assert!(names(
        "use pdo_session::application::ports::{Tmux, X};",
        "Tmux"
    ));
    assert!(names("tmux: &dyn Tmux,", "Tmux"));
    assert!(!names("pub struct TmuxManagerSessions;", "Tmux"));
    assert!(!names("let tmux_cmd = 1;", "Tmux"));
    assert!(names_forbidden(
        "pdo_sandbox::adapters::host::host_uid()",
        "pdo_sandbox::adapters"
    ));
    assert!(!names_forbidden(
        "pdo_sandbox::adapters::env::default_sandbox_with(None)",
        "pdo_sandbox::adapters"
    ));
    assert!(names_forbidden(
        "pdo_sandbox::adapters::envoy::x()",
        "pdo_sandbox::adapters"
    ));
    assert!(!names(&code_of("let s = \"Tmux\";"), "Tmux"));
}

/// The crates of the core an extension's API may not depend on: the API
/// carries the runner contract's frames opaque (CORE-388), it never knows
/// the contract's types.
fn core_dependencies(manifest: &str) -> Vec<String> {
    let mut in_dependencies = false;
    let mut found = Vec::new();
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_dependencies = line == "[dependencies]";
            continue;
        }
        if in_dependencies && line.starts_with("pdo-") {
            if let Some(name) = line.split(['.', ' ', '=']).next() {
                found.push(name.to_string());
            }
        }
    }
    found
}

#[test]
fn the_extension_api_depends_on_no_crate_of_the_core() {
    let manifest =
        std::fs::read_to_string(tidy::workspace_root().join("crates/pdo-extension-api/Cargo.toml"))
            .unwrap();
    assert_eq!(
        core_dependencies(&manifest),
        Vec::<String>::new(),
        "pdo-extension-api must depend on no crate of the core (pdo-runner above all): \
         an extension carries the runner frames without their types"
    );
}

#[test]
fn a_core_dependency_of_a_manifest_is_found() {
    let manifest = "[dependencies]\nserde.workspace = true\npdo-runner.workspace = true\n\
                    [dev-dependencies]\npdo-kernel = { path = \"x\" }\n";
    assert_eq!(core_dependencies(manifest), vec!["pdo-runner"]);
}
