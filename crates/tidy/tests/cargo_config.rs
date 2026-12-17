//! A build of this workspace embeds its own UI (`crates/pdo/build.rs`). When the
//! workspace sits under a directory whose `.cargo/config.toml` sets
//! `PDO_FRONTEND_DIST` for its own project, cargo merges that value here: our
//! `.cargo/config.toml` resets it to empty, which `build.rs` treats as unset.
//!
//! Only one spelling works. A bare `""` fails to merge with a parent's table,
//! and `{ value = "" }` inherits the parent's `relative = true`, so the value
//! becomes the directory holding `.cargo/`; `force = false` keeps a parent's
//! `force = true` from overriding an exported value. This check keeps the one
//! that works.

const RESET: &str = r#"PDO_FRONTEND_DIST = { value = "", relative = false, force = false }"#;

/// The non-comment lines of the `[env]` table that set `name`.
fn env_entries<'a>(config: &'a str, name: &str) -> Vec<&'a str> {
    let mut in_env = false;
    let mut found = Vec::new();
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_env = line == "[env]";
            continue;
        }
        let key = line.split('=').next().unwrap_or("").trim();
        if in_env && !line.starts_with('#') && key == name {
            found.push(line);
        }
    }
    found
}

/// `None` when `config` resets `PDO_FRONTEND_DIST` the one way that works,
/// otherwise what is wrong.
fn reset_problem(config: &str) -> Option<String> {
    match env_entries(config, "PDO_FRONTEND_DIST").as_slice() {
        [entry] if *entry == RESET => None,
        [] => Some(format!("no `{RESET}` in [env]")),
        entries => Some(format!(
            "expected exactly `{RESET}` in [env], found {entries:?}"
        )),
    }
}

#[test]
fn the_cargo_config_resets_an_inherited_frontend_dist() {
    let path = tidy::workspace_root().join(".cargo/config.toml");
    let config =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    if let Some(problem) = reset_problem(&config) {
        panic!(
            ".cargo/config.toml: {problem}. A parent directory's value would make build.rs embed \
             its UI, or panic on an unbuilt one."
        );
    }
}

#[test]
fn only_the_working_spelling_passes() {
    let config = |entry: &str| format!("[env]\nTS_RS_LARGE_INT = \"number\"\n{entry}\n");
    assert_eq!(reset_problem(&config(RESET)), None);
    for broken in [
        r#"PDO_FRONTEND_DIST = """#,
        r#"PDO_FRONTEND_DIST = { value = "" }"#,
        r#"PDO_FRONTEND_DIST = { value = "", relative = false }"#,
        r#"# PDO_FRONTEND_DIST = { value = "", relative = false }"#,
        "",
    ] {
        assert!(
            reset_problem(&config(broken)).is_some(),
            "{broken:?} must fail"
        );
    }
    assert!(
        reset_problem(&format!("[other]\n{RESET}\n")).is_some(),
        "outside [env] it must fail"
    );
}
