//! A decision side that reaches the mechanics itself.

use pdo_workspace::adapters::git::worktrees::create_worktree;
fn probe(tmux: &dyn Tmux) {}

fn diff(repo: &std::path::Path) {
    let _ = std::process::Command::new("git").arg("diff").current_dir(repo).output();
}

// pdo_session::application::launch in a comment is fine.
fn launch() {
    pdo_session::application::launch::spawn();
}

fn uid() -> u32 { pdo_sandbox::adapters::host::host_uid() }
