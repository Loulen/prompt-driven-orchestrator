//! The daemon of a test runs on that test's runtime: `TestDaemon` serves in
//! the test's process, on the tokio runtime of its `#[tokio::test]`, single
//! threaded by default. A test that sleeps its thread (`std::thread::sleep`)
//! while it waits for something the daemon does freezes the daemon for as
//! long: nothing it should do meanwhile happens, and the test then fails
//! when the machine is busy, while it passes alone.
//!
//! The check reads `crates/pdo/tests/` as text, the home of `TestDaemon`:
//! every `std::thread::sleep`, and every bare `sleep(` of a file that imports
//! it. A sleep that never runs on the daemon's runtime (a sync `#[test]`, a
//! thread of its own, the setup or the teardown), or that blocks it on
//! purpose (a hook made slow to prove the daemon bears it), says so with a
//! `// blocking: <why>` comment on its line or the line above. It does not
//! see the other blocking waits (a channel's `recv`, `Child::wait`, a
//! blocking HTTP client) nor the tests of the other crates.

use std::path::{Path, PathBuf};

/// The comment that lets a thread sleep through: it says why it never runs
/// on the daemon's runtime, or why it blocks it on purpose.
const BLOCKING_MARK: &str = "// blocking:";

/// One line that would freeze the daemon of a test.
#[derive(Debug, PartialEq, Eq)]
struct Violation {
    line: usize,
    why: &'static str,
}

/// `line` without its `//` comment and its string literals.
fn code_of(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    // A `'"'` opens no string.
    let line = line.replace("'\"'", "' '");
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

/// The lines of `source` (a file of `crates/pdo/tests/`) that would freeze
/// the daemon of its tests.
fn violations(source: &str) -> Vec<Violation> {
    let lines: Vec<&str> = source.lines().collect();
    let imported = lines.iter().any(|line| {
        let code = code_of(line);
        let code = code.trim_start();
        code.starts_with("use ") && code.contains("std::thread") && names_sleep(code)
    });
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let code = code_of(line);
        if code.trim_start().starts_with("use ") {
            continue;
        }
        let sleeps = code.contains("thread::sleep") || imported && bare_sleep(&code);
        let marked = line.contains(BLOCKING_MARK) || marked_above(&lines[..index]);
        if sleeps && !marked {
            found.push(Violation {
                line: index + 1,
                why: "a thread sleep: `tokio::time::sleep(..).await`, or `// blocking: <why>` \
                      when it never runs on the daemon's runtime or blocks it on purpose",
            });
        }
    }
    found
}

/// Whether the comment lines right above (`above` ends there) open with
/// [`BLOCKING_MARK`]: a reason may take several lines.
fn marked_above(above: &[&str]) -> bool {
    above
        .iter()
        .rev()
        .map(|line| line.trim_start())
        .take_while(|line| line.starts_with("//"))
        .any(|line| line.starts_with(BLOCKING_MARK))
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `code` names `sleep` as a whole word.
fn names_sleep(code: &str) -> bool {
    code.match_indices("sleep").any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + "sleep".len()..].chars().next();
        !before.is_some_and(is_ident) && !after.is_some_and(is_ident)
    })
}

/// Whether `code` calls a bare `sleep(`: not `tokio::time::sleep(`, not a
/// method, not `my_sleep(`.
fn bare_sleep(code: &str) -> bool {
    code.match_indices("sleep(").any(|(at, _)| {
        let before = code[..at].trim_end();
        !(before.ends_with("::") || before.ends_with('.') || before.ends_with(is_ident))
    })
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn no_test_of_the_daemon_freezes_its_runtime() {
    let root = tidy::workspace_root();
    let mut files = Vec::new();
    rust_files(&root.join("crates/pdo/tests"), &mut files);
    files.sort();
    assert!(!files.is_empty(), "crates/pdo/tests read");
    let found: Vec<String> = files
        .iter()
        .flat_map(|file| {
            let source = std::fs::read_to_string(file).unwrap();
            let shown = file
                .strip_prefix(&root)
                .unwrap_or(file)
                .display()
                .to_string();
            violations(&source)
                .into_iter()
                .map(move |v| format!("{shown}:{}: {}", v.line, v.why))
        })
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_thread_sleep_is_seen_unless_it_says_why() {
    let source = "async fn wait() {\n    std::thread::sleep(d);\n}\n\
                  fn sync_side() {\n    std::thread::sleep(d); // blocking: a thread of its own\n\
                  \x20   // blocking: a sync #[test],\n    // on two lines\n    std::thread::sleep(d);\n}\n\
                  // std::thread::sleep(d) in a comment\nlet s = \"thread::sleep\";\n";
    let lines: Vec<usize> = violations(source).iter().map(|v| v.line).collect();
    assert_eq!(lines, [2]);
}

#[test]
fn a_sleep_imported_then_called_bare_is_seen() {
    let source = "use std::thread::{sleep, spawn};\nasync fn wait() {\n    sleep(d);\n\
                  \x20   tokio::time::sleep(d).await;\n    my_sleep(d);\n}\n";
    let lines: Vec<usize> = violations(source).iter().map(|v| v.line).collect();
    assert_eq!(lines, [3]);
    let tokio_only = "use tokio::time::sleep;\nasync fn wait() {\n    sleep(d).await;\n}\n";
    assert_eq!(violations(tokio_only), []);
}
