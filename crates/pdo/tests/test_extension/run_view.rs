//! A Run as the test extension sees it through its `Host` (API 0.12, 0.36,
//! 0.37, 0.38): the core's fixture for the Presences, the cost, the Projet,
//! the names and the worktree of a Run.
//!
//! - `GET /ext/test/runs/<id>/view`: `{"presences": […], "cost": <RunCost |
//!   null>, "project": <id | null>, "names": <RunNames | null>, "worktree":
//!   <RunWorktree | null>}`, as `Host::presences`, `Host::run_cost`,
//!   `Host::run_project`, `Host::run_names` and `Host::run_worktree` answer
//!   them;
//! - `GET /ext/test/runs/<id>/merge`: `{"merge": <RunMergeState | null>}`,
//!   as `Host::run_merge_state` answers it (also `pdo ext test merge <id>`);
//! - `POST /ext/test/pipeline-harnesses` `{"pipeline_id", "project_id"?,
//!   "harness"?, "agent_choice"?}`: the harnesses that pipeline would launch
//!   for the caller, as `Host::pipeline_harnesses` answers them (API 0.51):
//!   `{"harness", "harnesses", "harness_nodes", "node_models"}`, or the refusal's status and
//!   `{"error"}`;
//! - `GET /ext/test/act-as?actor=<id>`: signs the browser in as the Actor
//!   `<id>` (the cookie [`ACTOR_COOKIE`], read by `identify` like the
//!   [`ACTOR_HEADER`](super::ACTOR_HEADER)), then back to `/`: two browsers,
//!   two Actors;
//! - its bundle's `PeopleMarks`, at `run/item/people`: one mark per Presence
//!   of the row's Run, named as the extensions name the Actor.

use pdo::extension_api::axum::extract::{Path, Query};
use pdo::extension_api::axum::http::{header, StatusCode};
use pdo::extension_api::axum::response::{IntoResponse, Response};
use pdo::extension_api::axum::routing::{get, post};
use pdo::extension_api::axum::{Extension, Json, Router};
use pdo::extension_api::{Actor, HarnessesQuery, RequestParts};
use serde::Deserialize;
use serde_json::json;

use super::creation::Creation;

/// The cookie naming the Actor of a browser (`/ext/test/act-as`).
pub const ACTOR_COOKIE: &str = "pdo-test-actor";

#[derive(Deserialize)]
struct ActAs {
    actor: String,
}

pub(super) fn routes(creation: Creation) -> Router {
    let merges = creation.clone();
    let previews = creation.clone();
    Router::new()
        .route(
            "/pipeline-harnesses",
            post(
                move |Extension(actor): Extension<Actor>, Json(query): Json<HarnessesQuery>| {
                    let host = previews.host();
                    async move {
                        let Some(host) = host else {
                            return (
                                StatusCode::SERVICE_UNAVAILABLE,
                                Json(json!({ "error": "the test extension has no Host yet" })),
                            )
                                .into_response();
                        };
                        match host.pipeline_harnesses(&actor, query).await {
                            Ok(read) => Json(read).into_response(),
                            Err(unread) => (
                                StatusCode::from_u16(unread.status)
                                    .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                                Json(json!({ "error": unread.message })),
                            )
                                .into_response(),
                        }
                    }
                },
            ),
        )
        .route(
            "/runs/{id}/merge",
            get(move |Path(id): Path<String>| {
                let host = merges.host();
                async move {
                    let Some(host) = host else {
                        return (
                            StatusCode::SERVICE_UNAVAILABLE,
                            Json(json!({ "error": "the test extension has no Host yet" })),
                        )
                            .into_response();
                    };
                    Json(json!({ "merge": host.run_merge_state(&id).await })).into_response()
                }
            }),
        )
        .route(
            "/runs/{id}/view",
            get(move |Path(id): Path<String>| {
                let host = creation.host();
                async move {
                    let Some(host) = host else {
                        return (
                            StatusCode::SERVICE_UNAVAILABLE,
                            Json(json!({ "error": "the test extension has no Host yet" })),
                        )
                            .into_response();
                    };
                    let presences = host.presences(&id);
                    let names = host.run_names(&id);
                    let cost = host.run_cost(&id).await;
                    let project = host.run_project(&id);
                    let worktree = host.run_worktree(&id);
                    Json(json!({
                        "presences": presences,
                        "cost": cost,
                        "project": project,
                        "names": names,
                        "worktree": worktree
                    }))
                    .into_response()
                }
            }),
        )
        .route("/act-as", get(act_as))
}

/// The browser is now `actor` (an id of letters, digits, `-` or `_`).
async fn act_as(Query(ActAs { actor }): Query<ActAs>) -> Response {
    let valid = !actor.is_empty()
        && actor
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return (
            StatusCode::BAD_REQUEST,
            "an actor id is letters, digits, - or _",
        )
            .into_response();
    }
    (
        StatusCode::SEE_OTHER,
        [
            (
                header::SET_COOKIE,
                format!("{ACTOR_COOKIE}={actor}; Path=/; SameSite=Lax"),
            ),
            (header::LOCATION, "/".to_string()),
        ],
    )
        .into_response()
}

/// The Actor id the request's [`ACTOR_COOKIE`] names.
pub fn actor_of_cookie(request: &RequestParts) -> Option<String> {
    request
        .headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == ACTOR_COOKIE && !value.is_empty())
        .map(|(_, value)| value.to_string())
}
