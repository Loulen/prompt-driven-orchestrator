//! The ports the upstream contexts read their instance settings through.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use pdo_harness::agent_choice::ResolvedCombo;
use pdo_run::adapters::env::{resolve_instance_auto_fail, resolve_manager_enabled};
use pdo_run::application::ports::{InstanceDefaults, InstanceSettings};

use crate::application::ports::{ActorDefaultStore, AgentProfileStore, InstanceConfigStore};

type RunFuture<'a, T> = pdo_run::application::ports::BoxFuture<'a, T>;

/// The instance defaults a Run reads at create, spawn and sweep time, and the
/// agentic profiles it resolves against.
pub struct RunInstanceSettings {
    pub config: Arc<dyn InstanceConfigStore>,
    pub profiles: Arc<dyn AgentProfileStore>,
    /// The Défaut of each Actor (CORE-381).
    pub actor_defaults: Arc<dyn ActorDefaultStore>,
}

impl InstanceSettings for RunInstanceSettings {
    fn defaults(&self) -> RunFuture<'_, Option<InstanceDefaults>> {
        Box::pin(async move {
            let c = self.config.get().await.ok()?;
            Some(InstanceDefaults {
                session_cap: c.session_cap,
                default_model: c.default_model,
                default_harness: c.default_harness,
                default_harness_model: c.default_harness_model,
                autocomplete_turn_end: c.autocomplete_turn_end,
                auto_fail: resolve_instance_auto_fail(c.auto_fail),
                agent_choice: c.agent_choice,
                skills: c.skills,
                max_attachments_mb: c.max_attachments_mb,
                default_sandbox: c.default_sandbox,
                default_auto_name: c.default_auto_name,
                manager_enabled: resolve_manager_enabled(c.manager_enabled),
                manager_profile: c.manager_profile,
                public_url: c.public_url,
                runs_root: c.runs_root,
            })
        })
    }

    fn agent_profiles(&self) -> RunFuture<'_, BTreeMap<String, ResolvedCombo>> {
        Box::pin(async move { self.profiles.snapshot().await.unwrap_or_default() })
    }

    fn profile_named<'a>(
        &'a self,
        name: &'a str,
    ) -> RunFuture<'a, Result<Option<ResolvedCombo>, String>> {
        Box::pin(async move {
            self.profiles
                .find_by_name(name)
                .await
                .map(|found| found.map(|profile| profile.combo()))
                .map_err(|e| e.to_string())
        })
    }

    fn actor_default<'a>(&'a self, actor: &'a pdo_kernel::Actor) -> RunFuture<'a, Option<String>> {
        Box::pin(async move { self.actor_defaults.get(actor).await.ok().flatten() })
    }
}

/// `review_agent_can_resolve`, `stored → env → default(false)`.
pub struct SettingsOfReview(pub Arc<dyn InstanceConfigStore>);

impl pdo_review::application::ports::ReviewSettings for SettingsOfReview {
    fn agent_can_resolve(&self) -> pdo_review::application::ports::BoxFuture<'_, bool> {
        Box::pin(async move {
            let stored = self
                .0
                .get()
                .await
                .ok()
                .and_then(|c| c.review_agent_can_resolve);
            pdo_review::adapters::env::agent_can_resolve_with(stored)
        })
    }
}

/// The Triggers' global pause and the guard timeout.
pub struct SettingsOfTriggers(pub Arc<dyn InstanceConfigStore>);

impl pdo_trigger::application::ports::TriggerSettings for SettingsOfTriggers {
    fn paused(&self) -> pdo_trigger::application::ports::BoxFuture<'_, Result<bool, String>> {
        Box::pin(async move { self.0.triggers_paused().await.map_err(|e| e.0) })
    }

    fn set_paused(
        &self,
        paused: bool,
    ) -> pdo_trigger::application::ports::BoxFuture<'_, Result<(), String>> {
        Box::pin(async move { self.0.set_triggers_paused(paused).await.map_err(|e| e.0) })
    }

    /// `stored → env → default`. Stored is seconds; the env seam is ms.
    fn guard_timeout(&self) -> pdo_trigger::application::ports::BoxFuture<'_, Duration> {
        Box::pin(async move {
            let stored_secs = self
                .0
                .get()
                .await
                .ok()
                .and_then(|c| c.guard_timeout_secs)
                .map(|n| n as u64);
            pdo_trigger::adapters::env::guard_timeout_with(stored_secs)
        })
    }
}

