//! `GET /disk/health` — the Santé du disque, read-only: each filesystem that
//! holds Runs (statvfs at each request), its level under the thresholds of
//! the daemon's environment, and the footprints of the last background
//! measurement. A non-administrator gets the level alone.

use std::sync::Arc;

use axum::extract::{Extension, Json, State};
use axum::response::{IntoResponse, Response};
use pdo_kernel::Actor;

use crate::adapters::env::disk_thresholds;
use crate::Runs;

pub(super) async fn health(
    State(runs): State<Arc<Runs>>,
    Extension(actor): Extension<Actor>,
) -> Response {
    Json(runs.read_disk_health(&actor, disk_thresholds()).await).into_response()
}
