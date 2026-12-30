//! In-memory doubles of the mechanics the embedded Runner drives: tmux, the
//! profile store, a lossy transport.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use pdo_sandbox::application::ports::{BoxFuture, SandboxProfileRepository, StoreError};
use pdo_sandbox::domain::profile::draft::ProfileDraft;
use pdo_sandbox::domain::profile::ProfileDiff;
use pdo_session::application::ports::Tmux;

use super::{EmbeddedOptions, EmbeddedRunner};
use crate::application::transport::EventSink;
use crate::domain::contract::Sequenced;

/// tmux in memory: a session exists once created, `new_session` refuses a
/// name already taken, as tmux does.
#[derive(Default)]
pub struct FakeTmux {
    pub sessions: Mutex<HashSet<String>>,
    pub created: Mutex<Vec<String>>,
    /// The environment each live session was created with.
    pub env: Mutex<std::collections::HashMap<String, Vec<(String, String)>>>,
    /// Run once, right after a session is found absent: what happens between
    /// a probe and what its reader makes of it.
    pub once_absent: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// What a terminal runs in place of `tmux attach`.
    pub attach: Mutex<Option<Vec<String>>>,
}

impl Tmux for FakeTmux {
    fn socket(&self) -> &str {
        "pdo-test"
    }
    fn session_path(&self) -> String {
        "/usr/bin".into()
    }
    fn new_session(&self, name: &str, _: &Path, _: &str, _: Option<&str>) -> anyhow::Result<()> {
        if !self.sessions.lock().unwrap().insert(name.to_string()) {
            anyhow::bail!("duplicate session: {name}");
        }
        self.created.lock().unwrap().push(name.to_string());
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
        self.new_session(name, working_dir, script, what)?;
        self.env.lock().unwrap().insert(
            name.to_string(),
            env.iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        );
        Ok(())
    }
    fn session_env(&self, name: &str, var: &str) -> Option<String> {
        self.env
            .lock()
            .unwrap()
            .get(name)?
            .iter()
            .find(|(k, _)| k == var)
            .map(|(_, v)| v.clone())
    }
    fn kill(&self, name: &str) {
        self.sessions.lock().unwrap().remove(name);
        self.env.lock().unwrap().remove(name);
    }
    fn session_exists(&self, name: &str) -> bool {
        let exists = self.sessions.lock().unwrap().contains(name);
        if !exists {
            let then = self.once_absent.lock().unwrap().take();
            if let Some(then) = then {
                then();
            }
        }
        exists
    }
    fn server_alive(&self) -> Option<bool> {
        Some(true)
    }
    fn list_pdo_sessions(&self) -> HashSet<String> {
        self.sessions.lock().unwrap().clone()
    }
    fn capture(&self, name: &str) -> Option<String> {
        self.session_exists(name).then(|| format!("pane of {name}"))
    }
    fn leave_copy_mode(&self, _name: &str) {}
    fn send_keys(&self, _: &str, _: &str) {}
    fn paste(&self, _: &str, _: &str) {}
    fn paste_without_enter(&self, _: &str, _: &str) -> bool {
        true
    }
    fn press_enter(&self, _: &str) -> bool {
        true
    }
    fn send_keystroke(&self, _: &str, _: &pdo_harness::probes::Keystroke) -> bool {
        true
    }
    fn attach_argv(&self, name: &str, _: bool) -> Vec<String> {
        let instead = self.attach.lock().unwrap().clone();
        instead.unwrap_or_else(|| vec!["tmux".into(), "attach".into(), "-t".into(), name.into()])
    }
    fn attach_command(&self, name: &str) -> String {
        format!("tmux attach -t {name}")
    }
    fn set_client_ignore_size(&self, _: u32, _: bool) -> bool {
        true
    }
}

pub struct NoProfiles;

impl SandboxProfileRepository for NoProfiles {
    fn get<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<Option<ProfileDiff>, StoreError>> {
        Box::pin(async { Ok(None) })
    }
    fn list(&self) -> BoxFuture<'_, Result<Vec<ProfileDiff>, StoreError>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn upsert<'a>(
        &'a self,
        _: &'a str,
        _: &'a ProfileDraft,
    ) -> BoxFuture<'a, Result<ProfileDiff, StoreError>> {
        Box::pin(async { Err(StoreError("read-only".into())) })
    }
    fn delete<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<bool, StoreError>> {
        Box::pin(async { Ok(false) })
    }
}

/// A transport that loses the first `drop_first` events it is handed, then
/// delivers.
#[derive(Default)]
pub struct LossySink {
    pub drop_first: Mutex<usize>,
    pub delivered: Mutex<Vec<Sequenced>>,
}

impl EventSink for LossySink {
    fn send(&self, event: Sequenced) {
        let mut left = self.drop_first.lock().unwrap();
        if *left > 0 {
            *left -= 1;
            return;
        }
        self.delivered.lock().unwrap().push(event);
    }
}

/// An embedded Runner over `tmux` and `sink`, launching `exec true`.
pub fn runner(tmux: Arc<FakeTmux>, sink: Arc<dyn EventSink>) -> Arc<EmbeddedRunner> {
    // One per user: the Runner refuses a private folder another one made.
    let uid = pdo_sandbox::adapters::host::host_uid();
    let home = std::env::temp_dir().join(format!("pdo-runner-tests-home-{uid}"));
    EmbeddedRunner::new(
        tmux,
        Arc::new(NoProfiles),
        sink,
        EmbeddedOptions {
            daemon_port: 6172,
            tmux_cmd_override: Some("exec true".into()),
            docker_cmd_override: None,
            sandbox_home_override: Some(home),
            pdo_bin_override: None,
            private_dirs: None,
        },
    )
}

/// An open link with an embedded Runner over `tmux`, no profile, and a
/// transport nobody reads: what a test of the run context plugs in.
pub fn link_over(
    tmux: Arc<dyn Tmux>,
    options: EmbeddedOptions,
) -> Arc<crate::application::RunnerLink> {
    let runner = EmbeddedRunner::new(
        tmux,
        Arc::new(NoProfiles),
        Arc::new(crate::application::transport::Discard),
        options,
    );
    Arc::new(crate::application::RunnerLink::open(runner).expect("the embedded Runner speaks"))
}

/// The Runners of a daemon without a provider: an embedded Runner over
/// `tmux`, no profile, a transport nobody reads.
pub fn registry_over(
    tmux: Arc<dyn Tmux>,
    options: EmbeddedOptions,
) -> Arc<crate::application::RunnerRegistry> {
    let runner = EmbeddedRunner::new(
        tmux,
        Arc::new(NoProfiles),
        Arc::new(crate::application::transport::Discard),
        options,
    );
    crate::application::RunnerRegistry::embedded_only(runner)
}

/// The read-only probes of an embedded Runner nobody launches through.
pub fn reads() -> Arc<EmbeddedRunner> {
    runner(
        Arc::new(FakeTmux::default()),
        Arc::new(crate::application::transport::Discard),
    )
}
