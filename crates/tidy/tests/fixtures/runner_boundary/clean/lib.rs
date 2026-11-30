//! A decision side that speaks through the runner contract.

use pdo_runner::application::Runner;

fn probe(runner: &dyn Runner, session: &str) -> bool {
    // A message naming "Tmux" or Command::new("git") in a string is fine.
    let _ = "Command::new(\"git\")";
    runner.session_alive(session)
}

pub struct TmuxManagerSessions;

#[cfg(test)]
mod tests {
    use pdo_workspace::adapters::git::worktrees::create_worktree;

    #[test]
    fn git_in_a_test_is_fine() {
        let _ = std::process::Command::new("git").arg("init").output();
    }
}

fn after_the_tests() {}

fn default_mode() { pdo_sandbox::adapters::env::default_sandbox_with(None); }

fn ledger() -> pdo_session::application::session_ledger::SessionLedger { todo!() }
