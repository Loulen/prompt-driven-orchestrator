//! What a Run's container is asked, from inside it, before a node is handed to
//! it: does the mounted `pdo` start, does the daemon answer. A node reports back
//! through both, so either failing would leave it running for ever.

use anyhow::{Context, Result};

use super::image::docker;
use super::ports::{DockerCli, DockerOutput};
use crate::domain::container::pdo_start::{pdo_cannot_start_reason, MOUNTED_PDO};
use crate::domain::container::reach::{
    daemon_unreachable_reason, reach_daemon_script, REACH_TIMEOUT_SECS,
};
use crate::domain::container::{container_name, is_absent_stderr};
use crate::domain::image::DOCKER_NOT_FOUND_MSG;

/// Run `argv` in the Run's container as its nodes' user. `Ok` ⇒ the container
/// answered, its exit code being the verdict. `Err` ⇒ it could not answer
/// `probe` (no docker, a container gone or stopped), which says nothing of what
/// was asked.
fn exec_probe(
    cli: &dyn DockerCli,
    run_id: &str,
    uid: u32,
    gid: u32,
    probe: &str,
    argv: &[&str],
) -> Result<DockerOutput> {
    let name = container_name(run_id);
    let user = format!("{uid}:{gid}");
    let mut args = vec!["exec", "--user", &user, &name];
    args.extend(argv);
    let output = match docker(cli, &args) {
        Ok(output) => output,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(anyhow::Error::new(e)).context(DOCKER_NOT_FOUND_MSG);
        }
        Err(e) => {
            return Err(e).with_context(|| format!("failed to run `docker exec` for the {probe}"));
        }
    };
    let stderr = output.stderr.trim();
    if !output.success && (is_absent_stderr(stderr) || stderr.contains("is not running")) {
        anyhow::bail!(
            "sandbox container `{name}` cannot answer the {probe}: `docker exec` exited with {}: {stderr}",
            output.status
        );
    }
    Ok(output)
}

/// Whether the `pdo` PDO mounted in the Run's container starts there:
/// `pdo --version`, by its absolute path and without a shell, since the question
/// is about that file and not about the image's `PATH` or login profile. `Err`
/// names the cause and its remedy ([`pdo_cannot_start_reason`]).
pub fn pdo_starts_in_container(
    cli: &dyn DockerCli,
    run_id: &str,
    uid: u32,
    gid: u32,
) -> Result<()> {
    let argv = [MOUNTED_PDO, "--version"];
    let output = exec_probe(cli, run_id, uid, gid, "`pdo` probe", &argv)?;
    if output.success {
        return Ok(());
    }
    anyhow::bail!(pdo_cannot_start_reason(&output.status, &output.stderr))
}

