//! Rust source read as text, its test code, its comments and its string
//! literals aside: what the checks of the frontiers look for a name in.

use std::path::{Path, PathBuf};

/// The Rust files under `dir`, its test files aside (a `tests/` directory, a
/// `tests.rs`, a `test_support.rs`).
pub fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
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
pub fn code_of(line: &str) -> String {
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

/// Whether `b` is a byte of an identifier.
pub fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Whether `code` names `path` as whole segments: `pdo_sandbox::adapters::x`,
/// `dyn Tmux`, `ports::{Tmux, …}`, but not `TmuxCli` or `my_pdo_sandbox`.
pub fn names(code: &str, path: &str) -> bool {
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
pub fn production_lines(source: &str) -> Vec<(usize, &str)> {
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
