//! The step of the start primitive that can refuse it: where the NodeRun
//! works, with the skills of its agent.

use std::path::PathBuf;

use pdo_pipeline::domain::pipeline;
use pdo_skill::domain::delivery::SkippedSkill;
use pdo_workspace::domain::provisioning::{ProvisioningPlan, ProvisioningRules};
use pdo_workspace::domain::worktree_layout::{sub_worktree_branch, sub_worktree_in};

use super::StartNodeParams;

/// The Run's own folder: the parent of its shared tree (CORE-383).
fn run_dir_of_tree(tree: &std::path::Path) -> &std::path::Path {
    tree.parent().unwrap_or(tree)
}

/// The tree a NodeRun works in, ready for its session.
pub(super) struct WorkingDir {
    pub(super) path: PathBuf,
    /// The commit its sub-worktree was cut from (ADR-0036).
    pub(super) base_sha: Option<String>,
    pub(super) provisioning: ProvisioningRules,
    /// What the provisioning wrote into its sub-worktree.
    pub(super) provisioning_plan: Option<ProvisioningPlan>,
    /// The sub-worktree and its branch, when this start made them.
    pub(super) created: Option<(PathBuf, String)>,
    /// The skills of its agent the delivery had to skip.
    pub(super) skipped_skills: Vec<SkippedSkill>,
}

/// Where the NodeRun works: its sub-worktree, ensured and provisioned, or the
/// Run's worktree, the skills of its agent delivered; the reason otherwise.
pub(super) fn prepare_working_dir(
    params: &StartNodeParams<'_>,
    node: &pipeline::NodeDef,
    has_sub_worktree: bool,
) -> Result<WorkingDir, String> {
    // ADR-0036: the commit the sub-worktree was cut from, recorded on
    // `NodeStarted` below. Without it a merge-back conflict on this iteration can
    // never be resolved in the node's favour. Record it on this path too, not just
    // in `node_spawn`.
    let mut spawn_base_sha: Option<String> = None;
    let mut provisioning_plan = None;
    // Reaped should the delivery of the skills, or the launch, fail.
    let mut created: Option<(PathBuf, String)> = None;
    let node_provisioning = if has_sub_worktree {
        match crate::application::node::launch::node_rules_from_pipeline(
            params.pipeline_path,
            &node.id,
        ) {
            Ok(rules) => rules,
            Err(e) => {
                return Err(format!(
                    "provisioning failed for {}: {e:#}; no node was spawned",
                    node.id
                ));
            }
        }
    } else {
        pdo_workspace::domain::provisioning::ProvisioningRules::default()
    };
    let working_dir = if has_sub_worktree {
        let sub_wt_dir = sub_worktree_in(
            run_dir_of_tree(params.worktree_dir),
            params.node_id,
            params.iter,
        );
        let sub_branch = sub_worktree_branch(params.run_id, params.node_id, params.iter);
        let pipeline_branch = format!("pdo/run-{}", params.run_id);

        // No `previous_base_sha` to carry: `has_node_started_event` above already
        // returned `AlreadyDone` for any started iteration, so the `Reusable` arm
        // is unreachable here — this site only creates or recycles.
        match params.runner.ensure_sub_worktree(
            params.repo_root,
            &sub_wt_dir,
            &sub_branch,
            &pipeline_branch,
            None,
        ) {
            Ok(ensured) => {
                spawn_base_sha = ensured.base_sha;
                if ensured.created {
                    match params.runner.provision_node_worktree(
                        params.repo_root,
                        &sub_wt_dir,
                        &params.run_state.provisioning_rules,
                        &node_provisioning,
                        &pipeline_branch,
                    ) {
                        Ok(plan) => provisioning_plan = Some(plan),
                        Err(e) => {
                            params.runner.reap_orphan_sub_worktree(
                                params.repo_root,
                                &sub_wt_dir,
                                &sub_branch,
                            );
                            return Err(format!(
                                "provisioning failed for {}: {e:#}; no node was spawned",
                                node.id
                            ));
                        }
                    }
                    created = Some((sub_wt_dir.clone(), sub_branch));
                }
            }
            Err(e) => {
                return Err(format!("failed to ensure sub-worktree: {e:#}"));
            }
        }
        sub_wt_dir
    } else {
        params.worktree_dir.to_path_buf()
    };
    let skipped_skills = crate::application::node::spawn::deliver_skills(
        params.skills,
        params.run_id,
        run_dir_of_tree(params.worktree_dir),
        &node.id,
        &working_dir,
        params.agent.as_ref(),
    )
    .inspect_err(|_| {
        if let Some((dir, branch)) = &created {
            params
                .runner
                .reap_orphan_sub_worktree(params.repo_root, dir, branch);
        }
    })?;
    Ok(WorkingDir {
        path: working_dir,
        base_sha: spawn_base_sha,
        provisioning: node_provisioning,
        provisioning_plan,
        created,
        skipped_skills,
    })
}
