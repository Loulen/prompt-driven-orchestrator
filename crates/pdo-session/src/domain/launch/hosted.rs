//! The script a Run de session runs (ADR-0092): none of a Run's identity,
//! only `PDO_SESSION_ID`, `PDO_DAEMON_URL` and `PDO_LIVE_DIR`, then the
//! extensions' variables, then the agent, in its Run's container when the Run
//! is sandboxed.

use std::path::Path;

use super::quote::{sh_quote_arg, sh_single_quote};
use super::tails::{build_agent_tail, build_resume_tail};
use super::wrap::{extension_exports, host_daemon_url, wrap_tail_in_docker_exec};
use super::{SandboxWrap, ATTEMPT_ENV};

/// What takes a Run's identity off a session: even one the daemon inherited
/// (a daemon started from a Node's session) or the Run's container carries,
/// so `pdo complete` never reaches a Node.
const NO_RUN: &str = "unset PDO_RUN_ID PDO_NODE_ID PDO_NODE_ITER && ";

/// What the session of a Run de session runs, everything resolved.
pub struct HostedScript<'a> {
    /// The session's name, its `PDO_SESSION_ID`.
    pub session: &'a str,
    pub daemon_port: u16,
    /// The session `PATH`; empty when unknown (none is exported).
    pub session_path: &'a str,
    /// Its `PDO_LIVE_DIR`.
    pub live_dir: &'a Path,
    pub harness: &'a pdo_harness::registry::HarnessDescriptor,
    /// The file the agent reads first: the extensions' text, then the
    /// initial prompt; back in its conversation, why it moved and the answer
    /// kept for it. `None` when there is nothing to read.
    pub primer: Option<&'a Path>,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    /// The conversation: pinned at its start for a harness that pins one, or
    /// the one it goes back into (`resume`).
    pub conversation: Option<&'a str>,
    /// Back into `conversation`, by its identity.
    pub resume: bool,
    /// The file of the harness's hooks around its question tool.
    pub settings: Option<&'a Path>,
    pub sandbox: Option<&'a SandboxWrap<'a>>,
    /// Its Tentative ([`ATTEMPT_ENV`]).
    pub attempt: Option<u32>,
    /// Replaces the agent (the per-daemon test seam).
    pub cmd_override: Option<&'a str>,
    /// The extensions' variables, never over one of the core's.
    pub extension_env: &'a [(String, String)],
}

