//! The wire shape of a command (`POST /runs/{id}/commands`), before
//! [`super::parse`] validates it into a `RunCommand`.

use std::collections::HashMap;

use serde::Deserialize;

/// The wire shape of a command. `pub(crate)` only because axum's extractor puts
/// this type in the handler's public signature; its fields stay private.
#[derive(Deserialize)]
pub struct RunCommandRequest {
    pub(super) kind: String,
    #[serde(default)]
    pub(super) node_id: Option<String>,
    #[serde(default)]
    pub(super) iter: Option<i64>,
    #[serde(default)]
    pub(super) additional_iter: Option<i64>,
    /// The loop region a `bump_region` / `end_region` / `set_region_max_iter`
    /// targets.
    #[serde(default)]
    pub(super) region_id: Option<String>,
    /// The **absolute** iteration cap of a `set_region_max_iter` — the total laps
    /// the region now allows, not a delta like `additional_iter`.
    #[serde(default)]
    pub(super) max_iter: Option<i64>,
    /// The **absolute** cost cap of a `set_region_max_cost`, in dollars. Outer
    /// `None` = the field is absent (refused); `Some(Null)` = remove the cap.
    /// Kept as a raw JSON value so a non-numeric cap answers a 400 in our
    /// words, not axum's 422.
    #[serde(default, deserialize_with = "super::parse_cost_cap::present_value")]
    pub(super) max_cost_usd: Option<serde_json::Value>,
    /// The **source** of a `force_route`: a node id OR a region id whose `when:`
    /// edges are short-circuited. Separate from `node_id`/`region_id` so it can name
    /// either kind without overloading their meaning.
    #[serde(default)]
    pub(super) from: Option<String>,
    /// The **target** node a `force_route` exits to.
    #[serde(default)]
    pub(super) target: Option<String>,
    /// Per-port overrides for a `start_node`, or the default outputs of a
    /// `skip_node`. Keyed by port name; each value is **inline content** written to
    /// that port's artifact before the node runs, so an operator can drive a node
    /// without its upstream having produced.
    #[serde(default)]
    pub(super) overrides: Option<HashMap<String, String>>,
    #[serde(default)]
    pub(super) path: Option<String>,
    #[serde(default)]
    pub(super) content: Option<String>,
    #[serde(default)]
    pub(super) name: Option<String>,
    /// `cleanup_run`, `retry_all`: archive a work not retained anyway.
    #[serde(default)]
    pub(super) force: Option<bool>,
    /// `cleanup_run`: answer the verdict, touch nothing.
    #[serde(default)]
    pub(super) dry_run: Option<bool>,
}
