//! Launching a session: write what it reads (prompt, turn-end hook, primer),
//! build its script, and create it through the [`Tmux`] port.

use std::path::{Path, PathBuf};

use anyhow::Result;
use pdo_harness::probes::TurnEndArming;
use tracing::info;

use crate::application::ports::Tmux;
use crate::domain::launch::LIBASSIST_HOOK_SETTINGS_JSON;
use crate::domain::launch::{
    build_resume_script_with, build_tmux_script, build_tmux_script_with, SandboxWrap, SessionTail,
};

mod session_env;
use crate::domain::libassist::LIBASSIST_ENV_ID;
use session_env::{new_attempt_session, node_env};

/// The `.pdo/.gitignore` a launch leaves in a working directory whose `.pdo/`
/// has none: the files PDO writes there for a NodeRun (its prompts, settings,
/// artifacts, and this file) stay out of the agent's own `git add -A` in a
/// repository that does not ignore `.pdo/`. Every other `.pdo/` path the
/// repository versions (its pipelines) stays as it is. The two folders are
/// `SESSION_PROMPTS_RELATIVE` and `RUN_ARTIFACTS_RELATIVE` of
/// `pdo_workspace::domain::worktree_layout`, which the delivery excludes too.
const PDO_DIR_GITIGNORE: &str = "# Written by PDO: its per-run files never go in a commit.\n\
/.gitignore\n\
/prompts/\n\
/artifacts/\n";

/// `.pdo/prompts` of `working_dir`, created, with the `.pdo/.gitignore` that
/// keeps PDO's files out of the agent's commits unless `.pdo/` has its own.
fn prompt_dir(working_dir: &Path) -> Result<PathBuf> {
    let pdo = working_dir.join(".pdo");
    let prompts = pdo.join("prompts");
    std::fs::create_dir_all(&prompts)?;
    let ignore = pdo.join(".gitignore");
    if std::fs::symlink_metadata(&ignore).is_err() {
        std::fs::write(&ignore, PDO_DIR_GITIGNORE)?;
    }
    Ok(prompts)
}

/// Spawn a detached tmux session for a NodeRun.
///
/// `tmux_cmd_override` (per-daemon config)
/// replaces the `claude …` tail when `Some` — how tests run a harmless command
/// instead of launching real claude.
// The session identity (name + run/node/iter), working dir, daemon port, and
// command override are all irreducible inputs to a spawn; bundling them into a
// struct would only move the argument list, not shorten it.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    tmux: &dyn Tmux,
    session_name: &str,
    prompt: &str,
    working_dir: &Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    daemon_port: u16,
    tmux_cmd_override: Option<&str>,
    tail: SessionTail<'_>,
    sandbox: Option<&SandboxWrap<'_>>,
    turn_end: TurnEndArming,
    extension_env: &[(String, String)],
    attempt: Option<u32>,
) -> Result<()> {
    let prompt_dir = prompt_dir(working_dir)?;
    let prompt_path = prompt_dir.join(crate::domain::names::prompt_file_name(node_id, iter));
    std::fs::write(&prompt_path, prompt)?;

    // #433 / ADR-0043: when turn-end auto-completion is enabled, drop a settings
    // file beside the prompt and reference it via `claude --settings`, so a `Stop`
    // hook runs `pdo complete --auto` at every turn end. Same lifecycle as the
    // prompt (under `.pdo/prompts`, which the delivery never commits; resolves
    // identically host and container).
    // Callers pass `false` for `script`/manager sessions; the tail
    // selector in `build_tmux_script` is the belt-and-suspenders guard.
    //
    // #613/ADR-0051 (correctif 8): write the claude-format settings file ONLY for a
    // harness that actually has a `{settings}` hole to fill. A node on a harness
    // with none (`opencode`) would never reference the file — writing it beside the
    // prompt was the one place "absence is supplied, not said" leaked. Now the
    // absence is honoured: no hole, no file.
    //
    // #705/#707: the hole is not enough on its own — WHAT goes in it is the
    // harness's. `pi` carries a `{settings}` hole too, but fills it with
    // `-e <extension>`: handed the claude-format hook JSON it would load a JSON file
    // as an extension and refuse to start. So the file written is the one the
    // harness's declared end-of-turn substrate takes
    // (`pdo_harness::probes::turn_end_injection`): the `Stop`-hook JSON for `claude` (and
    // any data-declared harness), the `agent_settled` extension for `pi`, nothing for
    // a harness without a substrate. One switch (`turn_end.autocomplete`, i.e.
    // `autocomplete_turn_end`) governs all of them; CORE-497: an interactive `pi`
    // node gets its extension without it, to declare its turn end's wait.
    //
    // CORE-349: the native question tool's hooks ride the same claude file, on
    // every node of a harness that declares the tool, whatever the setting
    // (`pdo_harness::probes::session_settings`). Nothing to write ⇒ no file, and
    // the token (`--settings` / `-e`) drops at render.
    let settings_path = match &tail {
        SessionTail::Agent { harness, .. } if harness.has_settings_hole() => {
            write_session_settings(&prompt_dir, node_id, iter, &harness.name, turn_end)?
        }
        _ => None,
    };

    // #661/ADR-0055: resolve the session PATH at the impure spawn edge (cached
    // `OnceLock`, so this is a cheap clone after the first probe) and thread it into
    // the pure builder — the goldens stay hermetic, the live session inherits the
    // very PATH the preflight resolved the harness on.
    let session_path = tmux.session_path();
    let node_env = node_env(
        tmux,
        &session_path,
        sandbox.is_some(),
        extension_env,
        attempt,
    );
    let script = build_tmux_script_with(
        run_id,
        node_id,
        iter,
        daemon_port,
        &session_path,
        &prompt_path,
        tmux_cmd_override,
        tail,
        sandbox,
        settings_path.as_deref(),
        &node_env,
    );
    new_attempt_session(tmux, session_name, working_dir, &script, None, attempt)?;

    info!("Spawned tmux session: {session_name}");
    Ok(())
}

