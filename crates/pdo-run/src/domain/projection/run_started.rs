//! `RunStarted`: the Run's frozen snapshot (graph, sandbox, provisioning,
//! harness, skills, repositories…) lands in the projection.

use tracing::warn;

use super::support::entry_node_ids;
use crate::domain::event::{EdgeInfo, Event, NodeDefInfo};
use crate::domain::state::*;

pub(super) fn apply_run_started(state: &mut RunState, event: &Event) {
    state.started_at = Some(event.ts.clone());
    state.status = RunStatus::Running;
    if let Some(ref payload) = event.payload {
        if let Some(name) = payload.get("pipeline_name").and_then(|v| v.as_str()) {
            state.pipeline_name = name.to_string();
        }
        if let Some(run_name) = payload.get("name").and_then(|v| v.as_str()) {
            if !run_name.is_empty() {
                state.name = Some(run_name.to_string());
            }
        }
        // ADR-0086: written only when set, like the node options.
        state.wait_for_started_nodes = payload
            .get("wait_for_started_nodes")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if let Some(input) = payload.get("input").and_then(|v| v.as_str()) {
            state.input = Some(input.to_string());
        }
        if let Some(variables) = payload.get("variables").and_then(|v| v.as_object()) {
            state.variables = variables
                .iter()
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect();
        }
        if let Some(edges) = payload.get("edges") {
            if let Ok(parsed) = serde_json::from_value::<Vec<EdgeInfo>>(edges.clone()) {
                state.edges = parsed;
            }
        }
        if let Some(node_defs) = payload.get("node_defs") {
            if let Ok(parsed) = serde_json::from_value::<Vec<NodeDefInfo>>(node_defs.clone()) {
                state.node_defs = parsed;
            }
            if let Some(raw) = payload.get("provisioning_rules") {
                match serde_json::from_value::<Vec<pdo_workspace::domain::provisioning::ScopedRules>>(
                    raw.clone(),
                ) {
                    Ok(rules) => state.provisioning_rules = rules,
                    Err(e) => {
                        warn!("run_started carries unreadable provisioning_rules ({raw}): {e}")
                    }
                }
            }
        }
        if let Some(tr) = payload.get("target_repo").and_then(|v| v.as_str()) {
            state.target_repo = Some(tr.to_string());
        }
        // CORE-383: the frozen run dir (absent: the default one) and the Run
        // sans dépôt.
        if let Some(dir) = payload.get("run_dir").and_then(|v| v.as_str()) {
            state.place.run_dir = Some(dir.to_string());
        }
        if crate::application::paths::no_repo_of_started(payload) {
            state.place.no_repo = true;
        }
        // #465 (ADR-0042): the secondary repos, frozen (repo/alias/sha) at
        // Run start. Absent → the mono-repo default (empty), which is what
        // every historical run and every mono-repo create carries. A present-
        // but-unreadable value degrades to empty with a `warn!` (LOUD, never a
        // panic — this runs before the transition guard): losing the read-only
        // context is a soft failure, not a reason to fail the Run replay.
        match payload.get("target_repos") {
            None => {}
            Some(raw) => match serde_json::from_value::<Vec<RepoPin>>(raw.clone()) {
                Ok(pins) => state.target_repos = pins,
                Err(e) => warn!(
                    "run_started carries an unreadable `target_repos` value \
                     ({raw}): {e}; projecting an empty secondary list (the Run \
                     runs mono-repo)."
                ),
            },
        }
        super::sandbox::freeze(state, payload);
        if let Some(sb) = payload.get("source_branch").and_then(|v| v.as_str()) {
            state.source_branch = Some(sb.to_string());
        }
        // #804 (ADR-0070 §1): the reason a Trigger fire could not refresh the
        // remotes before cutting. Read field by field rather than through a
        // typed `from_value`, so a payload whose `kind` this binary does not
        // know still projects its prose — the Run must stay readable, and this
        // key drives a sentence, nothing else. An entry with no `message` has
        // nothing to say and is dropped rather than rendered empty.
        if let Some(raw) = payload.get("source_fetch_error") {
            let message = raw
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .trim()
                .to_string();
            if !message.is_empty() {
                state.source_fetch_error = Some(SourceFetchError {
                    kind: raw
                        .get("kind")
                        .and_then(|v| v.as_str())
                        .unwrap_or("failed")
                        .to_string(),
                    message,
                });
            }
        }
        // Entry by entry, so one this binary cannot read hides no other.
        if let Some(unread) = payload.get("unread_remotes").and_then(|v| v.as_array()) {
            state.unread_remotes = unread
                .iter()
                .filter_map(|remote| serde_json::from_value(remote.clone()).ok())
                .collect();
        }
        // #417: the FROZEN fork point, projected the same way as `source_branch`.
        // The create chokepoint writes this key for every new Run (a resolvable
        // `source_ref`); an absent key (every pre-#417 Run) leaves `None`, and the
        // LOC/diff base then falls back to `source_branch`, then `HEAD`.
        if let Some(fs) = payload.get("fork_sha").and_then(|v| v.as_str()) {
            state.fork_sha = Some(fs.to_string());
        }
        // #551 (ADR-0046): the FROZEN Run harness, projected the same way as
        // `source_branch`. The create chokepoint only writes this key for a
        // non-empty choice, so an absent key (every historical Run, every Run
        // with no explicit harness) leaves `None` — the free nodes then resolve
        // through the instance default and the `claude` floor. A blank string
        // never reaches here (normalised away at the freeze), so it cannot win a
        // tier (#347).
        if let Some(h) = payload.get("harness").and_then(|v| v.as_str()) {
            if !h.is_empty() {
                state.harness = Some(h.to_string());
            }
        }
        // #563 (ADR-0057): the FROZEN Run `AgentChoice`, projected the same
        // way as `harness` — the create chokepoint only writes this key for
        // an explicit (non-`Inherit`) choice, so an absent key (every
        // historical Run, every Run with no explicit choice) leaves `None`
        // and the legacy `harness` above still decides the Run tier.
        if let Some(v) = payload.get("agent_choice") {
            if let Ok(choice) =
                serde_json::from_value::<pdo_harness::agent_choice::AgentChoice>(v.clone())
            {
                state.agent_choice = Some(choice);
            }
        }
        // #669 (ADR-0062): the FROZEN Run-tier skills, written by the create
        // chokepoint only when non-empty; absent ⇒ none (historical Runs).
        if let Some(v) = payload.get("skills") {
            if let Ok(skills) =
                serde_json::from_value::<Vec<pdo_skill::domain::selection::SkillRef>>(v.clone())
            {
                state.skills = skills;
            }
        }
        // ADR-0049: the Run's frozen `auto_fail` tier. Absent key ⇒ `None`
        // (the Run stated no preference — every historical Run).
        if let Some(af) = payload.get("auto_fail").and_then(|v| v.as_bool()) {
            state.auto_fail = Some(af);
        }
        if let Some(tb) = payload.get("triggered_by").and_then(|v| v.as_str()) {
            state.triggered_by = Some(tb.to_string());
        }
        // API 0.8: who created the Run. An absent or unreadable key ⇒ unknown.
        state.created_by = payload
            .get("created_by")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        state.trigger_editor = payload
            .get("trigger_editor")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        // The Provenance an extension gave its Run; absent ⇒ none (every Run
        // not created by an extension with one, every historical Run).
        state.provenance = payload
            .get("provenance")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        // ADR-0064: the mechanical parent provenance the daemon froze at
        // create. Absent keys ⇒ a root run (every historical Run).
        if let Some(pr) = payload.get("parent_run_id").and_then(|v| v.as_str()) {
            state.parent_run_id = Some(pr.to_string());
        }
        if let Some(pn) = payload.get("parent_node_id").and_then(|v| v.as_str()) {
            state.parent_node_id = Some(pn.to_string());
        }
        if let Some(pid) = payload.get("pipeline_id").and_then(|v| v.as_str()) {
            state.pipeline_id = Some(pid.to_string());
        }
        // ADR-0088: the version the Run launched; absent on a Run older than
        // the versions, or not launched from the registry.
        state.pipeline_version = payload
            .get("pipeline_version")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        // ADR-0087: the Projet recorded at launch; `null` (or, before the
        // migration, absent) ⇒ in no Projet.
        state.project_id = event.started_project_id().map(str::to_string);
        state.session = crate::domain::session_run::SessionRun::of_started(payload).map(Box::new);
        if let Some(session) = state.session.as_mut() {
            session.starter = state.created_by.clone();
        }

        let string_list = |key: &str| -> Vec<String> {
            payload
                .get(key)
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        let input_images = string_list("image_filenames");
        let input_files = string_list("file_filenames");

        state.start_node = Some(StartNodeInfo {
            input_path: "_input/output.md".to_string(),
            started_at: event.ts.clone(),
            target_node_ids: entry_node_ids(&state.edges, &state.node_defs),
            input_images,
            input_files,
        });

        if let Some(end_def) = state.node_defs.iter().find(|n| n.node_type == "end") {
            state.end_node = Some(EndNodeInfo {
                id: end_def.id.clone(),
                ports: end_def
                    .inputs
                    .iter()
                    .map(|port| EndPortStatus {
                        port_name: port.name.clone(),
                        status: "pending".to_string(),
                        reason: None,
                        fired_at: None,
                    })
                    .collect(),
            });
        }
    }
}