/// Whether the Run's container reaches the daemon at its container-side URL
/// (`http://host.docker.internal:<port>`), asked from inside the container
/// ([`reach_daemon_script`]). `Ok` ⇒ the nodes can report back. `Err` names the
/// cause: the daemon's address unreachable — a daemon bound to `127.0.0.1` on a
/// Linux engine, a firewall on the bridge — with the remedy
/// ([`daemon_unreachable_reason`]), or a container that could not run the
/// probe at all, which is not the same fault.
pub fn daemon_reachable_from_container(
    cli: &dyn DockerCli,
    run_id: &str,
    uid: u32,
    gid: u32,
    port: u16,
) -> Result<()> {
    let script = reach_daemon_script(port);
    let argv = ["bash", "-lc", &script];
    let output = exec_probe(cli, run_id, uid, gid, "daemon reachability probe", &argv)?;
    if output.success {
        return Ok(());
    }
    let stderr = output.stderr.trim();
    let detail = if output.status.ends_with(": 124") {
        format!("no answer within {REACH_TIMEOUT_SECS} s")
    } else if let Some(last) = stderr.lines().last().filter(|l| !l.trim().is_empty()) {
        last.trim().to_string()
    } else {
        output.status.clone()
    };
    anyhow::bail!(daemon_unreachable_reason(port, &detail))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::ScriptedDocker;

    const WEAK_WARNING: &str = "/usr/local/bin/pdo: /lib/x86_64-linux-gnu/libc.so.6: \
         weak version `GLIBC_2.39' not found (required by /usr/local/bin/pdo)\n";

    fn pdo_starts(docker: &ScriptedDocker) -> Result<()> {
        pdo_starts_in_container(docker, "r1", 1000, 1000)
    }

    fn daemon_reachable(docker: &ScriptedDocker) -> Result<()> {
        daemon_reachable_from_container(docker, "r1", 1000, 1000, 6172)
    }

    fn message(verdict: Result<()>) -> String {
        format!("{:#}", verdict.unwrap_err())
    }

    // -- the mounted `pdo` -------------------------------------------------------

    #[test]
    fn a_pdo_that_starts_passes_asked_by_its_absolute_path_without_a_shell() {
        let docker = ScriptedDocker::happy();
        pdo_starts(&docker).unwrap();
        assert_eq!(
            docker.calls(),
            vec![vec![
                "exec",
                "--user",
                "1000:1000",
                "pdo-sbx-r1",
                "/usr/local/bin/pdo",
                "--version",
            ]]
        );
    }

    /// `ubuntu:22.04`: the loader warns `not found`, and `pdo` runs.
    #[test]
    fn a_warning_of_the_loader_on_a_pdo_that_starts_is_no_failure() {
        let docker = ScriptedDocker::answering(|_| {
            Ok(DockerOutput {
                stderr: WEAK_WARNING.into(),
                ..ScriptedDocker::ok("pdo 2.148.2\n")?
            })
        });
        pdo_starts(&docker).unwrap();
    }

    #[test]
    fn a_pdo_the_loader_refuses_fails_with_the_cause_and_the_remedies() {
        let docker = ScriptedDocker::answering(|_| {
            ScriptedDocker::fail(
                1,
                &format!("pdo: libc.so.6: version `GLIBC_2.34' not found (required by pdo)\n{WEAK_WARNING}"),
            )
        });
        let msg = message(pdo_starts(&docker));
        assert!(msg.contains("cannot run in the sandbox image"), "{msg}");
        assert!(msg.contains("GLIBC_2.34"), "{msg}");
        assert!(msg.contains("a published version of `pdo`"), "{msg}");
        assert!(msg.contains("an image as recent as this machine"), "{msg}");
    }

    /// A container that cannot run the probe says nothing of its glibc.
    #[test]
    fn a_container_gone_or_stopped_is_not_a_pdo_that_cannot_start() {
        for stderr in [
            "Error response from daemon: No such container: pdo-sbx-r1",
            "Error response from daemon: container 4f1c is not running",
        ] {
            let docker = ScriptedDocker::answering(move |_| ScriptedDocker::fail(1, stderr));
            let msg = message(pdo_starts(&docker));
            assert!(msg.contains("cannot answer the `pdo` probe"), "{msg}");
            assert!(msg.contains(stderr), "{msg}");
            assert!(!msg.contains("glibc"), "{msg}");
        }
    }

    #[test]
    fn a_missing_docker_is_named_as_such() {
        let msg = message(pdo_starts(&ScriptedDocker::absent()));
        assert!(msg.contains(DOCKER_NOT_FOUND_MSG), "{msg}");
        assert!(!msg.contains("glibc"), "{msg}");
    }

    // -- the daemon --------------------------------------------------------------

    #[test]
    fn a_container_that_reaches_the_daemon_passes_the_probe() {
        let docker = ScriptedDocker::happy();
        daemon_reachable(&docker).unwrap();
        assert_eq!(
            docker.calls(),
            vec![vec![
                "exec",
                "--user",
                "1000:1000",
                "pdo-sbx-r1",
                "bash",
                "-lc",
                &reach_daemon_script(6172),
            ]]
        );
    }

    /// A daemon bound to 127.0.0.1 refuses the container's calls: the probe says
    /// so, naming the URL the nodes would use and the remedy.
    #[test]
    fn a_refused_connection_fails_naming_the_daemon_address() {
        let docker = ScriptedDocker::answering(|_| {
            ScriptedDocker::fail(
                1,
                "bash: connect: Connection refused\nbash: line 1: /dev/tcp/host.docker.internal/6172: Connection refused",
            )
        });
        let msg = message(daemon_reachable(&docker));
        assert!(
            msg.contains("cannot reach the PDO daemon at http://host.docker.internal:6172"),
            "{msg}"
        );
        assert!(msg.contains("Connection refused"), "{msg}");
        assert!(msg.contains("PDO_BIND"), "{msg}");
    }

    #[test]
    fn a_silent_timeout_is_said_as_such() {
        let docker = ScriptedDocker::answering(|_| ScriptedDocker::fail(124, ""));
        let msg = message(daemon_reachable(&docker));
        assert!(msg.contains("no answer within 5 s"), "{msg}");
    }

    /// A container that cannot run the probe is not an unreachable daemon.
    #[test]
    fn a_container_that_cannot_answer_the_daemon_probe_is_said_as_such() {
        let docker = ScriptedDocker::answering(|_| {
            ScriptedDocker::fail(1, "Error: No such container: pdo-sbx-r1")
        });
        let msg = message(daemon_reachable(&docker));
        assert!(
            msg.contains("cannot answer the daemon reachability probe"),
            "{msg}"
        );
        assert!(!msg.contains("PDO_BIND"), "{msg}");
    }
}
