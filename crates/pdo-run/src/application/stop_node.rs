//! `StopNode`: the canvas's Stop button.

use std::sync::Arc;

use axum::extract::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use tracing::{error, info};

use crate::application::events::append_event;
use crate::application::events::load_events;
use crate::application::gesture;
use crate::application::node::primitives as node_primitives;
use crate::application::node::reap::reap_node_session;
use crate::application::operations::on_node;
use crate::application::scheduler::node_completion::retry_waiting_nodes;
use crate::domain::{projection, state};
use crate::Runs;
use pdo_kernel::Actor;

/// `StopNode`: the operator stops a running node (the canvas's Stop button). The
/// node is `stopped`, never failed (ADR-0009).
#[derive(Debug, Clone)]
pub struct StopNode {
    pub run_id: String,
    pub node_id: String,
}

impl Runs {
    pub async fn stop_node(self: &Arc<Self>, actor: &Actor, command: StopNode) -> Response {
        let run_id = command.run_id.clone();
        gesture::by(actor, &run_id, self.stop_node_gesture(actor, command)).await
    }

    async fn stop_node_gesture(self: &Arc<Self>, actor: &Actor, command: StopNode) -> Response {
        let StopNode { run_id, node_id } = command;
        if let Err(denied) = self
            .authorize(actor, &on_node("stop", &run_id, &node_id))
            .await
        {
            return denied.into_response();
        }
        let state = self;

        let events = match load_events(state, &run_id).await {
            Ok(e) => e,
            Err(e) => {
                return (StatusCode::INTERNAL_SERVER_ERROR, format!("error: {e}")).into_response();
            }
        };
        let run_state = match projection::project(&events) {
            Some(s) => s,
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": "run not found" })),
                )
                    .into_response();
            }
        };

        let ns = match run_state.nodes.get(&node_id) {
            Some(ns) if ns.status == state::NodeStatus::Running => ns,
            Some(_) => {
                return (
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({ "error": "node is not running" })),
                )
                    .into_response();
            }
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({
                        "error": "node_not_found",
                        "node_id": node_id,
                        "message": format!("node '{node_id}' not found in run state"),
                    })),
                )
                    .into_response();
            }
        };

        let iter = ns.iter;

        // The stop is recorded before its session is touched (CORE-526): on a
        // provided Runner the kill waits for a launch in progress, and the
        // liveness sweep must not read the session dead meanwhile.
        let result = node_primitives::stop_node(&node_primitives::StopNodeParams {
            run_id: &run_id,
            node_id: &node_id,
            iter,
            reason: node_primitives::STOPPED_BY_USER,
        });
        for ev in &result.events {
            if let Err(e) = append_event(state, ev).await {
                error!("failed to append event: {e}");
            }
        }

        // Snapshot the pane BEFORE the session is killed, so the stopped node's
        // post-mortem pane survives; the reap kills it. No second kill: it would
        // stop every Tentative of the session's name, a same-lap Retry's too.
        let run_dir = crate::application::paths::run_dir(state, &run_state);
        reap_node_session(
            state,
            &run_dir,
            &run_id,
            &node_id,
            iter,
            !run_state.sandbox.is_off(),
        );

        // Stopping a running node freed its session slot.
        retry_waiting_nodes(state).await;
        // ADR-0086: it may have been the last started node a Run past `End`
        // waited for.
        let advance = state.begin_advance(&run_id).await;
        crate::application::scheduler::node_completion::reevaluate_end(state, &run_id).await;
        drop(advance);

        info!("node_stop: stopped {node_id} iter {iter} in run {run_id}");
        (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
    }
}