/// Write the `{settings}` file `harness` takes for `(node, iter)` beside its
/// prompt, and return its path; `None` when there is nothing to write.
fn write_session_settings(
    prompt_dir: &Path,
    node_id: &str,
    iter: i64,
    harness: &str,
    turn_end: TurnEndArming,
) -> Result<Option<std::path::PathBuf>> {
    let Some(settings) = pdo_harness::probes::session_settings(harness, turn_end) else {
        return Ok(None);
    };
    let p = prompt_dir.join(format!("{node_id}-iter-{iter}{}", settings.suffix));
    std::fs::write(&p, settings.body)?;
    Ok(Some(p))
}

/// Spawn a detached tmux session running an interactive `bash -i` (#316 / ADR-0021).
///
/// Mirror of [`spawn`] minus the prompt file: an ad-hoc shell has no prompt, no
/// node, and no I/O catalogue. The session is env-wrapped (`__shell__`, iter 0)
/// so a user-typed `claude` inherits `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`,
/// and it **ignores** `tmux_cmd_override` (see [`SessionTail::Shell`]).
pub fn spawn_shell(
    tmux: &dyn Tmux,
    session_name: &str,
    working_dir: &Path,
    run_id: &str,
    daemon_port: u16,
    sandbox: Option<&SandboxWrap<'_>>,
) -> Result<()> {
    // prompt_path is unused for `SessionTail::Shell` (bash has no prompt);
    // pass the working_dir as a harmless placeholder.
    // #661/ADR-0055: a run shell exists to hand-type `claude`/`git`/`pdo`
    // (CONTEXT.md §*Shell de run*), so it needs the interactive PATH just as much
    // as an agent node — otherwise a typed `claude` hits the same `command not
    // found` the service PATH produces.
    let session_path = tmux.session_path();
    let script = build_tmux_script(
        run_id,
        "__shell__",
        0,
        daemon_port,
        &session_path,
        working_dir,
        None,
        SessionTail::Shell,
        sandbox,
        // An ad-hoc shell runs `bash -i`, never `claude` — no `Stop` hook (#433).
        None,
    );
    tmux.new_session(session_name, working_dir, &script, Some("shell"))?;

    info!("Spawned run shell tmux session: {session_name}");
    Ok(())
}

