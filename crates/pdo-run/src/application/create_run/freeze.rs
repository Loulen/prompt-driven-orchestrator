//! What a new Run freezes before it exists: its provisioning (the rules and the
//! plan resolved at the source ref) and its isolation (the sandbox mode with
//! its staging profile's entries, env and image).

use std::collections::BTreeMap;

use axum::http::StatusCode;
use pdo_kernel::extension_host::ImposedSandbox;
use pdo_sandbox::domain::image::ProfileImage;
use pdo_workspace::domain::provisioning::{ProvisioningPlan, ProvisioningRules, ScopedRules};
use tracing::error;

use super::request::CreateRunRequest;
use super::target::{bad_request, Refusal, Target};
use crate::domain::state::SandboxMode;
use crate::Runs;

/// The provisioning a Run freezes: the rules of every tier, and the plan they
/// resolve to at the Run's source ref.
pub(super) struct Provisioning {
    pub rules: Vec<ScopedRules>,
    pub plan: ProvisioningPlan,
}

impl Provisioning {
    /// A Run sans dépôt provisions nothing: there is no repository to copy
    /// from (CORE-383).
    pub fn none() -> Self {
        Self {
            rules: Vec::new(),
            plan: ProvisioningPlan::default(),
        }
    }
}

pub(super) async fn provisioning(
    state: &Runs,
    req: &CreateRunRequest,
    target: &Target,
    project: Option<&str>,
) -> Result<Provisioning, Refusal> {
    let rules = match state
        .projects
        .provisioning_rules(project, req.provisioning.clone())
        .await
    {
        Ok(rules) => rules,
        Err(e) => {
            error!("failed to load provisioning recipe: {e}");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                serde_json::json!({ "error": "provisioning store unavailable" }),
            ));
        }
    };
    let plan =
        match state
            .runner()
            .resolve_provisioning(&target.run_repo_root, &rules, &target.source_ref)
        {
            Ok(plan) if plan.conflicts.is_empty() => plan,
            Ok(plan) => {
                let conflict = &plan.conflicts[0];
                return Err(bad_request(format!(
                    "mode conflict in {:?}: `{}` is declared in multiple modes",
                    conflict.scope, conflict.relative_path
                )));
            }
            Err(e) => return Err(bad_request(format!("invalid provisioning recipe: {e:#}"))),
        };
    Ok(Provisioning { rules, plan })
}

/// The isolation a Run freezes: the effective mode and, for a staging profile,
/// what it stages, its env and its image, resolved together.
pub(crate) struct Sandbox {
    pub mode: SandboxMode,
    /// Whether the Run (or its Trigger) named the mode, rather than taking the
    /// instance default: a Plancher imposé raises no choice.
    pub chosen: bool,
    /// The names of the extensions whose Plancher imposé raised the mode.
    pub imposed_by: Vec<String>,
    pub entries: Option<Vec<String>>,
    pub env: BTreeMap<String, String>,
    pub image: Option<ProfileImage>,
}

impl Sandbox {
    fn of(mode: SandboxMode, chosen: bool) -> Self {
        Self {
            mode,
            chosen,
            imposed_by: Vec::new(),
            entries: None,
            env: BTreeMap::new(),
            image: None,
        }
    }

    /// Write the isolation into the payload that freezes it: the
    /// `RunStarted` of the Run, or the `RunAssigned` that takes it out of the
    /// queue when the Plancher imposé raised it.
    ///
    /// Carry the RESOLVED isolation mode only when it is NOT an `off` nobody
    /// chose, so those payloads stay byte-identical (absence → Off).
    /// `sandbox_entries` is a SIBLING key written in the same breath: written
    /// together or not at all is what makes the replay table decidable — a
    /// `sandbox` with no entries can only mean an older daemon. Don't nest them
    /// as `sandbox: {name, entries}`: every historical payload carries
    /// `"sandbox": "full"` as a bare string, so both readers would have to
    /// accept `String | Object` for ever.
    pub fn write(&self, payload: &mut serde_json::Value) {
        if self.mode.is_off() {
            if self.chosen {
                payload["sandbox"] = serde_json::json!(self.mode);
            }
            return;
        }
        payload["sandbox"] = serde_json::json!(self.mode);
        payload["sandbox_entries"] = serde_json::json!(self
            .entries
            .as_ref()
            .expect("a non-off sandbox always resolves an entry list at this chokepoint"));
        // Written ONLY when non-empty, and the asymmetry with `sandbox_entries` is
        // deliberate: an empty entry LIST is a legitimate resolution (`minimal`), so
        // absence there had to mean "older daemon". For the env there is nothing to
        // distinguish — an absent key and an empty map describe the same container.
        if !self.env.is_empty() {
            payload["sandbox_env"] = serde_json::json!(self.env);
        }
        // Same asymmetry as `sandbox_env`: an absent key means "the profile posed
        // none", indistinguishable from an older daemon precisely because both resolve
        // the same way, to the sandbox context's `DEFAULT_PROFILE_IMAGE`.
        if let Some(image) = &self.image {
            payload["sandbox_image"] = serde_json::json!(image);
        }
        if !self.imposed_by.is_empty() {
            payload["sandbox_imposed_by"] = serde_json::json!(self.imposed_by);
        }
    }
}

