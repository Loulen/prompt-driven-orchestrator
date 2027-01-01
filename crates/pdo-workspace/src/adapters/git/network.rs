//! A `git` that reaches a remote: the environment it runs with, and its end.
//! git hands the connection to helpers (`git remote-http`, `index-pack`) that
//! outlive it when it is killed, for as long as a silent host holds the
//! connection: given up, it goes with everything it started.

use std::collections::BTreeMap;
use std::process::{ExitStatus, Output, Stdio};

use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStderr, Command};

use super::process_tree;

/// `ssh` in batch mode: the operator's own `GIT_SSH_COMMAND` (a jump host, an
/// identity file) with the batch flag added, else plain `ssh` with it.
fn batch_ssh_command() -> String {
    match std::env::var("GIT_SSH_COMMAND") {
        Ok(existing) if !existing.trim().is_empty() => format!("{existing} -oBatchMode=yes"),
        _ => "ssh -oBatchMode=yes".to_string(),
    }
}

/// `git <args>` reaching a remote, `env` added to its environment under the
/// core's own variables (`CORE_GIT_VARIABLES`), which come last so nothing
/// overwrites them: no prompt (`GIT_TERMINAL_PROMPT=0`, an askpass that
/// answers nothing, a batch-mode ssh keeping the operator's
/// `GIT_SSH_COMMAND`) and git's messages in English, which the core reads.
/// No stdin, no stdout, stderr piped. Started by [`NetworkGit::start`].
pub(super) fn network_git(args: &[&str], env: &BTreeMap<String, String>) -> Command {
    let mut cmd = Command::new("git");
    cmd.args(args)
        .envs(env)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ASKPASS", "true")
        .env("SSH_ASKPASS_REQUIRE", "never")
        .env("GIT_SSH_COMMAND", batch_ssh_command())
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd
}

/// A [`network_git`] that runs. Dropped before its end (a cancel, a bound, a
/// caller that leaves), it is killed with everything it started; ended by
/// itself, it leaves what it meant to leave (a credential cache's daemon).
///
/// It stays in the daemon's process group: Ctrl+C on a daemon in a terminal
/// ends the daemon at once, and its gits by that same signal.
pub(super) struct NetworkGit(Child);

impl NetworkGit {
    pub(super) fn start(cmd: &mut Command) -> std::io::Result<Self> {
        cmd.spawn().map(Self)
    }

    /// Its stderr, once.
    pub(super) fn stderr(&mut self) -> ChildStderr {
        self.0.stderr.take().expect("stderr is piped")
    }

    /// Until it ends.
    pub(super) async fn wait(&mut self) -> std::io::Result<ExitStatus> {
        self.0.wait().await
    }

    /// Until it ends, with all it said on stderr.
    pub(super) async fn output(mut self) -> std::io::Result<Output> {
        let (mut pipe, mut stderr) = (self.stderr(), Vec::new());
        let (read, status) = tokio::join!(pipe.read_to_end(&mut stderr), self.wait());
        read?;
        Ok(Output {
            status: status?,
            stdout: Vec::new(),
            stderr,
        })
    }

    /// End it now, with everything it started.
    pub(super) async fn kill(mut self) {
        self.kill_tree();
        let _ = self.wait().await;
    }

    fn kill_tree(&self) {
        // No id once waited for: its number may name another process.
        if let Some(pid) = self.0.id().and_then(|pid| i32::try_from(pid).ok()) {
            process_tree::kill(pid);
        }
    }
}

impl Drop for NetworkGit {
    fn drop(&mut self) {
        self.kill_tree();
    }
}