/// Spawn a detached tmux session running the library pipeline authoring assistant
/// (#302 / ADR-0048, reshaped by #594 / ADR-0051) — a `claude` REPL whose cwd is
/// the repo's pipelines directory.
///
/// Mirror of [`spawn`]'s agent launch, but owning no Run. `claude` does **not**
/// exit on EOF (unlike `bash -i`), so the session survives a PTY-bridge/tab close
/// — which is why it needs the sweep as a backstop (`decide_one`'s `LibAssist`
/// arm) on top of the explicit `DELETE`.
///
/// One session serves every template; the open one arrives per message via the
/// `UserPromptSubmit` hook this function arms ([`LIBASSIST_HOOK_SETTINGS_JSON`],
/// written as a sibling `settings.json` of `prompt_path`). The primer is written
/// to `prompt_path`, kept **out** of `working_dir` so the user-facing pipelines
/// directory stays clean. Never sandboxed: authoring is design-time work on the
/// host. `extension_env` is what the extensions add to its launch (CORE-61):
/// exported like a Node's, never over a variable the core sets.
// Every argument is an irreducible input to the spawn (identity, working context,
// primer path, launch selector); a struct would only move the list — same
// rationale as `spawn` / `spawn_shell` / `build_tmux_script`.
#[allow(clippy::too_many_arguments)]
pub fn spawn_libassist(
    tmux: &dyn Tmux,
    session_name: &str,
    prompt: &str,
    working_dir: &Path,
    prompt_path: &Path,
    daemon_port: u16,
    harness: &pdo_harness::registry::HarnessDescriptor,
    tmux_cmd_override: Option<&str>,
    extension_env: &[(String, String)],
) -> Result<()> {
    if let Some(parent) = prompt_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(prompt_path, prompt)?;

    // The per-message focus hook, beside the primer and with the same lifecycle.
    // Not the `Stop` hook of #433: the assistant never calls `pdo complete`.
    //
    // #705: written only for a harness whose `{settings}` hole takes the claude-format
    // file. `pi` has the hole but fills it with `-e <extension>`; this JSON would be
    // loaded as an extension and break the launch. `None` ⇒ the `{settings}` token
    // drops at render and the primer's fetch-the-focus instruction is the mechanism
    // (the caller has already said so once, ADR-0051 §3).
    let settings_path = pdo_harness::probes::settings_hole_takes_claude_file(&harness.name)
        .then(|| prompt_path.with_file_name("settings.json"));
    if let Some(p) = &settings_path {
        std::fs::write(p, LIBASSIST_HOOK_SETTINGS_JSON)?;
    }

    // #661/ADR-0055: the assistant is a `claude` REPL, so it needs the same
    // interactive PATH the preflight resolves the binary on.
    let session_path = tmux.session_path();
    let script = build_tmux_script_with(
        LIBASSIST_ENV_ID,
        LIBASSIST_ENV_ID,
        0,
        daemon_port,
        &session_path,
        prompt_path,
        tmux_cmd_override,
        SessionTail::Agent {
            harness,
            model: None,
            effort: None,
            session_id: None,
        },
        None, // never sandboxed
        settings_path.as_deref(),
        extension_env,
    );
    tmux.new_session(session_name, working_dir, &script, Some("libassist"))?;

    info!("Spawned library assistant tmux session: {session_name}");
    Ok(())
}

