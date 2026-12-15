//! `mark_node_done`: the Pipeline Manager completes a node in its agent's place.

use super::*;

pub(super) async fn mark_node_done(
    state: Arc<Runs>,
    run_id: String,
    node_id: String,
    iter: i64,
) -> Response {
    // NOT `load_projected`, which would 404 on an unstarted run: this arm
    // needs the `Option<RunState>` itself, so `None` maps to `Allow` and
    // falls back on a synthetic empty `RunState`.
    let events = match load_events(&state, &run_id).await {
        Ok(e) => e,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("error: {e}") })),
            )
                .into_response();
        }
    };
    let run_state = projection::project(&events);

    // ADR-0049: completing a node on a terminal (or incident-parked) Run
    // embeds the re-open, so the completion lands on a live Run instead of
    // the guard's "resume the run first" 409. The re-open is written only
    // once the completion is sure to land (CORE-405): the guard, the output
    // validation and the delivery all read its **preview**, so a refusal —
    // a push the remote refuses, say — leaves the Run as it was instead of
    // `running` with no node live.
    let (run_state, needs_reopen) = match run_state {
        Some(rs) => {
            // A duplicate never re-opens the Run: answer its no-op first.
            if let Some(stop) =
                duplicate_completion_stop(&rs, "mark_node_done", &run_id, &node_id, iter)
            {
                return stop.into_response();
            }
            let needs_reopen =
                crate::application::reopen::needs_reopen(&rs).then(|| Box::new(rs.clone()));
            let preview = crate::application::reopen::preview_reopen(&events, rs);
            (Some(preview), needs_reopen)
        }
        None => (None, None),
    };

    // Validate against the projected state BEFORE any side effect (output
    // validation, append, downstream dispatch) — the same pure decision as
    // `node_done` and `node_skip`. The typed stop keeps a legal duplicate a
    // `200` while a reject becomes `409 {"error":"completion_rejected",…}`.
    // The invariant cannot live on `CompletionAttempt`: this arm never
    // builds one, and it is the whole UI path.
    if let Some(stop) = completion_head_gate(
        run_advance::evaluate_mark_done_head(run_state.as_ref(), &run_id, &node_id, iter),
        "mark_node_done",
        &run_id,
        &node_id,
        iter,
    ) {
        return stop.into_response();
    }

    let empty_run_state = state::RunState::new(run_id.clone(), String::new());
    let rs_ref = run_state.as_ref().unwrap_or(&empty_run_state);
    let pipeline_path = resolve_run_pipeline_path(&state, rs_ref);
    let worktree_dir = crate::application::paths::run_worktree(&state, rs_ref);
    let artifacts_dir = worktree_dir.join(".pdo").join("artifacts");

    // The shared chokepoint (#490). Both surfaces project the refusal
    // through the same single function, which is what makes "a refusal is
    // never a 2xx" cover `POST /commands` too.
    if let Some(refusal) = check_output_validation_with_retry(
        &state,
        &pipeline_path,
        &node_id,
        iter,
        &artifacts_dir,
        &run_id,
        rs_ref,
    )
    .await
    {
        return crate::adapters::http::verdicts::refusal_response(&refusal);
    }

    // #654 / ADR-0060: the manual completion delivers like every other
    // one. Pre-#654 this arm ran neither the merge-back nor any
    // worktree check, so an interactive node marked complete from the UI
    // left its sub-worktree stranded and its shared-worktree edits
    // uncommitted — the asymmetry ADR-0035 recorded as an accepted limit
    // and this ticket removes. Same single operation, same events, before
    // the terminal append and therefore before the downstream spawn — and
    // after the output validation, so a mark-done refused on its outputs
    // leaves no commit and no `NodeDelivered` behind.
    // CORE-383: a Run sans dépôt has no branch to deliver onto. CORE-527: a
    // node marked done while `waiting`, before it ever started, did no work
    // and has no sub-worktree: nothing to deliver either.
    let never_started = rs_ref.nodes.get(&node_id).is_some_and(|n| {
        n.status == state::NodeStatus::Waiting && !n.iterations.iter().any(|i| i.iter == iter)
    });
    let delivered = if rs_ref.place.no_repo || never_started {
        Ok(None)
    } else {
        // Boxed: the delivery future is large, and the HTTP layers above this
        // handler (CORE-516's compression, outermost) leave a debug build's
        // stack little room for it.
        Box::pin(crate::application::complete_node::deliver_node_run(
            &state,
            &events,
            rs_ref,
            &worktree_dir,
            &run_id,
            &node_id,
            iter,
        ))
        .await
    };
    let ended = match delivered {
        Ok(ended) => ended,
        Err(refusal) => return crate::adapters::http::verdicts::refusal_response(&refusal),
    };

    if let Some(rs) = needs_reopen {
        if let Err(e) =
            crate::application::reopen::embed_reopen_for_targeted_command(&state, &run_id, *rs)
                .await
        {
            crate::application::complete_node::release_delivery(&state, ended.as_ref());
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("error: {e}") })),
            )
                .into_response();
        }
    }

    let event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::NodeCompleted,
        node_id: Some(node_id.clone()),
        iter: Some(iter),
        payload: Some(serde_json::json!({ "source": state::MARK_NODE_DONE_SOURCE })),
    };

    if let Err(e) = append_event(&state, &event).await {
        crate::application::complete_node::release_delivery(&state, ended.as_ref());
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("error: {e}") })),
        )
            .into_response();
    }
    crate::application::complete_node::settle_delivery(&state, ended.as_ref());

    let cmd_event = event::Event {
        id: None,
        run_id: run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: Some(node_id.clone()),
        iter: Some(iter),
        payload: Some(serde_json::json!({
            "command": "mark_node_done",
            "node_id": node_id,
            "iter": iter,
        })),
    };
    if let Err(e) = append_event(&state, &cmd_event).await {
        error!("failed to append mark_node_done command event: {e}");
    }

    // A terminal transition reaps the node's session (snapshot, then kill),
    // like every other completion: a node marked done never keeps a live pane.
    // Before, only the agent's own completion reaped, so a node whose
    // `pdo complete` could not reach the daemon — a sandboxed one — and that a
    // human approved kept its session until the reaper's one-hour backstop.
    // Inline, not detached: this command never runs inside the session it kills.
    reap_node_session(
        &state,
        &crate::application::paths::run_dir(&state, rs_ref),
        &run_id,
        &node_id,
        iter,
        !rs_ref.sandbox.is_off(),
    );

    // Shared post-`NodeCompleted` tail, `SweepFirst`: advance the run +
    // re-drive throttled waiters, THEN fire this node's edges, then the
    // single completion gate. flag = true because the just-finished node was
    // interactive, so the run can still project `AwaitingUser` at the gate
    // and must still complete — unlike the other sites (flag = false).
    // Boxed for the same reason as the delivery above.
    Box::pin(run_advance::complete_node(
        &state,
        &run_id,
        &node_id,
        run_advance::CompletionOrder::SweepFirst,
        true,
    ))
    .await;

    info!("mark_node_done: node {node_id} in run {run_id}");
    (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response()
}
