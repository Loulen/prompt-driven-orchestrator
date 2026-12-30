//! The **removal guard** of a harness (CORE-553): `claude` stops an `rm` whose
//! target it cannot read and asks a person to allow it, even with permissions
//! bypassed. Nobody watches an automatic node: the main agent loses two
//! minutes on it, a subagent waits for ever. The harness runs a hook as it is
//! about to ask; PDO's answers « no » at once, saying how to write the removal.
//!
//! PDO holds no copy of the harness's rule: the hook only runs for a command
//! the harness already stopped, so nothing it lets through is ever refused.

use super::*;

/// The hook a harness runs when it is about to ask for a permission, and the
/// tool PDO answers for, as the harness names them in its settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemovalGuard {
    /// The hook event (`PermissionRequest`).
    pub event: &'static str,
    /// The tool that runs a shell command, the hook's matcher (`Bash`).
    pub tool: &'static str,
}

/// `claude`'s guard (measured on Claude Code 2.1.358): `PermissionRequest`
/// runs once for each command its check stops, main agent and subagent alike,
/// never for one it lets through. A hook that fails or says nothing leaves the
/// question on the screen.
pub const CLAUDE_REMOVAL_GUARD: RemovalGuard = RemovalGuard {
    event: "PermissionRequest",
    tool: "Bash",
};

/// The command of the guard's hook. `; exit 0` unconditionally: a `pdo` that
/// fails, or an older one without the command, leaves the harness's question.
pub const REMOVAL_GUARD_COMMAND: &str = "pdo hook permission-request; exit 0";

/// How long, in seconds, the harness waits for the hook before it asks anyway.
pub(super) const REMOVAL_GUARD_TIMEOUT_SECS: u64 = 5;

/// All the agent reads of the refusal: it must be enough to go on.
const REFUSAL: &str = "PDO refused this command at once and nothing in it ran: Claude Code cannot \
     tell what its rm would remove, and would have waited for a person. If this removal is part \
     of your task, write its target plainly: a literal absolute path (`rm -f /tmp/shots/*.png`), \
     or a guarded variable (`rm -f \"${DIR:?}\"/*.png`). After a `cd`, use the absolute path. \
     Never remove the working directory itself. If nothing is to be removed and `rm` is only in \
     the text of a file you are writing, write that file with your file-writing tool instead. Do \
     not move the removal into a script or another tool to get past this check: if you cannot name \
     what it removes, leave it and say so.";

impl RemovalGuard {
    /// What the hook prints for its JSON input `stdin`: the refusal when the
    /// harness is about to ask for a command that removes files. `None` for
    /// anything else, an input that cannot be read included: the hook prints
    /// nothing and the question shows.
    pub fn answer(&self, stdin: &str) -> Option<String> {
        let input: serde_json::Value = serde_json::from_str(stdin).ok()?;
        if input.get("tool_name")?.as_str()? != self.tool {
            return None;
        }
        let command = input.pointer("/tool_input/command")?.as_str()?;
        removes(command).then(|| {
            serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": self.event,
                    "decision": { "behavior": "deny", "message": REFUSAL },
                }
            })
            .to_string()
        })
    }
}

/// Whether `command` holds `rm` or `rmdir` as a whole word, a path to it
/// (`/bin/rm`) included; not a longer word (`farm`), a file (`rm.txt`) nor an
/// option (`--rm`).
fn removes(command: &str) -> bool {
    let in_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    command
        .split(|c: char| !in_word(c))
        .any(|word| matches!(word, "rm" | "rmdir"))
}

