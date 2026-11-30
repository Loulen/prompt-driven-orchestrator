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

use pdo_workspace::adapters::{fs, git};
use pdo_session::application::{
    launch,
};
use pdo_workspace as w;
use pdo_session::{application::reap};
const GIT: &str = "git";
fn hidden() { let _ = Cmd::new(GIT); let _: Command; }
// An allowed and a forbidden adapter on one line: the forbidden one counts.
fn both() { pdo_sandbox::adapters::env::x(); pdo_sandbox::adapters::staging::y(); }
