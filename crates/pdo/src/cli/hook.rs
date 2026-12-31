//! `pdo hook permission-request`: run by Claude Code's hook as it is about to
//! ask for a permission (CORE-553), it prints the refusal of a removal the
//! harness cannot read. Local and mute otherwise: no daemon, no session, always
//! exit `0`. Out of the help: never an agent's command.

use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;

use pdo_harness::probes::CLAUDE_REMOVAL_GUARD;

use super::HookAction;

/// The most of its input the hook reads: a longer one is cut, so not read as
/// JSON, and the harness asks its question.
const INPUT_MAX_BYTES: u64 = 1 << 20;

pub fn run_hook(action: HookAction) -> ExitCode {
    match action {
        HookAction::PermissionRequest => {
            if let Some(answer) = input().and_then(|i| CLAUDE_REMOVAL_GUARD.answer(&i)) {
                // A closed stdout leaves the question on the screen, as no answer does.
                let _ = writeln!(std::io::stdout(), "{answer}");
            }
        }
    }
    ExitCode::SUCCESS
}

/// The hook's JSON input. `None` on a terminal, or when it cannot be read.
fn input() -> Option<String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return None;
    }
    let mut input = String::new();
    stdin
        .lock()
        .take(INPUT_MAX_BYTES)
        .read_to_string(&mut input)
        .ok()?;
    Some(input)
}
