//! `pdo hook permission-request` through the real binary (CORE-553): what
//! Claude Code's hook reads when it is about to ask for a permission. The
//! refusal of a removal on stdout, nothing otherwise, always exit `0`, without
//! a daemon nor a node session.

use std::io::Write;
use std::process::{Command, Stdio};

/// The hook's stdout for `stdin`, once its exit code is checked.
fn hook(stdin: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pdo"))
        .args(["hook", "permission-request"])
        .env("PDO_DAEMON_URL", "http://127.0.0.1:1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn pdo");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "stderr=\n{stderr}");
    assert_eq!(stderr, "", "nothing for the harness to show");
    String::from_utf8(output.stdout).unwrap()
}

fn asks(command: &str) -> String {
    serde_json::json!({
        "hook_event_name": "PermissionRequest",
        "tool_name": "Bash",
        "tool_input": { "command": command },
    })
    .to_string()
}

#[test]
fn a_removal_the_harness_asks_about_is_refused_without_a_daemon() {
    let out: serde_json::Value = serde_json::from_str(&hook(&asks("rm -f $VIDE/*.png"))).unwrap();
    let said = &out["hookSpecificOutput"];
    assert_eq!(said["hookEventName"], "PermissionRequest");
    assert_eq!(said["decision"]["behavior"], "deny");
    assert!(said["decision"]["message"]
        .as_str()
        .unwrap()
        .contains("a literal absolute path"));
}

#[test]
fn any_other_question_and_an_unreadable_input_get_no_answer() {
    for stdin in [asks("echo ask-me please").as_str(), "", "not json"] {
        assert_eq!(hook(stdin), "", "{stdin}");
    }
}

/// Reserved for the harness's hooks: not in `pdo --help`.
#[test]
fn the_hook_is_out_of_the_help() {
    let help = Command::new(env!("CARGO_BIN_EXE_pdo"))
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&help.stdout).into_owned();
    assert!(help.contains("wait-user"), "{help}");
    assert!(
        !help.lines().any(|l| l.trim_start().starts_with("hook")),
        "{help}"
    );
}
