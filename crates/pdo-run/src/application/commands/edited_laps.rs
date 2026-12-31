//! The number of laps of a loop, changed in « Edit for this run ».

use super::loops::{set_region_cap, CapKind};
use super::*;

/// Have the Run `run`, as it was before the save, play up to lap `max_iter` of the
/// loop `region_id`. A Run its routing parked may wait for these laps: they start at
/// once, as `set_region_max_iter` does, and its routing decides. Otherwise the file
/// says it all, but for a cap in the log (a Retry before the loop, laps given by
/// hand): it wins over the file, so it moves too.
pub(crate) async fn apply_edited_laps(
    state: &Arc<Runs>,
    run: &state::RunState,
    region_id: &str,
    max_iter: i64,
) -> Result<(), String> {
    let payload = serde_json::json!({
        "command": "set_region_max_iter",
        "region_id": region_id,
        "max_iter": max_iter,
        "cause": "pipeline_edit",
    });
    if run.is_parked_by_routing() {
        let set = set_region_cap(state, &run.run_id, region_id, payload, CapKind::Laps);
        let answer = Box::pin(set).await;
        return match answer.status().is_success() {
            true => Ok(()),
            false => Err(why_refused(answer).await),
        };
    }
    if !run.region_max_iter_overrides.contains_key(region_id) {
        return Ok(());
    }
    let moved = event::Event {
        id: None,
        run_id: run.run_id.clone(),
        ts: pdo_kernel::clock::now_iso(),
        kind: event::EventKind::CommandIssued,
        node_id: None,
        iter: None,
        payload: Some(payload),
    };
    let written = append_event(state, &moved).await;
    written.map(drop).map_err(|e| e.to_string())
}

/// The message of the command's refusal.
async fn why_refused(answer: Response) -> String {
    let status = answer.status();
    let bytes = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
    let text = String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned();
    let json: Option<serde_json::Value> = serde_json::from_str(&text).ok();
    let said = json.as_ref().and_then(|body| {
        let said = body.get("message").or_else(|| body.get("error"))?;
        said.as_str().map(String::from)
    });
    said.or(Some(text).filter(|t| !t.is_empty()))
        .unwrap_or_else(|| status.to_string())
}
