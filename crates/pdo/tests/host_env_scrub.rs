//! CORE-596: a suite run straight from a PDO node (`cargo nextest run`, no
//! `make`) must not hand the node's identity nor its git settings to its daemons
//! and children. The `it` binary strips every inherited `PDO_*` but the build
//! knobs, and every `GIT_*`, at process start (`common::host_env`); a test sets
//! its own after.

use crate::common::host_env::{
    inherited_node_vars, without_harnesses, HOST_HARNESSES, KEPT_PDO_VARS, SCRUBBED_MARKER,
};

/// The node variables the parent hands the probe, all fake.
const FAKE_NODE_VARS: &[(&str, &str)] = &[
    ("PDO_TOKEN", "fake-596"),
    ("PDO_DAEMON_URL", "http://127.0.0.1:9"),
    ("PDO_RUN_ID", "fake-run"),
    ("PDO_NODE_ID", "FAKE"),
    ("PDO_NODE_ITER", "1"),
    ("PDO_PUBLIC_URL", "https://example.test"),
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_CONFIG_COUNT", "1"),
    ("GIT_CONFIG_KEY_0", "credential.helper"),
    ("GIT_CONFIG_VALUE_0", "fake-735"),
    ("GIT_ASKPASS", ""),
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_AUTHOR_NAME", "Fake Node"),
];

#[test]
fn the_strip_keeps_only_the_build_knobs_and_foreign_vars() {
    let keys = [
        "PDO_TOKEN",
        "PDO_FRONTEND_DIST",
        "PATH",
        "PDO_SKIP_FRONTEND_BUILD",
        "PDO_RUN_ID",
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_KEY_0",
        "GITHUB_TOKEN",
        "GIT_ASKPASS",
        "GIT_AUTHOR_NAME",
        "GIT_SSH_COMMAND",
    ];
    let removed = inherited_node_vars(keys.iter().map(|k| k.to_string()));
    assert_eq!(
        removed,
        [
            "PDO_TOKEN",
            "PDO_RUN_ID",
            "GIT_CONFIG_GLOBAL",
            "GIT_CONFIG_KEY_0",
            "GIT_ASKPASS",
            "GIT_AUTHOR_NAME",
            "GIT_SSH_COMMAND",
        ]
    );
    for kept in KEPT_PDO_VARS {
        assert!(inherited_node_vars([kept.to_string()]).is_empty(), "{kept}");
    }
}

#[test]
fn no_harness_of_the_host_is_on_the_path_of_a_test() {
    let path = std::env::var_os("PATH").expect("a PATH");
    for dir in std::env::split_paths(&path) {
        for harness in HOST_HARNESSES {
            let found = dir.join(harness);
            assert!(!found.exists(), "{} is still there", found.display());
        }
    }
    assert!(std::env::var_os("SHELL").is_none());
}

#[test]
fn a_folder_holding_a_harness_keeps_its_other_executables() {
    let host = tempfile::tempdir().expect("host");
    let cache = tempfile::tempdir().expect("cache");
    for name in ["claude", "node"] {
        std::fs::write(host.path().join(name), "").expect(name);
    }
    let shadow = without_harnesses(host.path(), cache.path()).expect("a shadow");
    assert!(shadow.join("node").is_file());
    assert!(!shadow.join("claude").exists());
    // The same folder answers the same shadow, and one without a harness is itself.
    let again = without_harnesses(host.path(), cache.path());
    assert_eq!(again.as_deref(), Some(shadow.as_path()));
    std::fs::remove_file(host.path().join("claude")).expect("uninstall");
    let plain = without_harnesses(host.path(), cache.path());
    assert_eq!(plain.as_deref(), Some(host.path()));
}

/// The marker the probe inherits: none (a process started by a node), this
/// process's own (a child it spawns), or another process's (a descendant
/// further down, e.g. an agent in a test daemon's node).
enum Marker {
    None,
    Ours,
    Foreign,
}

fn run_probe(probe: &str, marker: Marker) -> std::process::Output {
    let mut command = std::process::Command::new(std::env::current_exe().expect("current exe"));
    match marker {
        Marker::None => {
            command.env_remove(SCRUBBED_MARKER);
        }
        Marker::Ours => {}
        Marker::Foreign => {
            command.env(SCRUBBED_MARKER, "1");
        }
    }
    command
        .args([
            "--exact",
            probe,
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ])
        .envs(FAKE_NODE_VARS.iter().copied())
        .env("PDO_SKIP_FRONTEND_BUILD", "1")
        .output()
        .expect("re-run the test binary")
}

fn assert_probe_passed(output: &std::process::Output) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "probe failed:\n{stdout}\n{stderr}");
    assert!(
        stdout.contains("1 passed"),
        "the probe did not run:\n{stdout}"
    );
}

/// Re-runs this binary on [`probe`] with fake node variables in its
/// environment, as a node session would hand them.
#[test]
fn a_fresh_test_process_starts_without_the_inherited_node_vars() {
    assert_probe_passed(&run_probe("host_env_scrub::probe", Marker::None));
}

/// A test that re-runs this binary hands its child `PDO_*` and `GIT_*` on purpose: the
/// child of a stripped process keeps them.
#[test]
fn a_child_of_a_stripped_process_keeps_what_its_parent_set() {
    assert!(std::env::var_os(SCRUBBED_MARKER).is_some());
    assert_probe_passed(&run_probe("host_env_scrub::probe_child", Marker::Ours));
}

/// The marker reaches every descendant (a test daemon, its tmux sessions, an
/// agent running the suite in one of them): only the direct child of the
/// process that set it keeps its `PDO_*` and `GIT_*`, the others strip again.
#[test]
fn a_descendant_further_down_strips_again() {
    assert_probe_passed(&run_probe("host_env_scrub::probe", Marker::Foreign));
}

/// Run only by [`a_child_of_a_stripped_process_keeps_what_its_parent_set`].
#[test]
#[ignore = "probe, re-run by a_child_of_a_stripped_process_keeps_what_its_parent_set"]
fn probe_child() {
    for (key, value) in FAKE_NODE_VARS {
        assert_eq!(std::env::var(key).as_deref(), Ok(*value), "{key}");
    }
}

/// Run only by [`a_fresh_test_process_starts_without_the_inherited_node_vars`]
/// and [`a_descendant_further_down_strips_again`].
#[test]
#[ignore = "probe, re-run by a_fresh_test_process_starts_without_the_inherited_node_vars"]
fn probe() {
    for (key, _) in FAKE_NODE_VARS {
        assert!(std::env::var_os(key).is_none(), "{key} survived the strip");
    }
    assert_eq!(std::env::var("PDO_SKIP_FRONTEND_BUILD").as_deref(), Ok("1"));

    // A variable a test sets itself comes after the strip: its children see it.
    std::env::set_var("PDO_TERMINAL", "set-by-the-test");
    std::env::set_var("GIT_COMMITTER_NAME", "set-by-the-test");
    let child = std::process::Command::new("env").output().expect("run env");
    let child_env = String::from_utf8_lossy(&child.stdout);
    for (key, _) in FAKE_NODE_VARS {
        assert!(!child_env.contains(&format!("{key}=")), "a child saw {key}");
    }
    assert!(
        child_env.contains("PDO_TERMINAL=set-by-the-test"),
        "{child_env}"
    );
    assert!(
        child_env.contains("GIT_COMMITTER_NAME=set-by-the-test"),
        "{child_env}"
    );
    assert!(
        child_env.contains("PDO_SKIP_FRONTEND_BUILD=1"),
        "{child_env}"
    );
}
