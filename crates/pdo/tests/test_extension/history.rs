//! The history of the Runs as the test extension reads it through its
//! `Host` (MT-3): the core's fixture for `Host::runs`, `Host::run_events` and
//! `Host::run_steering`, for the caller `identify` found.
//!
//! - `GET /ext/test/history/runs?from=<iso>&to=<iso>`: the Runs of the period,
//!   `[HistoricRun…]`;
//! - `GET /ext/test/history/runs/<id>/events`: `[RunEvent…]`;
//! - `GET /ext/test/history/runs/<id>/steering`: `[NodeSteering…]`;
//! - the same reads on its command line: `pdo ext test history runs <from>
//!   <to>`, `history events <id>`, `history steering <id>` (JSON on stdout).
//!
//! A refusal answers its status with `{"error": <message>}` (on the command
//! line, exit `1` and the message on stderr).

use pdo::extension_api::axum::extract::{Path, Query};
use pdo::extension_api::axum::http::StatusCode;
use pdo::extension_api::axum::response::{IntoResponse, Response};
use pdo::extension_api::axum::routing::get;
use pdo::extension_api::axum::{Extension, Json, Router};
use pdo::extension_api::{Actor, CliOutput, HistoryUnread, RunPeriod};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::creation::Creation;

#[derive(Deserialize)]
struct Period {
    from: String,
    to: String,
}

/// One read of the history, as the routes and the command line name it.
pub enum Read {
    Runs(RunPeriod),
    Events(String),
    Steering(String),
}

impl Read {
    /// The read `pdo ext test history <args…>` names.
    pub fn parse(args: &[&str]) -> Option<Self> {
        match args {
            ["runs", from, to] => Some(Self::Runs(RunPeriod::new(*from, *to))),
            ["events", run] => Some(Self::Events(run.to_string())),
            ["steering", run] => Some(Self::Steering(run.to_string())),
            _ => None,
        }
    }

    /// Its answer through the Host, as JSON.
    async fn answer(
        self,
        creation: &Creation,
        actor: &Actor,
    ) -> Result<serde_json::Value, HistoryUnread> {
        let Some(host) = creation.host() else {
            return Err(HistoryUnread::unavailable(
                "the test extension has no Host yet",
            ));
        };
        match self {
            Self::Runs(period) => host.runs(actor, period).await.map(to_json),
            Self::Events(run) => host.run_events(actor, &run).await.map(to_json),
            Self::Steering(run) => host.run_steering(actor, &run).await.map(to_json),
        }
    }

    /// Its answer on the command line: driven to its end from the blocking
    /// thread `run_cli` is called on.
    pub fn cli(self, creation: &Creation, actor: &Actor) -> CliOutput {
        let answer = tokio::runtime::Handle::current().block_on(self.answer(creation, actor));
        match answer {
            Ok(json) => CliOutput::success(format!("{json:#}\n")),
            Err(unread) => {
                CliOutput::failure(1, format!("{} ({})\n", unread.message, unread.status))
            }
        }
    }
}

fn to_json(value: impl Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}

async fn respond(read: Read, creation: Creation, actor: Actor) -> Response {
    match read.answer(&creation, &actor).await {
        Ok(json) => Json(json).into_response(),
        Err(unread) => (
            StatusCode::from_u16(unread.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(json!({ "error": unread.message })),
        )
            .into_response(),
    }
}

pub(super) fn routes(creation: Creation) -> Router {
    let (runs, events, steering) = (creation.clone(), creation.clone(), creation);
    Router::new()
        .route(
            "/history/runs",
            get(
                move |Extension(actor): Extension<Actor>, Query(period): Query<Period>| {
                    let read = Read::Runs(RunPeriod::new(period.from, period.to));
                    respond(read, runs.clone(), actor)
                },
            ),
        )
        .route(
            "/history/runs/{id}/events",
            get(
                move |Extension(actor): Extension<Actor>, Path(id): Path<String>| {
                    respond(Read::Events(id), events.clone(), actor)
                },
            ),
        )
        .route(
            "/history/runs/{id}/steering",
            get(
                move |Extension(actor): Extension<Actor>, Path(id): Path<String>| {
                    respond(Read::Steering(id), steering.clone(), actor)
                },
            ),
        )
}