/// The removal guard `harness` declares, or `None` (no hook armed, nothing said
/// in the preamble). A dispatch point (ADR-0051): read off the catalogue, never
/// off the name; a data-declared harness has none.
pub fn removal_guard(harness: &str) -> Option<RemovalGuard> {
    probes_for(harness).and_then(|p| p.removal_guard())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::registry::{CLAUDE, COPILOT, OPENCODE, PI};

    /// The hook's input as Claude Code 2.1.358 writes it, `agent` its extra
    /// fields under a subagent.
    fn input(tool: &str, command: &str, agent: serde_json::Value) -> String {
        let mut input = serde_json::json!({
            "session_id": "0c5fd1f4-0000-4000-8000-000000000000",
            "transcript_path": "/home/me/.claude/projects/-tmp-w/0c5fd1f4.jsonl",
            "cwd": "/tmp/w",
            "permission_mode": "bypassPermissions",
            "hook_event_name": "PermissionRequest",
            "tool_name": tool,
            "tool_input": { "command": command, "description": "Clean up" },
            "permission_suggestions": [],
        });
        for (key, value) in agent.as_object().into_iter().flatten() {
            input[key] = value.clone();
        }
        input.to_string()
    }

    fn main_agent(command: &str) -> String {
        input("Bash", command, serde_json::json!({}))
    }

    fn refusal(stdin: &str) -> Option<serde_json::Value> {
        CLAUDE_REMOVAL_GUARD
            .answer(stdin)
            .map(|out| serde_json::from_str(&out).expect("one JSON object"))
    }

    #[test]
    fn a_removal_claude_code_asks_about_is_refused_with_how_to_write_it() {
        let subagent = input(
            "Bash",
            "cd /tmp/x; python3 -c 'print(1)'; rm shots/*",
            serde_json::json!({ "agent_id": "a1b2c3", "agent_type": "general-purpose" }),
        );
        for stdin in [main_agent("rm -f $VIDE/*.png"), subagent] {
            let out = refusal(&stdin).expect("refused");
            let said = &out["hookSpecificOutput"];
            assert_eq!(said["hookEventName"], "PermissionRequest");
            assert_eq!(said["decision"]["behavior"], "deny");
            assert_eq!(said["decision"]["interrupt"], serde_json::Value::Null);
            let message = said["decision"]["message"].as_str().unwrap();
            assert!(message.starts_with("PDO refused this command at once and nothing in it ran"));
            assert!(message.contains("a literal absolute path (`rm -f /tmp/shots/*.png`)"));
            assert!(message.contains("a guarded variable (`rm -f \"${DIR:?}\"/*.png`)"));
            assert!(!message.contains("  "), "{message}");
        }
    }

    /// Claude Code also stops a long command that only writes the word in a
    /// file (a heredoc past some 10,000 characters, measured on 2.1.358): the
    /// agent must read how to write that file, before what it may not do.
    #[test]
    fn a_file_that_only_quotes_a_removal_is_sent_to_the_file_writing_tool() {
        let text = "let line = \"some text\";\n".repeat(500);
        let heredoc = format!("cat > /tmp/w/a.rs <<'EOF'\n{text}\"/bin/rm -rf $X/\"\nEOF");
        let out = refusal(&main_agent(&heredoc)).expect("refused");
        let message = out["hookSpecificOutput"]["decision"]["message"]
            .as_str()
            .unwrap();
        let write_it = message
            .find("write that file with your file-writing tool")
            .expect("says how to write the file");
        assert!(write_it < message.find("Do not move the removal").unwrap());
    }

    #[test]
    fn a_removal_is_seen_wherever_the_shell_runs_it() {
        for command in [
            "/bin/rm -rf $X/",
            "rmdir $X/*",
            "bash -c 'rm -f $X/*.png'",
            "echo $(rm -f $X/*.png)",
            "ls\nrm *",
            "true;rm *",
            "\\rm -rf *",
        ] {
            assert!(refusal(&main_agent(command)).is_some(), "{command}");
        }
    }

    #[test]
    fn anything_but_a_removal_is_left_to_the_harness() {
        for command in [
            "echo ask-me please",
            "farm build",
            "cat rm.txt",
            "docker run --rm $IMAGE",
            "echo rm-old rm_all",
            "",
        ] {
            assert_eq!(refusal(&main_agent(command)), None, "{command}");
        }
        let other_tool = input("Write", "rm -f $X/*", serde_json::json!({}));
        assert_eq!(refusal(&other_tool), None);
        let whole = main_agent("rm -f $X/*");
        let cut = &whole[..whole.len() - 1];
        for unreadable in ["", "not json", "[]", "null", r#"{"tool_name":"Bash"}"#, cut] {
            assert_eq!(refusal(unreadable), None, "{unreadable}");
        }
    }

    #[test]
    fn only_claude_declares_its_removal_guard() {
        assert_eq!(removal_guard(CLAUDE), Some(CLAUDE_REMOVAL_GUARD));
        for harness in [PI, COPILOT, OPENCODE, "my-claude-wrapper"] {
            assert_eq!(removal_guard(harness), None, "{harness}");
        }
    }
}