/// The Public URL, `stored → env → default`, for the platform's printed
/// links, and the Pages domain derived from it, for the mounts de port.
/// `default` is the machine's address, computed once at boot.
pub struct PublicUrlOfPlatform {
    pub config: Arc<dyn InstanceConfigStore>,
    pub default: String,
}

impl pdo_platform::application::ports::PublicUrlSetting for PublicUrlOfPlatform {
    fn resolve(&self) -> pdo_platform::application::ports::BoxFuture<'_, String> {
        Box::pin(async move {
            let stored = self.config.get().await.ok().and_then(|c| c.public_url);
            pdo_kernel::public_url::resolve(
                stored.as_deref(),
                pdo_kernel::public_url::env_public_url(),
                &self.default,
            )
        })
    }

    fn pages_domain(&self) -> pdo_platform::application::ports::BoxFuture<'_, Option<String>> {
        Box::pin(async move {
            let stored = match self.config.get().await {
                Ok(stored) => Some(stored),
                Err(e) => {
                    tracing::warn!("the Pages domain cannot be read: {e}");
                    return None;
                }
            };
            let public_url = pdo_kernel::public_url::resolve(
                stored.as_ref().and_then(|c| c.public_url.as_deref()),
                pdo_kernel::public_url::env_public_url(),
                &self.default,
            );
            Some(pdo_kernel::pages_domain::resolve(
                stored.as_ref().and_then(|c| c.pages_domain.as_deref()),
                pdo_kernel::pages_domain::env_pages_domain(),
                &public_url,
            ))
        })
    }
}

/// The clones folder of the workspace (CORE-97), `stored → ~/pdo/repos`, on
/// disk under `home`.
pub struct ClonesFolderOfWorkspace {
    pub config: Arc<dyn InstanceConfigStore>,
    pub home: Option<std::path::PathBuf>,
}

impl pdo_workspace::application::ports::ClonesFolder for ClonesFolderOfWorkspace {
    fn folder(
        &self,
    ) -> pdo_workspace::application::ports::BoxFuture<'_, Result<std::path::PathBuf, String>> {
        Box::pin(async move {
            let stored = self.config.get().await.ok().and_then(|c| c.clones_folder);
            pdo_workspace::adapters::instance_defaults::clones_folder_on_disk(
                stored.as_deref(),
                self.home.as_deref(),
            )
        })
    }

    fn home(&self) -> Option<std::path::PathBuf> {
        self.home.clone()
    }
}

/// The platform's `update_check`, `stored → env → default`.
pub struct UpdateCheckOfPlatform(pub Arc<dyn InstanceConfigStore>);

impl pdo_platform::application::ports::UpdateCheckSetting for UpdateCheckOfPlatform {
    fn enabled(&self) -> pdo_platform::application::ports::BoxFuture<'_, bool> {
        Box::pin(async move {
            let stored = self.0.get().await.ok().and_then(|c| c.update_check);
            pdo_platform::domain::update_check::resolve_update_check(
                stored,
                pdo_platform::adapters::env::env_update_check(),
            )
        })
    }
}

/// The telemetry setting, `stored → env → default`.
pub struct SettingOfTelemetry(pub Arc<dyn InstanceConfigStore>);

impl pdo_telemetry::application::ports::TelemetrySettingSource for SettingOfTelemetry {
    fn setting(
        &self,
    ) -> pdo_telemetry::application::ports::BoxFuture<
        '_,
        pdo_telemetry::domain::setting::TelemetrySetting,
    > {
        Box::pin(async move {
            // An unreadable store exports nothing rather than guess.
            let Ok(stored) = self.0.get().await else {
                return Default::default();
            };
            pdo_telemetry::adapters::env::telemetry_setting(
                pdo_telemetry::adapters::env::StoredTelemetry {
                    otlp: stored.telemetry_otlp,
                    otlp_endpoint: stored.telemetry_otlp_endpoint.as_deref(),
                    otlp_headers: Some(&stored.telemetry_otlp_headers),
                    prometheus: stored.telemetry_prometheus,
                    include_actor: stored.telemetry_include_actor,
                },
            )
        })
    }
}
