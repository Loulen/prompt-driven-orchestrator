//! What each part of the scheduler decides by itself, event after event.
//!
//! The plays of `tests/use_cases` show a Run once every part has had its say, and a part often
//! repairs what another one forgot. Here each of them is asked alone, on the graphs of
//! `graph_text.rs` and the journals of `journal.rs`:
//!
//! - `routes` is what the node that just ended asks for, `releases` what a pruned node lets go;
//! - `barrier` is what a collection asks for, `old loop` what a `loop` node does;
//! - `ready` are the nodes that any later pass would start, at lap 1 unless told, `dead` the ones it
//!   would prune.
//!
//! `"read"` in the payload of a node that ends is what its outputs say. When a node asks for two
//! parks, the Run keeps the first.

use pdo_pipeline::domain::pipeline::LoopKind;
use pretty_assertions::assert_str_eq;

use super::*;
use crate::domain::event::EventKind;
use crate::domain::projection::project;
use crate::domain::state::AUTO_SKIP_UNREACHABLE_SOURCE;
use crate::domain::{graph_text, journal};

mod loops;
mod required;
mod retried;
pub(super) mod rows;

type Fields = HashMap<String, serde_yaml::Value>;

fn parsed(graph: &str) -> PipelineDef {
    let file = graph_text::pipeline(graph).to_string();
    let parsed = pdo_pipeline::domain::pipeline::parse_pipeline(&file);
    parsed.unwrap().pipeline
}

fn tell(action: &SchedulerAction) -> String {
    match action {
        SchedulerAction::Spawn { node_id, iter } => format!("start {node_id}#{iter}"),
        SchedulerAction::LoopIterStarted {
            loop_node_id,
            iter,
            max_iter,
        } => format!("lap {iter} of {max_iter} in {loop_node_id}"),
        SchedulerAction::Interrupt { reason_code, .. } => format!("park {reason_code}"),
        SchedulerAction::Halt { message } => format!("halt: {message}"),
        SchedulerAction::Complete => "end the Run".into(),
        SchedulerAction::CollectionStarted {
            region_id,
            total_items,
            ..
        } => format!("{total_items} items in {region_id}"),
        other => format!("{other:?}"),
    }
}

/// The journal, each event followed by what each part of the scheduler decides after it.
fn decided(pipeline: &PipelineDef, journal: &str) -> String {
    let events = journal::events(journal);
    let (mut out, vars) = (String::new(), Fields::new());
    let mut read: HashMap<String, Fields> = HashMap::new();
    let lines = journal.lines().filter(|line| line.starts_with('>'));
    for (n, line) in lines.enumerate() {
        out += &format!("{line}\n");
        let run = project(&events[..=n]).unwrap();
        let mut say = |who: &str, what: Vec<String>| {
            if !what.is_empty() {
                out += &format!("  {who}: {}\n", what.join(", "));
            }
        };
        let told = |actions: Vec<SchedulerAction>| actions.iter().map(tell).collect::<Vec<_>>();
        let payload = events[n].payload.clone().unwrap_or_default();
        if let (EventKind::NodeCompleted, Some(node)) = (&events[n].kind, &events[n].node_id) {
            if let Some(fields) = payload.get("read") {
                let fields = serde_yaml::from_str(&fields.to_string()).unwrap();
                read.insert(node.clone(), fields);
            }
            let own = read.get(node).cloned().unwrap_or_default();
            let routes = evaluate_outgoing_edges_full(pipeline, &run, node, &vars, &own, &read);
            say("routes", told(routes));
            if payload["source"] == AUTO_SKIP_UNREACHABLE_SOURCE {
                let released =
                    released_by_pruning(pipeline, &run, std::slice::from_ref(node), &read, &vars);
                say("releases", told(released));
            }
        }
        for region in &pipeline.loops {
            if region.kind == LoopKind::Collection {
                let barrier = evaluate_collection_barrier(pipeline, &run, region, &read, &vars);
                say("barrier", told(barrier));
            }
        }
        for node in &pipeline.nodes {
            let old_loop = evaluate_loop_body_completion(pipeline, &run, &node.id, &vars);
            say("old loop", told(old_loop));
        }
        let ready = dispatcher::compute_ready_to_spawn(pipeline, &run);
        let ready = dispatcher::hold_pending_loop_exits(pipeline, &run, ready, &read, &vars);
        let ready = ready.into_iter().map(|node| match node.iter {
            1 => node.node_id,
            lap => format!("{}#{lap}", node.node_id),
        });
        say("ready", ready.collect());
        let dead = unreachable_nodes(pipeline, &run, &read, &vars);
        say("dead", dead.into_iter().map(|(node, _)| node).collect());
    }
    out
}

#[track_caller]
fn decides(graph: &str, journal: &str) {
    let journal = journal.trim_start().to_string();
    let told = decided(&parsed(graph), &journal);
    assert_str_eq!(told, journal);
}

/// Two edges of a node that lead to the same one start it once.
#[test]
fn two_edges_into_one_node() {
    decides(
        r#"
start -> proto
proto -> build
proto.chosen -> build
build -> end
"#,
        r#"
> run_started
  ready: proto
> node_started proto#1
> node_completed proto#1
  routes: start build#1
  ready: build
"#,
    );
    decides(
        r#"
start -> proto
proto -> build
proto.chosen -> build
build -> check
check -> build when {"ok": {"eq": false}}
check -> end else
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#,
        r#"
> run_started
  ready: proto
> node_started proto#1
> node_completed proto#1
  routes: lap 1 of 3 in fix, start build#1
  ready: build
"#,
    );
}

