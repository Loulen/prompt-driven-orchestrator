//! `pdo run status <id>`: the state of a Run in one line, for an agent that
//! waits without polling and a maintainer who reads it at a glance. A client of
//! the Run's detail (`GET /runs/{id}`) and of its children
//! (`GET /runs/{id}/children`): no route of its own.

use std::process::ExitCode;

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use super::run_list::{daemon_get, refusal_message};
use crate::domain::run_summary::working_nodes;
use crate::domain::state::{NodeStatus, RunPreparation, RunState, RunStatus};

/// Exit code of `pdo run status` when the daemon knows no Run by that id.
pub const EXIT_RUN_NOT_FOUND: u8 = 4;

/// What `pdo run status` says of a Run. Its JSON form is the `--json` output:
/// one compact object with the fields of the line.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunStatusLine {
    pub run_id: String,
    pub status: RunStatus,
    /// Working nodes (agent, script) that are completed or skipped.
    pub nodes_done: usize,
    /// Working nodes of the pipeline, started or not.
    pub nodes_total: usize,
    /// Working nodes running, or ready to run and waiting for a session slot.
    pub nodes_running: usize,
    /// Working nodes waiting for a person: one that asked its user, or one
    /// whose session died on an incident (`interrupted`) and needs a human to
    /// resume it.
    pub nodes_awaiting_user: usize,
    pub nodes_failed: usize,
    /// Child Runs not yet terminal.
    pub children_active: usize,
    /// The Run's cost in USD; `None` when it is not known (no cost source, or
    /// a harness whose cost PDO cannot read).
    pub cost_usd: Option<f64>,
    /// `cost_usd` is a lower bound: a model had no price.
    pub cost_partial: bool,
    /// A Run en préparation (CORE-441): the Runner it is prepared on and
    /// its phase.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preparation: Option<RunPreparation>,
    /// Why a Run that ended non-green ended so: a failed preparation says the
    /// cause of the clone there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

impl RunStatusLine {
    /// The status of `run`, which has `children_active` child Runs not yet
    /// terminal.
    pub fn of(run: &RunState, children_active: usize) -> Self {
        let nodes = working_nodes(run);
        let count =
            |pred: fn(&NodeStatus) -> bool| nodes.iter().filter(|n| pred(&n.status)).count();
        let cost = run
            .cost
            .as_ref()
            .filter(|cost| cost.uncosted_harnesses.is_empty());
        Self {
            run_id: run.run_id.clone(),
            status: run.status.clone(),
            nodes_done: count(NodeStatus::is_settled_complete),
            nodes_total: nodes.len(),
            nodes_running: count(|s| matches!(s, NodeStatus::Running | NodeStatus::Waiting)),
            nodes_awaiting_user: count(|s| {
                matches!(s, NodeStatus::AwaitingUser | NodeStatus::Interrupted)
            }),
            nodes_failed: count(|s| matches!(s, NodeStatus::Failed)),
            children_active,
            cost_usd: cost.map(|cost| cost.usd),
            cost_partial: cost.is_some_and(|cost| cost.partial),
            preparation: run.affectation.preparation.clone(),
            failure_reason: run
                .failure_reason
                .clone()
                .filter(|_| run.status == RunStatus::Failed),
        }
    }

    /// `<id> <status>[ on <Runner> · <phase>] · nodes <done>/<total> done[,
    /// <n> running][, <n> awaiting_user][, <n> failed] · children <n> active
    /// · $<cost>[ · <why it failed>]`.
    pub fn line(&self) -> String {
        let mut nodes = format!("nodes {}/{} done", self.nodes_done, self.nodes_total);
        for (n, what) in [
            (self.nodes_running, "running"),
            (self.nodes_awaiting_user, "awaiting_user"),
            (self.nodes_failed, "failed"),
        ] {
            if n > 0 {
                nodes.push_str(&format!(", {n} {what}"));
            }
        }
        let cost = match self.cost_usd {
            None => "$—".to_string(),
            Some(usd) if self.cost_partial => format!("${usd:.2} (lower bound)"),
            Some(usd) => format!("${usd:.2}"),
        };
        let status = match &self.preparation {
            Some(p) => format!(
                "{} on {} · {}",
                status_word(&self.status),
                p.runner_name,
                p.doing()
            ),
            None => status_word(&self.status),
        };
        let why = self
            .failure_reason
            .as_deref()
            .map(|reason| format!(" · {reason}"))
            .unwrap_or_default();
        format!(
            "{} {status} · {nodes} · children {} active · {cost}{why}",
            self.run_id, self.children_active,
        )
    }
}

