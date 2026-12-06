//! What a spawn resolves before any side effect, frozen into `NodeStarted`:
//! the harness (ADR-0046, ADR-0057) and the skills actifs (ADR-0062).

use pdo_harness::agent_choice;
use tracing::warn;

use super::warnings::*;
use super::*;
use crate::domain::event;
use pdo_pipeline::domain::pipeline;

use super::guards::Loaded;

/// The agentic combination the node launches on, with the tier that supplied
/// it; `None` for a `script` node.
pub(super) async fn harness(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    loaded: &Loaded,
) -> Option<agent_choice::Resolved> {
    let run_id = spawn_ctx.run_id;
    let projected = loaded.as_ref().map(|(_, s)| s);
    // #550/ADR-0046: resolve the harness ONCE, here — before any side effect — so
    // its result freezes into `NodeStarted` and is re-posed at resume (ADR-0007).
    // A `script` node launches no agent (ADR-0017), so it resolves no harness. The
    // binary fail-fast runs BEFORE the sub-worktree is created and BEFORE the
    // reservation span, so a missing harness leaves no orphan and writes no spawn
    // event (AC #10 / ADR-0037: never a 2xx for a spawn that did not happen).
    if node.node_type == pipeline::NodeType::Script {
        return None;
    }
    // #552/ADR-0046: the Projet tier is the Projet the Run was launched in
    // (ADR-0087). CORE-381: the Acteur tier is the Défaut of the Run's author
    // (its Créateur, or the Dernier éditeur of the Trigger that fired it), read
    // live: a change reaches the nodes not yet started, never a started one.
    // The profiles snapshot is taken ONCE (ADR-0057 ¶4).
    let coarse = crate::application::agent_chain::CoarseTiers::read(
        deps.runs,
        projected.and_then(|s| s.project_id.as_deref()),
        projected.and_then(crate::application::agent_chain::author_of),
    )
    .await;
    let tiers = agent_choice::Tiers {
        node_choice: node.agent_choice.as_ref(),
        node_pin: node.pin_harness.as_deref(),
        node_harnesses: Some(&node.harnesses),
        // #551: the Run tier — the harness frozen in this Run's `RunStarted`.
        // A pinned node still ignores it; a free node follows it (ADR-0046).
        run_choice: projected.and_then(|s| s.agent_choice.as_ref()),
        run_harness: projected.and_then(|s| s.harness.as_deref()),
        ..coarse.tiers()
    };
    let resolved = coarse.resolve(&tiers);
    for warning in &resolved.warnings {
        warn_missing_agent_profile_once(run_id, warning);
    }
    Some(resolved)
}

/// The skills actifs of this NodeRun; `None` for a `script` node.
pub(super) async fn skills(
    deps: SpawnDeps<'_>,
    spawn_ctx: &SpawnContext<'_>,
    node: &pipeline::NodeDef,
    loaded: &Loaded,
) -> Option<pdo_skill::domain::selection::ResolvedSkills> {
    let run_id = spawn_ctx.run_id;
    let projected = loaded.as_ref().map(|(_, s)| s);
    // #669 / ADR-0062: the **skills actifs** of this NodeRun — the strict
    // additive union of the four tiers, resolved HERE at spawn like the harness
    // (ADR-0046 sharing: editing a tier reaches a node not yet launched, never a
    // live one). The Run tier is the list FROZEN on `RunStarted`; the Projet and
    // instance tiers are read fresh, the Projet being the Run's (ADR-0087); the Node tier is the document's `skills`. The bank snapshot is taken
    // ONCE so every id resolves against the same point in time. A DB error
    // degrades a tier to empty — a skill lookup never fails a spawn. A `script`
    // node carries none (refused at parse) and launches no agent: `None`.
    //
    // #672: the instance + Projet + Run tiers come from the selection FROZEN on
    // `RunStarted` (ids AND names — the delivered folder is named after the frozen
    // name, so a rename in the bank after the Run started never delivers the same
    // skill twice under two names). Only the Node tier is read from the document
    // here. A Run created before #672 has no frozen base: its outer tiers are read
    // fresh, as #669 did.
    let resolved_skills = if node.node_type == pipeline::NodeType::Script {
        None
    } else {
        let frozen_base = loaded.as_ref().and_then(|(events, _)| {
            events
                .iter()
                .find(|e| e.kind == event::EventKind::RunStarted)
                .and_then(|e| e.payload.as_ref())
                .and_then(pdo_skill::domain::delivery::FrozenRunSkills::from_run_started)
        });
        let mut bank = deps.skills.bank_names().await;
        let (instance_skills, project_skills, run_skills): (
            Vec<pdo_skill::domain::selection::SkillRef>,
            Vec<pdo_skill::domain::selection::SkillRef>,
            Vec<pdo_skill::domain::selection::SkillRef>,
        ) = match &frozen_base {
            Some(base) => {
                let mut by_tier = (Vec::new(), Vec::new(), Vec::new());
                // Known skills pin their frozen name in the bank map; the ids the bank
                // had already lost at create are re-posed in their tiers WITHOUT a
                // bank entry, so `resolve` reports them missing again on this node.
                let frozen_refs = base
                    .skills
                    .iter()
                    .map(|s| {
                        bank.insert(s.id.clone(), s.name.clone());
                        (s.id.clone(), s.name.clone(), s.tiers.clone())
                    })
                    .chain(
                        base.missing
                            .iter()
                            .map(|m| (m.id.clone(), m.name.clone(), m.tiers.clone())),
                    );
                for (id, name, tiers) in frozen_refs {
                    let sref = pdo_skill::domain::selection::SkillRef { id, name };
                    for tier in &tiers {
                        match tier {
                            pdo_skill::domain::selection::SkillTier::Instance => {
                                by_tier.0.push(sref.clone())
                            }
                            pdo_skill::domain::selection::SkillTier::Project => {
                                by_tier.1.push(sref.clone())
                            }
                            pdo_skill::domain::selection::SkillTier::Run => {
                                by_tier.2.push(sref.clone())
                            }
                            pdo_skill::domain::selection::SkillTier::Node => {}
                        }
                    }
                }
                by_tier
            }
            None => {
                let project = projected.and_then(|s| s.project_id.as_deref());
                let project_skills = match crate::application::node::project_tiers::project_skills(
                    deps.runs, project,
                )
                .await
                {
                    Ok(skills) => skills,
                    Err(e) => {
                        warn!("project skills lookup failed for {project:?}: {e}");
                        Vec::new()
                    }
                };
                let instance_skills = deps
                    .runs
                    .settings
                    .defaults()
                    .await
                    .map(|c| c.skills)
                    .unwrap_or_default();
                (
                    instance_skills,
                    project_skills,
                    projected.map(|s| s.skills.clone()).unwrap_or_default(),
                )
            }
        };
        let tiers = pdo_skill::domain::selection::SkillTiers {
            instance: Some(&instance_skills),
            project: Some(&project_skills),
            run: Some(&run_skills),
            node: Some(&node.skills),
        };
        let resolved = pdo_skill::domain::selection::resolve(&tiers, &bank);
        for missing in &resolved.missing {
            warn_missing_skill_once(run_id, missing);
        }
        // CORE-467: the skills PDO delivers to every agent node, no opt-in.
        let resolved = pdo_skill::domain::selection::with_always_delivered(
            resolved,
            pdo_skill::domain::seed::ALWAYS_DELIVERED,
            &bank,
        );
        Some(resolved)
    };
    resolved_skills
}