/// CHOKEPOINT: resolve the effective sandbox mode ONCE, here, where the JSON,
/// multipart and trigger-fire paths converge, just before the mode is frozen
/// into `RunStarted`. `req.sandbox` already carries either the explicit
/// run-level choice or the trigger's mode (a Run has a single origin), so the
/// trigger arm stays `None` in production. A Plancher imposé applies after it,
/// once the Run is placed ([`raised`]). `stored_default` is read FRESH so a
/// `PUT /settings` bites on the next create with no restart.
pub(super) async fn sandbox(
    state: &Runs,
    req: &CreateRunRequest,
    stored_default: Option<String>,
) -> Result<Sandbox, Refusal> {
    let explicit_tier = req.sandbox.is_some();
    let chosen = explicit_tier && !req.sandbox_unchosen;
    let mode = pdo_sandbox::domain::mode::effective_sandbox(
        req.sandbox.clone(),
        None,
        pdo_sandbox::adapters::env::default_sandbox_with(stored_default),
    );

    // #432 (ADR-0031 §6 + §7): resolve the winning tier's staging profile to its
    // entry list HERE, at the same chokepoint, so the name AND the list are frozen
    // together into `RunStarted` — editing (or deleting) the profile afterwards can
    // never rewrite what this Run stages. Only the WINNER is resolved: an unknown
    // name sitting in the instance default is not an error for a Run that
    // explicitly picks another profile, because nothing ever consults it.
    //
    // An unknown name **fails hard**, never falls back to the instance default or
    // to `off`. This is before `append_event(run_started)` and before
    // `create_worktree`, so "no Run is created" holds in the strict sense. A
    // Trigger fire turns this 400's message into a `FireRecord { outcome: "error",
    // reason }` that the history renders red — which is why the wording below is
    // the deliverable, not an afterthought.
    //
    // The profile's env and its image SOURCE are frozen at the SAME resolve, for
    // the same reason: editing it afterwards cannot rewrite what this Run's
    // container was created with, and two of its nodes never land in two
    // different images (ADR-0031 §6/§9). One `resolve` feeds every key; two reads
    // could straddle a concurrent PUT.
    let unknown = |name: &str| unknown_profile(name, explicit_tier, req.triggered_by.is_some());
    resolved(state, Sandbox::of(mode, chosen), unknown).await
}

/// The isolation of a Run without explicit choice, `off` by default, that
/// `imposed` raises as it lands on the embedded Runner: the sandbox context's
/// [`SandboxMode::raised`] profile, as it is now.
pub(crate) async fn raised(state: &Runs, imposed: &ImposedSandbox) -> Result<Sandbox, Refusal> {
    let mut sandbox = Sandbox::of(SandboxMode::raised(), false);
    sandbox.imposed_by = imposed.by.iter().map(|e| e.name.clone()).collect();
    resolved(state, sandbox, |name| unknown_profile(name, false, false)).await
}

/// `sandbox` with what its staging profile stages, its env and its image.
async fn resolved(
    state: &Runs,
    mut sandbox: Sandbox,
    unknown: impl Fn(&str) -> String,
) -> Result<Sandbox, Refusal> {
    let Some(name) = sandbox.mode.profile().map(String::from) else {
        return Ok(sandbox);
    };
    match pdo_sandbox::application::profiles::resolve(state.sandbox_profiles.as_ref(), &name).await
    {
        Ok(Some(profile)) => {
            sandbox.env = profile.env;
            sandbox.image = profile.image;
            sandbox.entries = Some(profile.resolved.entries);
            Ok(sandbox)
        }
        Ok(None) => Err(bad_request(unknown(&name))),
        Err(e) => {
            error!("failed to resolve sandbox profile `{name}`: {e}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                serde_json::json!({ "error": "sandbox profile store error" }),
            ))
        }
    }
}

/// The refusal of an unknown staging profile, naming the tier that chose it.
fn unknown_profile(name: &str, explicit_tier: bool, triggered: bool) -> String {
    if !explicit_tier {
        return format!(
            "unknown sandbox profile `{name}`: the instance default sandbox names \
             a staging profile that does not exist. Fix it under \
             Settings → Default sandbox."
        );
    }
    if triggered {
        format!(
            "unknown sandbox profile `{name}`: the Trigger's sandbox setting \
             names a staging profile that does not exist. Recreate it under \
             Settings → Staging profiles, or point the Trigger at `off`."
        )
    } else {
        format!(
            "unknown sandbox profile `{name}`: no such staging profile. \
             Create it under Settings → Staging profiles, or use `off`."
        )
    }
}

/// The Run tier of the provisioning rules, as `retry_all` reproduces it.
pub(crate) fn run_tier(rules: &[ScopedRules]) -> ProvisioningRules {
    rules
        .iter()
        .find(|scoped| scoped.scope == pdo_workspace::domain::provisioning::ProvisioningScope::Run)
        .map(|scoped| scoped.rules.clone())
        .unwrap_or_default()
}