/// The wire word of a Run status (`awaiting_user`, …).
fn status_word(status: &RunStatus) -> String {
    match serde_json::to_value(status) {
        Ok(serde_json::Value::String(word)) => word,
        other => unreachable!("a RunStatus serializes to its word, not {other:?}"),
    }
}

/// The part of `GET /runs/{id}/children` this command reads.
#[derive(Deserialize)]
struct Children {
    nodes: Vec<ChildGroup>,
}

#[derive(Deserialize)]
struct ChildGroup {
    children: Vec<Child>,
}

#[derive(Deserialize)]
struct Child {
    status: RunStatus,
}

impl Children {
    fn active(&self) -> usize {
        self.nodes
            .iter()
            .flat_map(|group| &group.children)
            .filter(|child| child.status.is_live())
            .count()
    }
}

/// What a read of the daemon came back with.
enum Read {
    Found(String),
    NotFound,
}

/// `pdo run status <id> [--json]`. Exit `0` the Run is found · `4` no Run by
/// that id · `1` the daemon is unreachable or refused the read.
pub fn run_run_status(run_id: &str, json: bool) -> ExitCode {
    match status_of(run_id) {
        Ok(Some(status)) => {
            if json {
                println!("{}", serde_json::to_string(&status).expect("serializes"));
            } else {
                println!("{}", status.line());
            }
            ExitCode::SUCCESS
        }
        Ok(None) => {
            eprintln!("pdo run status: no run {run_id} on this daemon.");
            ExitCode::from(EXIT_RUN_NOT_FOUND)
        }
        Err(e) => {
            eprintln!("pdo run status FAILED — {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// The status of the Run `run_id`; `None` when the daemon knows no such Run.
fn status_of(run_id: &str) -> anyhow::Result<Option<RunStatusLine>> {
    let Read::Found(detail) = read(&format!("/runs/{run_id}"))? else {
        return Ok(None);
    };
    let run: RunState = serde_json::from_str(&detail)
        .map_err(|e| anyhow::anyhow!("unreadable run detail from the daemon: {e}"))?;
    // A Run forgotten between the two reads has no children left to count.
    let children_active = match read(&format!("/runs/{run_id}/children"))? {
        Read::Found(body) => serde_json::from_str::<Children>(&body)
            .map_err(|e| anyhow::anyhow!("unreadable children list from the daemon: {e}"))?
            .active(),
        Read::NotFound => 0,
    };
    Ok(Some(RunStatusLine::of(&run, children_active)))
}

fn read(path: &str) -> anyhow::Result<Read> {
    let (status, body) = daemon_get(path)?;
    if status == StatusCode::NOT_FOUND {
        return Ok(Read::NotFound);
    }
    if !status.is_success() {
        anyhow::bail!("daemon returned {status}: {}", refusal_message(&body));
    }
    Ok(Read::Found(body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::CostStat;

    /// A Run of the pipeline whose working nodes are `defs`, each in the
    /// status given (`None`: not started yet).
    fn run(status: &str, defs: &[(&str, Option<&str>)], cost: Option<CostStat>) -> RunState {
        let node_defs: Vec<_> = defs
            .iter()
            .map(|(id, _)| def(id, "agent"))
            .chain([def("loop", "loop")])
            .collect();
        let nodes: serde_json::Map<_, _> = defs
            .iter()
            .filter_map(|(id, status)| {
                status.map(|s| {
                    (
                        id.to_string(),
                        serde_json::json!({
                            "node_id": id, "status": s, "iter": 1, "started_at": null,
                            "completed_at": null, "failure_reason": null
                        }),
                    )
                })
            })
            .collect();
        let mut run: RunState = serde_json::from_value(serde_json::json!({
            "run_id": "r1", "status": status, "pipeline_name": "p", "input": null,
            "started_at": null, "completed_at": null, "nodes": nodes, "node_defs": node_defs,
        }))
        .expect("a RunState");
        run.cost = cost;
        run
    }

    fn def(id: &str, node_type: &str) -> serde_json::Value {
        serde_json::json!({
            "id": id, "node_type": node_type, "view_x": null, "view_y": null,
            "inputs": [], "outputs": []
        })
    }

    fn cost(usd: f64, partial: bool) -> CostStat {
        serde_json::from_value(serde_json::json!({ "usd": usd, "partial": partial }))
            .expect("a CostStat")
    }

    #[test]
    fn a_finished_run_reads_all_done() {
        let run = run(
            "completed",
            &[("a", Some("completed")), ("b", Some("skipped"))],
            Some(cost(1.5, false)),
        );
        assert_eq!(
            RunStatusLine::of(&run, 0).line(),
            "r1 completed · nodes 2/2 done · children 0 active · $1.50"
        );
    }

    #[test]
    fn a_running_run_names_its_running_and_awaiting_nodes() {
        let run = run(
            "awaiting_user",
            &[
                ("a", Some("completed")),
                ("b", Some("running")),
                ("c", Some("awaiting_user")),
                ("d", Some("interrupted")),
                ("e", None),
            ],
            Some(cost(0.123, false)),
        );
        assert_eq!(
            RunStatusLine::of(&run, 0).line(),
            "r1 awaiting_user · nodes 1/5 done, 1 running, 2 awaiting_user · children 0 active · $0.12"
        );
    }

    #[test]
    fn a_run_with_children_and_a_failed_node_counts_both() {
        let run = run(
            "running",
            &[("a", Some("failed")), ("b", Some("waiting"))],
            Some(cost(12.0, false)),
        );
        assert_eq!(
            RunStatusLine::of(&run, 3).line(),
            "r1 running · nodes 0/2 done, 1 running, 1 failed · children 3 active · $12.00"
        );
    }

    #[test]
    fn a_run_in_preparation_names_its_runner_and_its_phase() {
        let mut preparing = run("preparing", &[("a", None), ("b", None)], None);
        preparing.affectation.preparation = Some(RunPreparation {
            runner: "r1".into(),
            runner_name: "Box 1".into(),
            phase: crate::domain::state::PreparationPhase::Cloning,
            no_repo: false,
        });
        let status = RunStatusLine::of(&preparing, 0);
        assert_eq!(
            status.line(),
            "r1 preparing on Box 1 · cloning · nodes 0/2 done · children 0 active · $—"
        );
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["status"], "preparing");
        assert_eq!(json["preparation"]["runner_name"], "Box 1");
        assert_eq!(json["preparation"]["phase"], "cloning");

        // Without a repository, nothing is cloned.
        let preparation = preparing.affectation.preparation.as_mut().unwrap();
        preparation.no_repo = true;
        assert_eq!(
            RunStatusLine::of(&preparing, 0).line(),
            "r1 preparing on Box 1 · making its folder · nodes 0/2 done · children 0 active · $—"
        );
    }

    #[test]
    fn a_failed_run_says_why() {
        let mut failed = run("failed", &[("a", None)], None);
        failed.failure_reason = Some("the Runner `Box 1` could not take the Run: gone".into());
        let status = RunStatusLine::of(&failed, 0);
        assert_eq!(
            status.line(),
            "r1 failed · nodes 0/1 done · children 0 active · $— · the Runner `Box 1` could \
             not take the Run: gone"
        );
        assert_eq!(
            serde_json::to_value(&status).unwrap()["failure_reason"],
            "the Runner `Box 1` could not take the Run: gone"
        );
    }

    #[test]
    fn a_partial_cost_is_a_lower_bound_and_an_absent_one_a_dash() {
        let partial = run("running", &[("a", Some("running"))], Some(cost(2.0, true)));
        assert!(RunStatusLine::of(&partial, 0)
            .line()
            .ends_with("· $2.00 (lower bound)"));

        let absent = run("running", &[("a", Some("running"))], None);
        assert!(RunStatusLine::of(&absent, 0).line().ends_with("· $—"));

        // A harness whose cost PDO cannot read makes the total unknown, not $0.
        let mut uncosted = cost(0.0, false);
        uncosted.uncosted_harnesses = vec!["other".into()];
        let uncosted = run("running", &[("a", Some("running"))], Some(uncosted));
        let status = RunStatusLine::of(&uncosted, 0);
        assert!(status.line().ends_with("· $—"));
        assert_eq!(status.cost_usd, None);
    }

    #[test]
    fn the_json_form_is_one_compact_object_with_the_line_s_fields() {
        let run = run(
            "running",
            &[("a", Some("completed")), ("b", Some("running"))],
            Some(cost(1.0, true)),
        );
        let json = serde_json::to_string(&RunStatusLine::of(&run, 2)).unwrap();
        assert!(!json.contains('\n'));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap(),
            serde_json::json!({
                "run_id": "r1", "status": "running",
                "nodes_done": 1, "nodes_total": 2, "nodes_running": 1,
                "nodes_awaiting_user": 0, "nodes_failed": 0,
                "children_active": 2, "cost_usd": 1.0, "cost_partial": true
            })
        );
    }

    #[test]
    fn only_live_children_are_active() {
        let children: Children = serde_json::from_value(serde_json::json!({
            "run_id": "r1",
            "nodes": [
                { "node_id": "a", "children": [
                    { "status": "running" }, { "status": "completed" }, { "status": "awaiting_user" }
                ]},
                { "node_id": null, "children": [ { "status": "paused" }, { "status": "failed" } ] }
            ]
        }))
        .unwrap();
        assert_eq!(children.active(), 3);
    }
}
