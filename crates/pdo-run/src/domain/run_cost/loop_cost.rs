//! The **Coût de boucle** (CONTEXT.md): what each loop region's member nodes
//! cost since the loop's last entry, folded from the very contributions the
//! Run total and the node costs sum (ADR-0058), so the three figures can never
//! diverge. Pure: the breakdown and the event log in, one [`LoopCost`] per
//! region out. Derived on read, never persisted (ADR-0022/0029).

use std::collections::{BTreeSet, HashMap};

use pdo_pipeline::domain::pipeline::{LoopKind, LoopRegion};

use super::{CostScope, RunCostBreakdown};
use crate::domain::event::{Event, EventKind};
use crate::domain::state::{LoopCost, LoopMemberCost};

/// Index of the event that opened the **current window** of a loop region: the
/// loop's iteration counter last going back to 1. A bounded region's counter
/// rides `LoopIterStarted`; a collection's entry is `CollectionStarted`. The
/// Run's first entry opens the window at the very start of the log, so lap-1
/// executions logged before a first `LoopIterStarted` still count; a later
/// entry whose counter went *back* (a re-entry of the loop), or a relance de
/// boucle (`relap_from`), opens a fresh window. A repeated `iter` (a
/// re-emitted lap) is not a re-entry.
pub(crate) fn loop_window_start(events: &[Event], region: &LoopRegion) -> usize {
    let mut start = 0;
    let mut previous: Option<i64> = None;
    for (index, event) in events.iter().enumerate() {
        let Some(payload) = event.payload.as_ref() else {
            continue;
        };
        let iter = match (region.kind, &event.kind) {
            (LoopKind::Bounded, EventKind::LoopIterStarted)
                if payload.get("loop_node_id").and_then(|v| v.as_str())
                    == Some(region.id.as_str()) =>
            {
                payload.get("iter").and_then(|v| v.as_i64()).unwrap_or(1)
            }
            (LoopKind::Collection, EventKind::CollectionStarted)
                if payload.get("region_id").and_then(|v| v.as_str())
                    == Some(region.id.as_str()) =>
            {
                1
            }
            _ => continue,
        };
        // A relance de boucle (a Retry upstream, `loop_relap`) opens a new span
        // of the declared laps: its cost starts again too.
        let relap = payload.get("relap_from").is_some();
        let reentry = match (region.kind, previous) {
            (_, None) => relap,
            (LoopKind::Bounded, Some(previous)) => iter < previous || relap,
            // Every `CollectionStarted` after the first is a fresh fan-out.
            (LoopKind::Collection, Some(_)) => true,
        };
        if reentry {
            start = index;
        }
        previous = Some(iter);
    }
    start
}

/// The **Coût de boucle** of every loop region. A region counts the executions
/// of its **member** nodes (sub-agents ride their parent's contribution) that
/// started inside its current window ([`loop_window_start`]); a node member of
/// two regions counts in both. An unreadable member execution keeps the known
/// part and flags `partial`, never a `$0` for the unknown. A region with no
/// member execution in its window yet is absent. `cap_usd` is left `None`: the
/// caller, which knows the Run's variables, sets the effective cap.
pub fn loop_costs(
    breakdown: &RunCostBreakdown,
    events: &[Event],
    regions: &[LoopRegion],
) -> HashMap<String, LoopCost> {
    let mut out = HashMap::new();
    for region in regions {
        let start = loop_window_start(events, region);
        let mut members: Vec<LoopMemberCost> = Vec::new();
        let mut usd: Option<f64> = None;
        let mut exact = true;
        let mut partial = false;
        let mut unpriced = BTreeSet::new();
        let mut reasons = BTreeSet::new();
        let mut executions = 0;
        let mut readable = 0;
        for member in &region.members {
            let mut share = LoopMemberCost {
                node_id: member.clone(),
                usd: None,
                estimated: false,
                partial: false,
                executions: 0,
            };
            let mut share_exact = true;
            for contribution in breakdown.contributions.iter().filter(|c| {
                c.scope == CostScope::Node
                    && c.node_id.as_deref() == Some(member.as_str())
                    && c.started_event.is_some_and(|at| at >= start)
            }) {
                share.executions += contribution.executions;
                executions += contribution.executions;
                readable += contribution.readable_executions;
                unpriced.extend(contribution.unpriced_models.iter().cloned());
                reasons.extend(contribution.unavailable_reasons.iter().cloned());
                match contribution.usd {
                    Some(amount) => {
                        share.usd = Some(share.usd.unwrap_or_default() + amount);
                        usd = Some(usd.unwrap_or_default() + amount);
                        exact &= contribution.reported_in_usd;
                        share_exact &= contribution.reported_in_usd;
                        share.partial |= contribution.partial;
                    }
                    None => share.partial = true,
                }
            }
            share.estimated = share.usd.is_some() && !share_exact;
            partial |= share.partial;
            if share.executions > 0 {
                members.push(share);
            }
        }
        if executions == 0 {
            continue;
        }
        out.insert(
            region.id.clone(),
            LoopCost {
                usd,
                estimated: usd.is_some() && !exact,
                partial: partial && usd.is_some(),
                unpriced_models: unpriced.into_iter().collect(),
                unavailable_reasons: reasons.into_iter().collect(),
                executions,
                readable_executions: readable,
                members,
                cap_usd: None,
            },
        );
    }
    out
}
