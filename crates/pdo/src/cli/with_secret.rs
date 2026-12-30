//! The command of `pdo secret exec`, run with the secret in its environment.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitCode};

use pdo_run::adapters::cli::WithSecret;

/// The command is there and cannot be run, as a shell says it.
const EXIT_NOT_RUNNABLE: u8 = 126;
/// There is no such command.
const EXIT_NO_COMMAND: u8 = 127;

/// The command takes this process's place: its signals, its terminal and its
/// exit code are its own. Answers only when it cannot be run.
pub fn exec_with_secret(with: WithSecret) -> ExitCode {
    let (program, args) = (&with.command[0], &with.command[1..]);
    let refused = Command::new(program)
        .args(args)
        .env(&with.name, OsString::from_vec(with.value))
        .exec();
    eprintln!("Error: cannot run {}: {refused}", program.to_string_lossy());
    ExitCode::from(match refused.kind() {
        std::io::ErrorKind::NotFound => EXIT_NO_COMMAND,
        _ => EXIT_NOT_RUNNABLE,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_cannot_be_run_has_the_code_a_shell_gives_it() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain");
        std::fs::write(&plain, "no program").unwrap();
        for (program, code) in [
            (dir.path().join("none"), EXIT_NO_COMMAND),
            (plain, EXIT_NOT_RUNNABLE),
        ] {
            let answered = exec_with_secret(WithSecret {
                name: "DEMO".into(),
                value: b"a value".to_vec(),
                command: vec![program.into()],
            });
            assert_eq!(answered, ExitCode::from(code));
        }
    }
}
