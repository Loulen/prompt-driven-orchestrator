//! The runner contract's frontier (CORE-387): the decision side of a Run —
//! the `run` context — never reaches tmux, git or Docker but through the
//! runner contract (`pdo-runner`). The embedded Runner holds every mechanic.
//!
//! The test reads `crates/pdo-run/src`, test code aside (a `#[cfg(test)]`
//! item, a `tests.rs`, a `tests/` directory), for the paths of the mechanics
//! and for a raw `Command::new("git" | "tmux" | "docker")`. The fixtures under
//! `tests/fixtures/runner_boundary/` prove it catches a faulty file and lets a
//! clean one through.

use std::path::{Path, PathBuf};

/// A path the decision side must never name, and the Runner operation that
/// replaces it.
const FORBIDDEN_PATHS: &[(&str, &str)] = &[
    (
        "pdo_session::application::launch",
        "a session launch is the Runner's: `Runner::launch_node`",
    ),
    (
        "pdo_session::application::reap",
        "a session reap is the Runner's: `Sessions::reap_node_session`",
    ),
    (
        "pdo_session::application::messages",
        "a message to an agent is the Runner's: `Sessions::send_message`",
    ),
    (
        "Tmux",
        "tmux is the Runner's: the `Sessions` operations of the runner contract",
    ),
    (
        "pdo_workspace::adapters::git",
        "git is the Runner's: the `Workspaces` and `Reads` operations",
    ),
    (
        "pdo_workspace::adapters::fs::provisioner",
        "provisioning a worktree is the Runner's: `Workspaces::provision_*`",
    ),
    (
        "pdo_sandbox::adapters",
        "Docker and the staged home are the Runner's: the `Sandboxes` operations",
    ),
];

/// The sandbox adapters that are no mechanic of a Run: the instance default
/// read from the environment, the profile store, the profile routes.
const ALLOWED_SANDBOX_ADAPTERS: &[&str] = &[
    "pdo_sandbox::adapters::env",
    "pdo_sandbox::adapters::sqlite_profiles",
    "pdo_sandbox::adapters::instance_defaults",
    "pdo_sandbox::adapters::http",
];

/// A process the decision side must never start itself.
const FORBIDDEN_COMMANDS: &[&str] = &[
    "Command::new(\"git\")",
    "Command::new(\"tmux\")",
    "Command::new(\"docker\")",
];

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
            for (path, _) in FORBIDDEN_PATHS {
                let allowed = *path == "pdo_sandbox::adapters"
                    && ALLOWED_SANDBOX_ADAPTERS.iter().any(|ok| names(&code, ok));
                if names(&code, path) && !allowed {
                    found.push(Violation {
                        file: file.clone(),
                        line: index + 1,
                        needle: path,
                    });
                }
            }
            // `code_of` strips the string literals, so the raw line answers.
            let raw = line.split("//").next().unwrap_or(line);
            for command in FORBIDDEN_COMMANDS {
                if raw.contains(command) {
                    found.push(Violation {
                        file: file.clone(),
                        line: index + 1,
                        needle: command,
                    });
                }
            }
        }
    }
    found
}

fn why(needle: &str) -> &'static str {
    FORBIDDEN_PATHS
        .iter()
        .find(|(p, _)| *p == needle)
        .map(|(_, why)| *why)
        .unwrap_or("a process of the mechanics is the Runner's to start")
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
            (3, "pdo_workspace::adapters::git"),
            (4, "Tmux"),
            (7, "Command::new(\"git\")"),
            (12, "pdo_session::application::launch"),
            (15, "pdo_sandbox::adapters"),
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
    assert!(names(
        "pdo_sandbox::adapters::host::host_uid()",
        "pdo_sandbox::adapters"
    ));
    assert!(!names(&code_of("let s = \"Tmux\";"), "Tmux"));
}
