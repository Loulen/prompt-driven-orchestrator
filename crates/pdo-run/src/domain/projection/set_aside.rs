//! The Mise de côté and the Reprise of a Run (ADR-0133), as its journal
//! tells them: `RunSetAside`, then `RunResumeAsked`, `RunResumeWaits`,
//! `RunResuming`, `RunResumeRefused`, and `RunResumeDone`. Inert on a Run
//! that ended.

use crate::domain::event::{Event, EventKind};
use crate::domain::state::{KeptAnswer, LastResume, RunState, SetAside, SetAsidePhase};

fn text(event: &Event, key: &str) -> Option<String> {
    event.payload.as_ref()?.get(key)?.as_str().map(String::from)
}

pub(super) fn apply(state: &mut RunState, event: &Event) {
    if state.status.is_terminal() {
        return;
    }
    if event.kind == EventKind::RunSetAside {
        set_aside(state, event);
        return;
    }
    let Some(aside) = state.affectation.set_aside.as_mut() else {
        return;
    };
    match event.kind {
        EventKind::RunResumeAsked => {
            aside
                .resume_asked_at
                .get_or_insert_with(|| event.ts.clone());
            if aside.phase == SetAsidePhase::SetAside {
                aside.refusal = None;
            }
            let answer = event.payload.as_ref().and_then(|p| p.get("answer"));
            if let Some(answer) = answer.and_then(|a| serde_json::from_value(a.clone()).ok()) {
                aside.keep(answer);
            }
        }
        EventKind::RunResumeWaits => {
            aside.phase = SetAsidePhase::Waiting;
            aside.waits_because = text(event, "reason");
        }
        EventKind::RunResuming => {
            aside.phase = SetAsidePhase::Resuming;
            aside.waits_because = None;
            aside.resuming_on = text(event, "runner_name").or_else(|| text(event, "runner"));
        }
        EventKind::RunResumeRefused => {
            aside.phase = SetAsidePhase::SetAside;
            aside.resuming_on = None;
            aside.waits_because = None;
            aside.resume_asked_at = None;
            aside.refusal = text(event, "reason");
        }
        EventKind::RunResumeDone => resume_done(state, event),
        _ => {}
    }
}

fn set_aside(state: &mut RunState, event: &Event) {
    let nodes: Vec<(String, i64, bool)> = event
        .payload
        .as_ref()
        .and_then(|p| p.get("nodes"))
        .and_then(|n| n.as_array())
        .map(|nodes| {
            nodes
                .iter()
                .filter_map(|n| {
                    let id = n.get("node_id")?.as_str()?.to_string();
                    let iter = n.get("iter").and_then(|i| i.as_i64()).unwrap_or(1);
                    let cut = n.get("cut").and_then(|c| c.as_bool()).unwrap_or(false);
                    Some((id, iter, cut))
                })
                .collect()
        })
        .unwrap_or_default();
    let mut cut_nodes = Vec::new();
    for (node_id, iter, cut) in &nodes {
        if let Some(node) = state.nodes.get_mut(node_id) {
            use crate::domain::state::NodeStatus;
            // Only a lap still waiting, or cut at work by a Drain: one an
            // answer resumed meanwhile is not set aside, whatever its
            // session became. One of them sets its node aside.
            let expected = match cut {
                true => NodeStatus::Running,
                false => NodeStatus::AwaitingUser,
            };
            let held = node
                .laps_at_work()
                .iter()
                .any(|lap| lap.iter == *iter && lap.status == expected);
            node.set_aside |= held;
            if held && *cut && !cut_nodes.contains(node_id) {
                cut_nodes.push(node_id.clone());
            }
        }
    }
    state.affectation.set_aside = Some(Box::new(SetAside {
        since: event.ts.clone(),
        runner: text(event, "runner"),
        runner_name: text(event, "runner_name"),
        phase: SetAsidePhase::SetAside,
        no_repo: state.place.no_repo,
        resume_asked_at: None,
        resuming_on: None,
        answers: Vec::<KeptAnswer>::new(),
        refusal: None,
        queue_rank: None,
        cut: cut_nodes,
        waits_because: None,
    }));
    // Its place is given back: on no Runner until its Reprise.
    state.affectation.runner = None;
    state.affectation.runner_name = None;
    state.affectation.runner_workspace = None;
}

fn resume_done(state: &mut RunState, event: &Event) {
    let Some(aside) = state.affectation.set_aside.take() else {
        return;
    };
    for node in state.nodes.values_mut() {
        node.set_aside = false;
    }
    let nodes: Vec<String> = event
        .payload
        .as_ref()
        .and_then(|p| p.get("nodes"))
        .and_then(|n| serde_json::from_value(n.clone()).ok())
        .unwrap_or_default();
    state.affectation.last_resume = Some(Box::new(LastResume {
        at: event.ts.clone(),
        runner_name: text(event, "runner_name").or_else(|| text(event, "runner")),
        from_name: aside.runner_name.or(aside.runner),
        took_ms: event
            .payload
            .as_ref()
            .and_then(|p| p.get("took_ms"))
            .and_then(|v| v.as_u64()),
        nodes,
        folder_empty: event
            .payload
            .as_ref()
            .and_then(|p| p.get("folder_empty"))
            .and_then(|v| v.as_bool())
            == Some(true),
    }));
}

/// A node set aside that leaves its wait (stopped, interrupted, resumed)
/// is no longer set aside.
pub(super) fn settle(state: &mut RunState, event: &Event) {
    let node = event
        .node_id
        .as_deref()
        .and_then(|id| state.nodes.get_mut(id));
    if let Some(node) = node {
        if node.status != crate::domain::state::NodeStatus::AwaitingUser {
            node.set_aside = false;
        }
    }
}

/// A Run that ends is no longer set aside: a reopen starts it as any other.
pub(super) fn end_with_run(state: &mut RunState) {
    if state.status.is_terminal() && state.affectation.set_aside.take().is_some() {
        for node in state.nodes.values_mut() {
            node.set_aside = false;
        }
    }
}