/// Resume a dead session in the original working_dir.
///
/// `effort` is the level the node was **launched** with, read back from its
/// `NodeStarted` event (#424) — a resume restores the model but not the effort,
/// so the flag has to be re-posed. Deliberately not re-resolved from the current
/// YAML: ADR-0007 makes a live node's current iteration immutable to edits.
///
/// `session_id` is the node's pinned Claude Code session id (#473), also read back
/// from `NodeStarted`. When present the resume is `--resume <uuid>` (this node's
/// own transcript); when absent (a pre-#473 row) it degrades to a bare
/// `--continue`.
#[allow(clippy::too_many_arguments)]
pub fn resume(
    tmux: &dyn Tmux,
    session_name: &str,
    working_dir: &Path,
    run_id: &str,
    node_id: &str,
    iter: i64,
    daemon_port: u16,
    descriptor: &pdo_harness::registry::HarnessDescriptor,
    effort: Option<&str>,
    session_id: Option<&str>,
    tmux_cmd_override: Option<&str>,
    sandbox: Option<&SandboxWrap<'_>>,
    turn_end: TurnEndArming,
    extension_env: &[(String, String)],
    attempt: Option<u32>,
    first_message: Option<&str>,
) -> Result<()> {
    // A resume on a fresh clone (ADR-0133) gets its `.pdo/.gitignore` too,
    // whatever it writes beside the prompt.
    let prompts = prompt_dir(working_dir)?;
    // ADR-0133: what the resumed agent reads first (why it resumes on another
    // Runner), beside its prompt, read by the `{prompt}` hole of the resume.
    let first_message = match first_message.filter(|m| !m.trim().is_empty()) {
        Some(text) => {
            let path = prompts.join(format!("{node_id}-iter-{iter}.resume.md"));
            std::fs::write(&path, text)?;
            Some(path)
        }
        None => None,
    };
    // #433 / ADR-0043 (D7): a resumed session must re-carry the `Stop` hook.
    // Re-write the settings file (idempotent; same path `spawn` used) and
    // reference it. `create_dir_all` covers the rare case where the prompt dir was
    // pruned since spawn. `false` (setting off, or a `script` node) ⇒ no file, and
    // `build_resume_script` emits a byte-identical `--continue` tail.
    //
    // #613/ADR-0051 (correctif 8): as at spawn, only a harness with a `{settings}`
    // hole gets a file — a resumed `opencode` node writes none. #705/#707: and the
    // file is the one its substrate takes (`pdo_harness::probes::turn_end_injection`) —
    // a resumed `pi` node re-arms its `agent_settled` extension (ADR-0043 D7: the
    // primary substrate must survive a resume), never the claude JSON.
    // CORE-349: the question hooks are re-armed too, whatever the setting.
    let settings_path = if descriptor.has_settings_hole() {
        write_session_settings(&prompts, node_id, iter, &descriptor.name, turn_end)?
    } else {
        None
    };
    // #661/ADR-0055: a resumed session re-enters the same harness — thread the same
    // interactive PATH the preflight resolves on, so a resurrected node does not hit
    // the `command not found` a bare service PATH would produce.
    let session_path = tmux.session_path();
    let node_env = node_env(
        tmux,
        &session_path,
        sandbox.is_some(),
        extension_env,
        attempt,
    );
    let script = build_resume_script_with(
        run_id,
        node_id,
        iter,
        daemon_port,
        &session_path,
        descriptor,
        effort,
        session_id,
        tmux_cmd_override,
        sandbox,
        settings_path.as_deref(),
        &node_env,
        first_message.as_deref(),
    );
    new_attempt_session(
        tmux,
        session_name,
        working_dir,
        &script,
        Some("resume"),
        attempt,
    )?;

    info!("Resumed tmux session: {session_name}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::launch::ATTEMPT_ENV;
    use std::collections::HashSet;
    use std::sync::Mutex;

    use crate::domain::names::node_session_name;

    /// A tmux that records the sessions it is asked to create and runs nothing.
    /// Its sessions run on `path` (`/usr/bin:/bin` when unset) and inherit the
    /// variables of `inherited`, whatever the test process carries.
    #[derive(Default)]
    struct Recorder {
        created: Mutex<Vec<(String, String)>>,
        /// The environment each creation posed (`new-session -e`).
        posed: Mutex<Vec<Vec<(String, String)>>>,
        path: Option<String>,
        inherited: HashSet<String>,
    }

    impl Tmux for Recorder {
        fn socket(&self) -> &str {
            "pdo-test"
        }
        fn session_path(&self) -> String {
            self.path.clone().unwrap_or_else(|| "/usr/bin:/bin".into())
        }
        fn inherits_var(&self, name: &str) -> bool {
            self.inherited.contains(name)
        }
        fn new_session(
            &self,
            name: &str,
            _working_dir: &Path,
            script: &str,
            _what: Option<&str>,
        ) -> anyhow::Result<()> {
            self.created
                .lock()
                .unwrap()
                .push((name.to_string(), script.to_string()));
            Ok(())
        }
        fn new_session_with_env(
            &self,
            name: &str,
            working_dir: &Path,
            script: &str,
            what: Option<&str>,
            env: &[(&str, &str)],
        ) -> anyhow::Result<()> {
            self.posed.lock().unwrap().push(
                env.iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            );
            self.new_session(name, working_dir, script, what)
        }
        fn session_env(&self, _name: &str, _var: &str) -> Option<String> {
            None
        }
        fn kill(&self, _name: &str) {}
        fn session_exists(&self, _name: &str) -> bool {
            false
        }
        fn server_alive(&self) -> Option<bool> {
            None
        }
        fn list_pdo_sessions(&self) -> HashSet<String> {
            HashSet::new()
        }
        fn is_attached(&self, _name: &str) -> bool {
            false
        }
        fn capture(&self, _name: &str) -> Option<String> {
            None
        }
        fn send_keys(&self, _name: &str, _text: &str) {}
        fn paste(&self, _name: &str, _text: &str) {}
        fn paste_without_enter(&self, _name: &str, _text: &str) -> bool {
            false
        }
        fn press_enter(&self, _name: &str) -> bool {
            false
        }

        fn send_keystroke(&self, _name: &str, _key: &pdo_harness::probes::Keystroke) -> bool {
            true
        }
        fn attach_argv(&self, _name: &str, _ignore_size: bool) -> Vec<String> {
            Vec::new()
        }
        fn attach_command(&self, _name: &str) -> String {
            String::new()
        }
        fn set_client_ignore_size(&self, _client_pid: u32, _ignore_size: bool) -> bool {
            false
        }
    }

    /// A directory holding an executable `sccache` that does nothing.
    fn fake_sccache_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("sccache");
        std::fs::write(&bin, "#!/bin/sh\nexit 0\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        dir
    }

    /// The script a `script` node's session runs, its catalogue holding
    /// `PDO_OUTPUT_OUT`, on `tmux`.
    fn spawn_script(tmux: &Recorder, sandbox: Option<&SandboxWrap<'_>>) -> String {
        let wd = tempfile::tempdir().unwrap();
        let env = vec![("PDO_OUTPUT_OUT".to_string(), "/a/out.md".to_string())];
        spawn(
            tmux,
            &node_session_name("run-sc", "s", 1),
            "env > \"$PDO_OUTPUT_OUT\"",
            wd.path(),
            "run-sc",
            "s",
            1,
            6172,
            None,
            SessionTail::Script {
                timeout_secs: 60,
                env: &env,
            },
            sandbox,
            TurnEndArming::default(),
            &[],
            None,
        )
        .unwrap();
        let script = tmux.created.lock().unwrap()[0].1.clone();
        assert!(script.contains("export PDO_OUTPUT_OUT="), "{script}");
        script
    }

    /// Spawn a script node of Tentative `attempt`, with `extension_env`.
    fn spawn_attempt(
        tmux: &Recorder,
        attempt: Option<u32>,
        extension_env: &[(String, String)],
    ) -> String {
        let wd = tempfile::tempdir().unwrap();
        spawn(
            tmux,
            &node_session_name("run-at", "s", 2),
            "true",
            wd.path(),
            "run-at",
            "s",
            2,
            6172,
            None,
            SessionTail::Script {
                timeout_secs: 60,
                env: &[],
            },
            None,
            TurnEndArming {
                autocomplete: false,
                interactive: false,
            },
            extension_env,
            attempt,
        )
        .unwrap();
        tmux.created.lock().unwrap().last().unwrap().1.clone()
    }

    #[test]
    fn a_tentative_session_carries_its_attempt_from_its_creation_and_exports_it() {
        let tmux = Recorder::default();
        // An extension's variable of that name never replaces the core's.
        let extension = vec![(ATTEMPT_ENV.to_string(), "99".to_string())];

        let script = spawn_attempt(&tmux, Some(3), &extension);

        assert_eq!(
            tmux.posed.lock().unwrap().as_slice(),
            &[vec![(ATTEMPT_ENV.to_string(), "3".to_string())]],
            "posed by the creation itself"
        );
        assert!(script.contains("export PDO_ATTEMPT='3'"), "{script}");
        assert!(!script.contains("99"), "{script}");
    }

    #[test]
    fn a_session_of_no_tentative_carries_no_attempt() {
        let tmux = Recorder::default();
        let script = spawn_attempt(&tmux, None, &[]);
        assert!(tmux.posed.lock().unwrap().is_empty());
        assert!(!script.contains(ATTEMPT_ENV), "{script}");
    }

    #[test]
    fn a_node_session_wraps_rustc_with_sccache_found_on_its_path() {
        let bin = fake_sccache_dir();
        let tmux = Recorder {
            path: Some(format!("{}:/usr/bin:/bin", bin.path().display())),
            ..Recorder::default()
        };

        let script = spawn_script(&tmux, None);

        assert!(
            script.contains("export RUSTC_WRAPPER='sccache'"),
            "{script}"
        );
    }

    #[test]
    fn no_sccache_or_an_inherited_wrapper_exports_no_rustc_wrapper() {
        let without = Recorder {
            path: Some("/nonexistent-pdo-bin".into()),
            ..Recorder::default()
        };
        assert!(!spawn_script(&without, None).contains("RUSTC_WRAPPER"));

        // Inherited (even empty, the daemon's own choice): kept as it is.
        let bin = fake_sccache_dir();
        let inherited = Recorder {
            path: Some(bin.path().display().to_string()),
            inherited: HashSet::from(["RUSTC_WRAPPER".to_string()]),
            ..Recorder::default()
        };
        assert!(!spawn_script(&inherited, None).contains("RUSTC_WRAPPER"));
    }

    #[test]
    fn a_sandboxed_node_session_exports_no_rustc_wrapper() {
        struct Exec;
        impl crate::domain::launch::ContainerExec for Exec {
            fn exec_argv(&self, names: &[String]) -> Vec<String> {
                let mut argv = vec!["docker".to_string(), "exec".to_string()];
                for name in names {
                    argv.extend(["-e".to_string(), name.clone()]);
                }
                argv.push("pdo-sbx-run-sc".to_string());
                argv
            }
        }
        let bin = fake_sccache_dir();
        let tmux = Recorder {
            path: Some(bin.path().display().to_string()),
            ..Recorder::default()
        };
        let wrap = SandboxWrap {
            exec: &Exec,
            set_env: &[],
        };

        assert!(!spawn_script(&tmux, Some(&wrap)).contains("RUSTC_WRAPPER"));
    }

    #[test]
    fn spawn_writes_the_settings_file_for_a_harness_with_a_settings_hole() {
        // #613 (correctif 8) control: `claude` HAS a `{settings}` hole, so with the
        // setting on PDO writes the Stop-hook file beside the prompt, as always.
        assert!(
            spawn_and_check_settings_file(&pdo_harness::registry::claude()),
            "claude must still get its turn-end settings file"
        );
    }

    #[test]
    fn spawn_writes_the_pi_turn_end_extension_not_the_claude_json() {
        // #707: `pi` has a `{settings}` hole that takes an extension. With the
        // setting on, PDO writes `<node>-iter-<n>.turn-end.ts` (the `agent_settled`
        // extension) beside the prompt — and never the claude Stop-hook JSON, which
        // pi would try to load as an extension.
        assert_eq!(
            spawn_turn_end_files(&pdo_harness::registry::pi(), AUTOCOMPLETE),
            (false, true),
            "pi gets its extension and never the claude JSON"
        );
        // The control: claude gets its JSON and never pi's extension.
        assert_eq!(
            spawn_turn_end_files(&pdo_harness::registry::claude(), AUTOCOMPLETE),
            (true, false)
        );
    }

    #[test]
    fn spawn_writes_no_pi_extension_when_the_setting_is_off() {
        // #707 AC: unchecked ⇒ no file at all, so the `-e` token drops from the argv
        // (the `harness_argv` golden pins the argv side).
        assert_eq!(
            spawn_turn_end_files(&pdo_harness::registry::pi(), TurnEndArming::default()),
            (false, false),
            "setting off, not interactive ⇒ nothing written"
        );
    }

    #[test]
    fn spawn_writes_the_pi_extension_for_an_interactive_node_whatever_the_setting() {
        // CORE-497: an interactive pi node declares its turn end's wait, so its
        // extension is written with the setting off too — the wait-only one.
        for arming in [INTERACTIVE, BOTH] {
            assert_eq!(
                spawn_turn_end_files(&pdo_harness::registry::pi(), arming),
                (false, true),
                "{arming:?}"
            );
        }
        let wd = tempfile::tempdir().unwrap();
        spawn_in(wd.path(), &pdo_harness::registry::pi(), INTERACTIVE);
        assert_eq!(
            std::fs::read_to_string(wd.path().join(".pdo/prompts/n-iter-1.turn-end.ts")).unwrap(),
            pdo_harness::pi_session::TURN_END_WAIT_EXTENSION_TS
        );
    }

    #[test]
    fn a_resumed_interactive_pi_node_re_arms_its_wait_extension() {
        let wd = tempfile::tempdir().unwrap();
        let tmux = Recorder::default();
        resume(
            &tmux,
            &node_session_name("run-r", "n", 1),
            wd.path(),
            "run-r",
            "n",
            1,
            6172,
            &pdo_harness::registry::pi(),
            None,
            None,
            None,
            None,
            INTERACTIVE,
            &[],
            None,
            None,
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(wd.path().join(".pdo/prompts/n-iter-1.turn-end.ts")).unwrap(),
            pdo_harness::pi_session::TURN_END_WAIT_EXTENSION_TS
        );
        assert!(tmux.created.lock().unwrap()[0].1.contains(" -e "));
    }

    const AUTOCOMPLETE: TurnEndArming = TurnEndArming {
        autocomplete: true,
        interactive: false,
    };
    const INTERACTIVE: TurnEndArming = TurnEndArming {
        autocomplete: false,
        interactive: true,
    };
    const BOTH: TurnEndArming = TurnEndArming {
        autocomplete: true,
        interactive: true,
    };

    #[test]
    fn spawn_writes_no_settings_file_for_a_harness_without_a_settings_hole() {
        // #613 (correctif 8): `opencode` has NO `{settings}` hole, so even with
        // turn-end auto-completion enabled PDO writes it no claude-format settings
        // file — the absence is honoured, not supplied. This was the one place the
        // discipline was broken.
        assert!(
            !spawn_and_check_settings_file(&pdo_harness::registry::opencode()),
            "opencode must get no settings file — it has no settings hole"
        );
    }

    /// Drive `spawn` with a benign tail and report whether it dropped the claude
    /// turn-end settings file beside the prompt.
    fn spawn_and_check_settings_file(harness: &pdo_harness::registry::HarnessDescriptor) -> bool {
        spawn_turn_end_files(harness, AUTOCOMPLETE).0
    }

    /// The general form (#707): drive `spawn` with `turn_end` and report which
    /// turn-end file landed beside the prompt — `(claude settings JSON, pi
    /// extension)`. Exactly one may be true for an instrumented harness, none for a
    /// harness without a hole or with nothing to arm.
    fn spawn_turn_end_files(
        harness: &pdo_harness::registry::HarnessDescriptor,
        turn_end: TurnEndArming,
    ) -> (bool, bool) {
        let wd = tempfile::tempdir().unwrap();
        spawn_in(wd.path(), harness, turn_end);
        let prompts = wd.path().join(".pdo").join("prompts");
        let settings_json = prompts.join("n-iter-1.settings.json");
        let turn_end_ts = prompts.join("n-iter-1.turn-end.ts");
        let found = (settings_json.is_file(), turn_end_ts.is_file());
        let written = pdo_harness::probes::session_settings(&harness.name, turn_end);
        if found.1 {
            // The extension body is pi's, byte for byte.
            assert_eq!(
                std::fs::read_to_string(&turn_end_ts).unwrap(),
                written.clone().unwrap().body
            );
        }
        if found.0 {
            assert_eq!(
                std::fs::read_to_string(&settings_json).unwrap(),
                written.unwrap().body
            );
        }
        found
    }

    /// Drive `spawn` for node `n` iter 1 of `harness` in `wd`, a benign tail.
    fn spawn_in(
        wd: &Path,
        harness: &pdo_harness::registry::HarnessDescriptor,
        turn_end: TurnEndArming,
    ) {
        let tmux = Recorder::default();
        let session = node_session_name("run-c8", "n", 1);
        spawn(
            &tmux,
            &session,
            "prompt body",
            wd,
            "run-c8",
            "n",
            1,
            6172,
            Some("true"),
            SessionTail::Agent {
                harness,
                model: None,
                effort: None,
                session_id: None,
            },
            None,
            turn_end,
            &[],
            None,
        )
        .unwrap();
        assert_eq!(tmux.created.lock().unwrap()[0].0, session);
        assert_eq!(
            std::fs::read_to_string(wd.join(".pdo/prompts/n-iter-1.md")).unwrap(),
            "prompt body"
        );
    }

    /// The hooks of the claude settings file `spawn` wrote for `harness`.
    fn spawned_hooks(
        harness: &pdo_harness::registry::HarnessDescriptor,
        inject_hook: bool,
    ) -> Option<serde_json::Value> {
        let wd = tempfile::tempdir().unwrap();
        spawn(
            &Recorder::default(),
            &node_session_name("run-q", "n", 1),
            "prompt body",
            wd.path(),
            "run-q",
            "n",
            1,
            6172,
            Some("true"),
            SessionTail::Agent {
                harness,
                model: None,
                effort: None,
                session_id: None,
            },
            None,
            TurnEndArming {
                autocomplete: inject_hook,
                interactive: false,
            },
            &[],
            None,
        )
        .unwrap();
        let path = wd.path().join(".pdo/prompts/n-iter-1.settings.json");
        let body = std::fs::read_to_string(path).ok()?;
        Some(serde_json::from_str::<serde_json::Value>(&body).unwrap()["hooks"].clone())
    }

    #[test]
    fn a_claude_node_gets_the_question_hooks_with_and_without_turn_end() {
        // CORE-349: the native question tool's hooks are armed on every claude
        // node; CORE-364: so is the `Stop` hook, which declares the turn end's
        // wait, after `pdo complete --auto` with turn-end auto-completion.
        let claude = pdo_harness::registry::claude();
        let off = spawned_hooks(&claude, false).expect("a settings file without the setting");
        assert_eq!(
            off["PreToolUse"][0]["hooks"][0]["command"],
            pdo_harness::probes::QUESTION_DECLARE_COMMAND
        );
        assert_eq!(
            off["PostToolUse"][0]["hooks"][0]["command"],
            pdo_harness::probes::QUESTION_LIFT_COMMAND
        );
        assert_eq!(
            off["Stop"][0]["hooks"][0]["command"],
            pdo_harness::probes::TURN_END_WAIT_COMMAND
        );
        let on = spawned_hooks(&claude, true).unwrap();
        assert_eq!(
            on["Stop"][0]["hooks"][0]["command"],
            pdo_harness::probes::TURN_END_COMPLETE_THEN_WAIT_COMMAND
        );
        assert_eq!(on["PreToolUse"][0]["matcher"], "AskUserQuestion");
        assert_eq!(on["PostToolUse"][0]["matcher"], "AskUserQuestion");
    }

    #[test]
    fn a_harness_without_the_question_tool_gets_no_question_hook() {
        assert!(spawned_hooks(&pdo_harness::registry::pi(), false).is_none());
        assert!(spawned_hooks(&pdo_harness::registry::opencode(), true).is_none());
    }

    #[test]
    fn a_resumed_claude_node_re_arms_the_question_hooks() {
        let wd = tempfile::tempdir().unwrap();
        let tmux = Recorder::default();
        resume(
            &tmux,
            &node_session_name("run-r", "n", 1),
            wd.path(),
            "run-r",
            "n",
            1,
            6172,
            &pdo_harness::registry::claude(),
            None,
            None,
            None,
            None,
            TurnEndArming::default(),
            &[],
            None,
            None,
        )
        .unwrap();
        let body =
            std::fs::read_to_string(wd.path().join(".pdo/prompts/n-iter-1.settings.json")).unwrap();
        let hooks = serde_json::from_str::<serde_json::Value>(&body).unwrap()["hooks"].clone();
        assert!(hooks["PreToolUse"].is_array());
        assert!(hooks["PostToolUse"].is_array());
        assert!(tmux.created.lock().unwrap()[0].1.contains("--settings"));
    }

    #[test]
    fn a_session_resumed_elsewhere_reads_its_first_message_from_a_file_beside_its_prompt() {
        let wd = tempfile::tempdir().unwrap();
        let tmux = Recorder::default();
        resume(
            &tmux,
            &node_session_name("run-r", "n", 1),
            wd.path(),
            "run-r",
            "n",
            1,
            6172,
            &pdo_harness::registry::claude(),
            None,
            Some("sid"),
            None,
            None,
            TurnEndArming {
                autocomplete: false,
                interactive: false,
            },
            &[],
            None,
            Some("your machine was lost"),
        )
        .unwrap();
        let file = wd.path().join(".pdo/prompts/n-iter-1.resume.md");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "your machine was lost"
        );
        let script = tmux.created.lock().unwrap()[0].1.clone();
        assert!(
            script.contains(&format!("$(cat '{}')", file.display())),
            "{script}"
        );
    }

    #[test]
    fn the_library_assistant_gets_its_primer_and_focus_hook_beside_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let tmux = Recorder::default();
        let primer = dir.path().join(".libassist").join("assistant.md");
        spawn_libassist(
            &tmux,
            "pdo-libassist-shared",
            "primer",
            dir.path(),
            &primer,
            6172,
            &pdo_harness::registry::claude(),
            Some("true"),
            &[("FIXTURE_HELLO".to_string(), "monde".to_string())],
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&primer).unwrap(), "primer");
        assert_eq!(
            std::fs::read_to_string(primer.with_file_name("settings.json")).unwrap(),
            LIBASSIST_HOOK_SETTINGS_JSON
        );
        let (_, script) = tmux.created.lock().unwrap()[0].clone();
        assert!(
            script.contains("export PDO_RUN_ID='__libassist__'"),
            "{script}"
        );
        assert!(script.contains("FIXTURE_HELLO"), "{script}");
    }

    #[test]
    fn an_agent_staging_everything_never_commits_the_files_pdo_writes_beside_it() {
        // CORE-507 FP finding: the prompt and settings files a spawn writes into
        // the working directory, and the artifacts beside them, stay out of the
        // agent's own `git add -A` in a repository that does not ignore `.pdo/`.
        let wd = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(wd.path())
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        git(&["init", "-q"]);
        std::fs::write(wd.path().join("work.txt"), "work").unwrap();
        spawn(
            &Recorder::default(),
            &node_session_name("run-g", "n", 1),
            "prompt body",
            wd.path(),
            "run-g",
            "n",
            1,
            6172,
            Some("true"),
            SessionTail::Agent {
                harness: &pdo_harness::registry::claude(),
                model: None,
                effort: None,
                session_id: None,
            },
            None,
            TurnEndArming {
                autocomplete: true,
                interactive: false,
            },
            &[],
            None,
        )
        .unwrap();
        let artifact = wd.path().join(".pdo/artifacts/n/iter-1/out");
        std::fs::create_dir_all(&artifact).unwrap();
        std::fs::write(artifact.join("output.md"), "out").unwrap();

        git(&["add", "-A"]);
        assert_eq!(git(&["diff", "--cached", "--name-only"]), "work.txt\n");
    }

    #[test]
    fn a_pdo_folder_the_repository_owns_keeps_its_own_ignore_file() {
        let wd = tempfile::tempdir().unwrap();
        let own = wd.path().join(".pdo/.gitignore");
        std::fs::create_dir_all(own.parent().unwrap()).unwrap();
        std::fs::write(&own, "/cache/\n").unwrap();
        prompt_dir(wd.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&own).unwrap(), "/cache/\n");
    }
}