impl HostedScript<'_> {
    /// The bash script: the session `PATH`, no identity of a Run,
    /// `PDO_SESSION_ID`, `PDO_DAEMON_URL`, `PDO_LIVE_DIR`, the harness's
    /// variables, the extensions', then the agent. Sandboxed, the agent runs
    /// in the container, where the variables cross by name (`-e K`).
    pub fn build(&self) -> String {
        let mut core_env = vec![
            ("PDO_SESSION_ID".to_string(), self.session.to_string()),
            (
                "PDO_LIVE_DIR".to_string(),
                self.live_dir.to_string_lossy().into_owned(),
            ),
        ];
        if let Some(attempt) = self.attempt {
            core_env.push((ATTEMPT_ENV.to_string(), attempt.to_string()));
        }
        let harness_env = &self.harness.env;
        let set_env = self.sandbox.map(|wrap| wrap.set_env).unwrap_or_default();
        let forwarded: Vec<(String, String)> = core_env
            .iter()
            .chain(set_env)
            .cloned()
            .chain(extension_exports(
                self.extension_env,
                &[harness_env, &core_env, set_env],
            ))
            .collect();
        let agent = self.agent();
        let tail = match self.sandbox {
            // The container is created with its Run's identity.
            Some(wrap) => wrap_tail_in_docker_exec(wrap, &forwarded, &format!("{NO_RUN}{agent}")),
            None => agent,
        };
        let path_export = if self.session_path.is_empty() {
            String::new()
        } else {
            format!("export PATH={} && ", sh_single_quote(self.session_path))
        };
        let harness_exports: String = harness_env
            .iter()
            .map(|(k, v)| format!("export {k}={} && ", sh_quote_arg(v)))
            .collect();
        let exports: String = forwarded
            .iter()
            .map(|(k, v)| format!("export {k}={} && ", sh_single_quote(v)))
            .collect();
        format!(
            "{path_export}{NO_RUN}export PDO_DAEMON_URL={daemon_url_q} && \
             {harness_exports}{exports}{tail}",
            daemon_url_q = sh_single_quote(&host_daemon_url(self.daemon_port)),
        )
    }

    fn agent(&self) -> String {
        match (self.cmd_override, self.conversation) {
            (Some(cmd), _) => cmd.to_string(),
            (None, Some(conversation)) if self.resume => build_resume_tail(
                self.harness,
                self.primer,
                self.model,
                self.effort,
                self.settings,
                conversation,
            ),
            (None, conversation) => build_agent_tail(
                self.harness,
                self.primer,
                self.model,
                self.effort,
                self.settings,
                conversation,
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ContainerExec;
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn script(harness: &pdo_harness::registry::HarnessDescriptor) -> HostedScript<'_> {
        HostedScript {
            session: "pdo-20260506-143000-a3f1b2c-__session__-iter-1",
            daemon_port: 6172,
            session_path: "",
            live_dir: Path::new("/state/live"),
            harness,
            primer: None,
            model: None,
            effort: None,
            conversation: None,
            resume: false,
            settings: None,
            sandbox: None,
            attempt: None,
            cmd_override: None,
            extension_env: &[],
        }
    }

    #[test]
    fn an_agent_carries_its_session_and_the_daemon_never_a_run() {
        let claude = pdo_harness::registry::claude();
        let extensions = env(&[("FIXTURE_HELLO", "monde"), ("PDO_SESSION_ID", "stolen")]);
        let script = HostedScript {
            session_path: "/usr/bin:/bin",
            primer: Some(Path::new("/state/primer.md")),
            model: Some("opus"),
            conversation: Some("uuid-1"),
            settings: Some(Path::new("/state/hooks.settings.json")),
            attempt: Some(3),
            extension_env: &extensions,
            ..script(&claude)
        }
        .build();
        for expected in [
            "export PDO_SESSION_ID='pdo-20260506-143000-a3f1b2c-__session__-iter-1'",
            "http://localhost:6172",
            "unset PDO_RUN_ID PDO_NODE_ID PDO_NODE_ITER",
            "FIXTURE_HELLO",
            "/state/primer.md",
            "export PDO_LIVE_DIR='/state/live'",
            "export PDO_ATTEMPT='3'",
            "--model",
            "--settings '/state/hooks.settings.json'",
            "uuid-1",
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
        ] {
            assert!(script.contains(expected), "{expected}: {script}");
        }
        assert!(!script.contains("export PDO_RUN_ID"), "{script}");
        assert!(!script.contains("export PDO_NODE_ID"), "{script}");
        assert!(
            !script.contains("stolen"),
            "the core's variable wins: {script}"
        );
    }

    #[test]
    fn an_agent_without_anything_to_read_gets_no_prompt() {
        let claude = pdo_harness::registry::claude();
        let script = script(&claude).build();
        assert!(!script.contains("cat "), "{script}");
        assert!(!script.contains("export PATH"), "{script}");
        assert!(!script.contains("--settings"), "{script}");
        assert!(!script.contains("PDO_ATTEMPT"), "{script}");
    }

    #[test]
    fn a_resumed_agent_re_enters_its_conversation_by_identity_with_its_hooks() {
        let claude = pdo_harness::registry::claude();
        let extensions = env(&[("PDO_LIVE_DIR", "/elsewhere")]);
        let script = HostedScript {
            model: Some("opus"),
            effort: Some("high"),
            conversation: Some("uuid-1"),
            resume: true,
            settings: Some(Path::new("/state/hooks.settings.json")),
            extension_env: &extensions,
            ..script(&claude)
        }
        .build();
        for expected in ["--resume", "uuid-1", "--model", "--effort", "--settings"] {
            assert!(script.contains(expected), "{expected}: {script}");
        }
        assert!(!script.contains("--continue"), "{script}");
        assert!(!script.contains("--session-id"), "{script}");
        assert!(
            !script.contains("/elsewhere"),
            "the core's live folder wins: {script}"
        );
    }

    #[test]
    fn an_agent_back_in_its_conversation_reads_the_message_that_brings_it_back() {
        let claude = pdo_harness::registry::claude();
        let script = HostedScript {
            conversation: Some("uuid-1"),
            resume: true,
            primer: Some(Path::new("/state/back.resume.md")),
            ..script(&claude)
        }
        .build();
        assert!(script.contains("--resume 'uuid-1'"), "{script}");
        assert!(script.contains("cat '/state/back.resume.md'"), "{script}");
    }

    struct Exec;

    impl ContainerExec for Exec {
        fn exec_argv(&self, names: &[String]) -> Vec<String> {
            let mut argv = vec!["docker".to_string(), "exec".to_string()];
            for name in names {
                argv.extend(["-e".to_string(), name.clone()]);
            }
            argv.push("pdo-sbx-r".to_string());
            argv
        }
    }

    #[test]
    fn a_sandboxed_agent_runs_in_the_container_without_its_run_s_identity() {
        let claude = pdo_harness::registry::claude();
        let extensions = env(&[("FIXTURE_TOKEN", "t0k")]);
        let set_env = env(&[("SET", "1")]);
        let wrap = SandboxWrap {
            exec: &Exec,
            set_env: &set_env,
        };
        let script = HostedScript {
            sandbox: Some(&wrap),
            extension_env: &extensions,
            ..script(&claude)
        }
        .build();
        for expected in [
            "-e PDO_SESSION_ID -e PDO_LIVE_DIR -e SET -e FIXTURE_TOKEN pdo-sbx-r bash -lc",
            "'unset PDO_RUN_ID PDO_NODE_ID PDO_NODE_ITER && exec claude",
            "export FIXTURE_TOKEN='t0k'",
        ] {
            assert!(script.contains(expected), "{expected}: {script}");
        }
        // The container reaches the daemon by the URL it was created with.
        assert!(!script.contains("-e PDO_DAEMON_URL"), "{script}");
    }

    #[test]
    fn the_agent_is_replaced_by_the_test_seam() {
        let claude = pdo_harness::registry::claude();
        let script = HostedScript {
            cmd_override: Some("exec sleep 600"),
            ..script(&claude)
        }
        .build();
        assert!(script.contains("exec sleep 600"), "{script}");
        assert!(!script.contains("claude"), "{script}");
    }
}
