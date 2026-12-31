//! The caps a bounded region applies on a Run: the live override of the operator,
//! else what the pipeline declares.

use std::borrow::Cow;

use super::*;
use pdo_pipeline::domain::pipeline::LoopRegion;

/// The bounded region's **effective** iteration cap: the live override if the
/// operator changed it in flight (`set_region_max_iter`, `bump_region`), else the
/// declared `max_iter` resolved from the pipeline. Read the override off
/// `run_state` (folded from the append-only log), never the YAML: that makes the
/// raise uniform across a literal and a `$var` cap, and durable across a reopen.
pub fn effective_region_max_iter(
    run_state: &RunState,
    region: &LoopRegion,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> i64 {
    run_state
        .region_max_iter_overrides
        .get(region.id.as_str())
        .copied()
        .unwrap_or_else(|| {
            crate::domain::loop_region::resolve_region_max_iter(region, resolved_vars)
        })
}

/// The last lap the members of `region` may run: its cap, or the lap in progress
/// when the cap was lowered under it, or a Retry opened it past the cap. A lap that
/// started goes to its end; the cap holds back the next one. The loop itself opened
/// that lap: a node started by hand past it opens none.
pub(super) fn last_lap_to_run(
    pipeline: &PipelineDef,
    run_state: &RunState,
    region: &LoopRegion,
    vars: &HashMap<String, serde_yaml::Value>,
) -> i64 {
    let opened = run_state.loop_states.get(region.id.as_str());
    let opened = opened.map_or(1, |ls| ls.current_iter);
    let started = opened.min(lap_in_progress(pipeline, run_state, region));
    effective_region_max_iter(run_state, region, vars).max(started)
}

/// The bounded region's **effective** cost cap (ADR draft
/// plafond-de-cout-de-boucle): the live `set_region_max_cost` override first,
/// read off `run_state` (folded from the append-only log), so it beats a
/// literal and a `$var` cap alike and survives a reopen; an override of `null`
/// means the cap was removed. Else the declared `max_cost_usd`, resolved
/// against the Run's variables. `None` = no cap, also for a cap that does not
/// resolve: the launch refuses those, so this only guards a hand-edited
/// snapshot, and parking a Run on a value it cannot read would be worse. A
/// `collection` is never capped, whatever the log says.
pub fn effective_region_max_cost(
    run_state: &RunState,
    region: &LoopRegion,
    resolved_vars: &HashMap<String, serde_yaml::Value>,
) -> Option<f64> {
    if region.kind != pdo_pipeline::domain::pipeline::LoopKind::Bounded {
        return None;
    }
    if let Some(over) = run_state.region_max_cost_overrides.get(region.id.as_str()) {
        return *over;
    }
    pdo_pipeline::domain::loops::resolve_region_max_cost(region, resolved_vars)
        .ok()
        .flatten()
}

/// Whether a bounded region has a cost cap at all, before its `$var` is
/// resolved: the live override when there is one (`null`: removed), else its
/// declared `max_cost_usd`. What decides if the scheduler needs the Coût de
/// boucle as an input.
pub fn region_has_cost_cap(run_state: &RunState, region: &LoopRegion) -> bool {
    region.kind == pdo_pipeline::domain::pipeline::LoopKind::Bounded
        && match run_state.region_max_cost_overrides.get(region.id.as_str()) {
            Some(over) => over.is_some(),
            None => region.max_cost_usd.is_some(),
        }
}

/// The variables the edges of `region`'s members read, `when:` and `reason:`:
/// `vars`, where the one its `max_iter` names is the cap in force. A condition that
/// names it too (`max_iter: $laps`, `iter: { gte: $laps }`) then holds at the last
/// lap, not at the one the pipeline declared. Only for these edges: another region may read the same variable.
pub(super) fn vars_under_cap<'a>(
    run_state: &RunState,
    region: &LoopRegion,
    vars: &'a HashMap<String, serde_yaml::Value>,
) -> Cow<'a, HashMap<String, serde_yaml::Value>> {
    let changed = run_state.region_max_iter_overrides.contains_key(&region.id);
    let declared = region.max_iter.as_ref().and_then(|m| m.as_str());
    let Some(name) = declared
        .and_then(|d| d.strip_prefix('$'))
        .filter(|_| changed)
    else {
        return Cow::Borrowed(vars);
    };
    // A cap lowered under the lap in progress does not make a lap already over the
    // last one: its exit would start what follows the loop beside this lap. That lap
    // is open and a member runs it: one started by hand past it opens none.
    let members = region.members.iter().filter_map(|m| run_state.nodes.get(m));
    let run = members.map(|n| n.iter).max().unwrap_or(0);
    let open = run_state.loop_states.get(&region.id);
    let reached = run.min(open.map_or(1, |ls| ls.current_iter));
    let cap = effective_region_max_iter(run_state, region, vars).max(reached);
    let mut in_force = vars.clone();
    in_force.insert(name.to_string(), cap.into());
    Cow::Owned(in_force)
}

/// The variables `source`'s edges read: [`vars_under_cap`] of its
/// bounded region, `vars` outside one.
pub(crate) fn vars_read_by<'a>(
    pipeline: &PipelineDef,
    run_state: &RunState,
    source: &str,
    vars: &'a HashMap<String, serde_yaml::Value>,
) -> Cow<'a, HashMap<String, serde_yaml::Value>> {
    match crate::domain::loop_region::bounded_region_for_member(pipeline, source) {
        Some(region) => vars_under_cap(run_state, region, vars),
        None => Cow::Borrowed(vars),
    }
}