/// No node waits for itself. (Reading a pipeline gives every cycle a region, so none of today's files
/// comes here without one.)
#[test]
fn an_edge_from_a_node_to_itself() {
    let graph = r#"
start -> ask
ask -> test
test.fixed -> test.screens
test -> end
"#;
    let mut pipeline = parsed(graph);
    pipeline.loops.clear();
    let journal = r#"> run_started
> node_started ask#1
> node_completed ask#1
"#;
    assert_str_eq!(
        decided(&pipeline, journal),
        r#"> run_started
  ready: ask
> node_started ask#1
> node_completed ask#1
  routes: start test#1
"#
    );
}

/// A node, or `End`, does not wait for a branch that was not taken, even before that branch is pruned.
#[test]
fn a_branch_that_was_not_taken() {
    decides(
        r#"
start -> classify
classify -> fix when {"severity": {"eq": "high"}}
classify -> later when {"severity": {"eq": "low"}}
later -> deeper
fix -> join
deeper -> join
join -> end
"#,
        r#"
> run_started
  ready: classify
> node_started classify#1
> node_completed classify#1 {"read": {"severity": "high"}}
  routes: start fix#1
  dead: later, deeper
> node_started fix#1
  dead: later, deeper
> node_completed fix#1
  routes: start join#1
  dead: later, deeper
"#,
    );
    decides(
        r#"
start -> classify
classify -> fix when {"severity": {"eq": "high"}}
classify -> later when {"severity": {"eq": "low"}}
fix -> end
later -> end
"#,
        r#"
> run_started
  ready: classify
> node_started classify#1
> node_completed classify#1 {"read": {"severity": "high"}}
  routes: start fix#1
  dead: later
> node_started fix#1
  dead: later
> node_completed fix#1
  routes: end the Run
  dead: later
"#,
    );
}

/// What a pruned node lets go: `End` or a node its other branches reached, a loop with its first lap,
/// nothing while another branch runs. When nobody else leads to `End`, the Run is parked.
#[test]
fn what_a_pruned_node_releases() {
    decides(
        r#"
start -> x
start -> y
x -> end
y -> z when {"go": {"eq": true}}
z -> end
"#,
        r#"
> run_started
  ready: x, y
> node_started x#1
  ready: y
> node_started y#1
> node_completed y#1 {"read": {"go": false}}
  dead: z
> node_completed z#1 {"skipped": true, "source": "auto_skip_unreachable"}
> node_completed x#1
  routes: end the Run
"#,
    );
    decides(
        r#"
start -> x
start -> y
x -> build
y -> z when {"go": {"eq": true}}
z -> build
build -> check
check -> build when {"ok": {"eq": false}}
check -> end else
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 2}
"#,
        r#"
> run_started
  ready: x, y
> node_started x#1
  ready: y
> node_started y#1
> node_completed x#1
> node_completed y#1 {"read": {"go": false}}
  dead: z
> node_completed z#1 {"skipped": true, "source": "auto_skip_unreachable"}
  releases: lap 1 of 2 in fix, start build#1
  ready: build
"#,
    );
    decides(
        r#"
start -> gen
start -> x
gen -> n.must when {"go": {"eq": true}}
x -> aside
n -> end
node {"id": "n", "inputs": [{"name": "must", "required": true}]}
"#,
        r#"
> run_started
  ready: gen, x
> node_started gen#1
  ready: x
> node_started x#1
> node_completed gen#1 {"read": {"go": false}}
  routes: park unrouted
  dead: n
> node_completed n#1 {"skipped": true, "source": "auto_skip_unreachable"}
  releases: park unrouted
> run_interrupted {"reason": "unrouted: nothing leads to End", "reason_code": "unrouted"}
> node_completed x#1
  routes: start aside#1
  ready: aside
"#,
    );
    // An input that is not required, or the required input of another node, prunes nothing.
    decides(
        r#"
start -> gen
start -> x
gen -> z.must when {"go": {"eq": true}}
gen -> n.may when {"go": {"eq": true}}
x -> n.must
z -> end
n -> end
node {"id": "n", "inputs": [{"name": "must", "required": true}, {"name": "may"}]}
"#,
        r#"
> run_started
  ready: gen, x
> node_started gen#1
  ready: x
> node_started x#1
> node_completed gen#1 {"read": {"go": false}}
  dead: z
> node_completed z#1 {"skipped": true, "source": "auto_skip_unreachable"}
> node_completed x#1
  routes: start n#1
  ready: n
"#,
    );
    decides(
        r#"
start -> gen
start -> fix
gen -> ok when {"go": {"eq": true}}
ok -> fix
fix -> end
"#,
        r#"
> run_started
  ready: gen
> node_started gen#1
> node_completed gen#1 {"read": {"go": false}}
  dead: ok
> node_completed ok#1 {"skipped": true, "source": "auto_skip_unreachable"}
  ready: fix
"#,
    );
}

/// A node on demand starts nothing and holds nothing until it is launched by hand.
#[test]
fn a_node_on_demand_not_launched() {
    decides(
        r#"
start -> work
work -> aside
work -> review.code
aside -> review.notes
review -> end
aside -> end
node {"id": "aside", "on_demand": true}
"#,
        r#"
> run_started
  ready: work
> node_started work#1
> node_completed work#1
  routes: start review#1
  ready: review
> node_started review#1
> node_completed review#1
  routes: end the Run
"#,
    );
}
