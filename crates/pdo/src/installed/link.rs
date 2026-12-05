//! The daemon's line to one installed extension's hooks: where its process
//! listens now, which hooks it declared, how long each hook may take, and the
//! neutral answer when it gives none.
//!
//! One [`Link`] lives as long as the extension is installed. The process behind
//! it comes and goes (crash, restart): the supervisor points the link at the
//! new socket or at nothing, and the registered [`RemoteExtension`] reads it on
//! every call.
//!
//! [`RemoteExtension`]: super::proxy::RemoteExtension

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

use pdo_extension_api::channel::{Hook, HookSet};
use serde::de::DeserializeOwned;
use serde::Serialize;

use super::hook_call::{self, CallError};
use super::supervisor::Target;

/// How long a hook may take before the neutral answer is returned. The figures
/// come from the measure of `tests/extension_hook_cost.rs`, recorded in the ADR
/// draft: a hook costs a fraction of a millisecond when the extension answers,
/// so these only bound the worst case.
pub(super) fn deadline(hook: Hook) -> Duration {
    match hook {
        // On the request path of every call of the API: the tightest.
        Hook::Identify
        | Hook::Admit
        | Hook::DisplayName
        | Hook::Authorize
        | Hook::ValidateCreate
        | Hook::TriggerSuspension
        | Hook::BugReportDestinations => Duration::from_secs(1),
        // On the spawn path of a session, or told once: a little more room.
        Hook::OnCreate
        | Hook::NodeEnv
        | Hook::NodePreamble
        | Hook::SessionEnv
        | Hook::SessionPreamble
        | Hook::GitEnv
        | Hook::GuardEnded
        | Hook::OnEvent => Duration::from_secs(2),
        // Creates an item elsewhere, on a blocking thread, never on the request path.
        Hook::ReceiveBugReport => Duration::from_secs(30),
    }
}

/// After a hook timed out or the process could not be reached, the extension
/// answers the neutral answer at once for this long, instead of making every
/// call wait its deadline again (a list of Runs asks `authorize` once per Run).
pub(super) const BREAKER: Duration = Duration::from_secs(3);

/// The line to the hooks of one installed extension.
pub(crate) struct Link {
    id: String,
    /// Where its process listens; `None` while it has none.
    target: RwLock<Option<Target>>,
    /// The hooks it declared; `None`: all of them.
    declared: RwLock<Option<HookSet>>,
    /// Until when the extension answers the neutral answer without being asked.
    tripped_until: Mutex<Option<Instant>>,
    /// Whether the extension is in the registry of the extensions.
    registered: AtomicBool,
}

impl Link {
    pub(super) fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            target: RwLock::new(None),
            declared: RwLock::new(None),
            tripped_until: Mutex::new(None),
            registered: AtomicBool::new(false),
        }
    }

    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    /// Point the link at a running process that declared `hooks`.
    pub(super) fn up(&self, target: Target, hooks: Option<HookSet>) {
        *self.declared.write().unwrap_or_else(|e| e.into_inner()) = hooks;
        *self.tripped_until.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.target.write().unwrap_or_else(|e| e.into_inner()) = Some(target);
    }

    /// The process is gone: every hook answers the neutral answer.
    pub(super) fn down(&self) {
        *self.target.write().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub(super) fn set_registered(&self, registered: bool) {
        self.registered.store(registered, Ordering::SeqCst);
    }

    pub(super) fn is_registered(&self) -> bool {
        self.registered.load(Ordering::SeqCst)
    }

    /// Whether the extension cannot answer now: no process, or one that just
    /// timed out.
    pub(super) fn is_unavailable(&self) -> bool {
        self.target
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_none()
            || self.tripped()
    }

    /// Whether `hook` is sent to the extension at all.
    pub(super) fn declares(&self, hook: Hook) -> bool {
        self.declared
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_none_or(|set| set.contains(hook))
    }

    /// Ask `hook` and read its answer. `None` when the extension gives none:
    /// it did not declare the hook, it is down, it timed out, it answered an
    /// error or something that is not an answer. The caller then takes the
    /// neutral answer.
    pub(super) fn ask<A: Serialize, R: DeserializeOwned>(
        &self,
        hook: Hook,
        request: &A,
    ) -> Option<R> {
        let body = self.send(hook, request)?;
        match serde_json::from_slice(&body) {
            Ok(answer) => Some(answer),
            Err(e) => {
                tracing::warn!(
                    extension = %self.id,
                    hook = hook.name(),
                    "installed extension answered nonsense: {e}"
                );
                None
            }
        }
    }

    /// Tell `hook`, which has no answer (`on_event`, `guard_ended`). `false`
    /// when it was not delivered.
    pub(super) fn tell<A: Serialize>(&self, hook: Hook, request: &A) -> bool {
        self.send(hook, request).is_some()
    }

    /// `POST body` to `path` of the process, which is not a hook (`cli`,
    /// the Appel entre Extensions): the body of its answer, or why there is
    /// none. Neither declared nor circuit-broken: the caller asked for this
    /// extension by name and wants to know it failed.
    pub(super) fn relay(
        &self,
        path: &str,
        body: &[u8],
        deadline: Duration,
    ) -> Result<Vec<u8>, String> {
        let target = self
            .target
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| format!("extension `{}` is unavailable", self.id))?;
        hook_call::blocking(|| {
            hook_call::post(&target.socket, &target.secret, path, body, deadline)
        })
        .map_err(|e| format!("extension `{}`: {e}", self.id))
    }

    fn send<A: Serialize>(&self, hook: Hook, request: &A) -> Option<Vec<u8>> {
        if !self.declares(hook) {
            return None;
        }
        let target = self
            .target
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()?;
        if self.tripped() {
            return None;
        }
        let body = serde_json::to_vec(request).ok()?;
        let deadline = deadline(hook);
        let started = Instant::now();
        let outcome = hook_call::blocking(|| {
            hook_call::post(
                &target.socket,
                &target.secret,
                &hook.path(),
                &body,
                deadline,
            )
        });
        match outcome {
            Ok(answer) => Some(answer),
            Err(CallError::TimedOut) => {
                tracing::warn!(
                    extension = %self.id,
                    hook = hook.name(),
                    waited_ms = started.elapsed().as_millis() as u64,
                    deadline_ms = deadline.as_millis() as u64,
                    "installed extension past its deadline: the neutral answer is used"
                );
                self.trip();
                None
            }
            Err(CallError::Unreachable(why)) => {
                tracing::warn!(
                    extension = %self.id,
                    hook = hook.name(),
                    "installed extension cannot be reached: {why}"
                );
                self.trip();
                None
            }
            Err(error) => {
                tracing::warn!(
                    extension = %self.id,
                    hook = hook.name(),
                    "installed extension failed the hook: {error}"
                );
                None
            }
        }
    }

    fn tripped(&self) -> bool {
        self.tripped_until
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some_and(|until| Instant::now() < until)
    }

    fn trip(&self) {
        *self.tripped_until.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Instant::now() + BREAKER);
    }
}
