//! The Défaut d'un Acteur (CONTEXT.md → *Défaut d'un Acteur*, ADR
//! draft-le-defaut-d-un-acteur): the named agentic profile an Actor chose for
//! its executions — a live reference to one of the instance's profiles, never
//! a profile of its own nor a Custom combination. Kept by the daemon per
//! Actor, like its Apparence (ADR-0096).

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The document of `GET` and `PUT /actors/me/agent-default`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ActorAgentDefault {
    /// The id of the chosen profile; `null`: none, the instance applies. It
    /// may name a profile deleted since: the resolution then continues at
    /// the next tier, and the interface says `deleted`.
    #[serde(default)]
    pub profile_id: Option<String>,
}
