//! A forced route replaces the condition of an edge, never the wait: its target,
//! `End` included, waits for the branches still at work that lead to it, and the
//! answer names them. Not for a dead branch, nor for a node beside the path.

use pdo_run::domain::state::{NodeStatus, RunState, RunStatus};

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, launch, starts, yaml_of, Edge};

/// `docs` works beside `review`, and both lead to `ship`; `beside` leads nowhere.
const SHIP: [Edge; 6] = [
    ("start", "review", ""),
    ("start", "docs", ""),
    ("start", "beside", ""),
    ("review", "ship", "PASS"),
    ("docs", "ship", ""),
    ("ship", "end", ""),
];

/// The same with `End` in the place of `ship`.
const TO_END: [Edge; 5] = [
    ("start", "review", ""),
    ("start", "docs", ""),
    ("start", "beside", ""),
    ("review", "end", "PASS"),
    ("docs", "end", ""),
];

const NOTHING: [&str; 0] = [];

fn force(from: &str, target: &str) -> serde_json::Value {
    serde_json::json!({ "kind": "force_route", "from": from, "target": target })
}

fn run(w: &World) -> RunState {
    state(w, "r1")
}

/// `edges` without the ones out of `source`, then `more`.
fn with(edges: &[Edge], source: &str, more: &[Edge]) -> Vec<Edge> {
    let kept = edges.iter().filter(|(from, ..)| *from != source);
    kept.chain(more).copied().collect()
}

/// The Run of `edges` once `review` said FAIL.
async fn refused(edges: &[Edge], nodes: &str, loops: &str, sweep_first: bool) -> World {
    let w = launch(&yaml_of(edges, nodes, loops)).await;
    assert_eq!(
        end(&w, sweep_first, "review", 1, "FAIL").await,
        NOTHING,
        "{edges:?}"
    );
    w
}

/// The answer starts nothing, and names the nodes the target waits for.
fn assert_waits_for(answer: &serde_json::Value, nodes: &[&str]) {
    assert_eq!(answer["waits_for"], serde_json::json!(nodes), "{answer}");
    assert!(answer.get("spawned").is_none(), "{answer}");
    let reason = answer["reason"].as_str().unwrap_or_default();
    for node in nodes {
        assert!(reason.contains(&format!("'{node}'")), "{answer}");
    }
}

#[tokio::test]
async fn a_route_forced_to_a_node_waits_for_the_branch_at_work() {
    for sweep_first in [false, true] {
        let w = refused(&SHIP, "review, docs, beside, ship", "", sweep_first).await;

        let answer = command(&w, force("review", "ship")).await;

        assert_waits_for(&answer, &["docs"]);
        assert_eq!(run(&w).status, RunStatus::Running);
        assert_eq!(run(&w).node_status("ship"), None);
        assert_eq!(end(&w, sweep_first, "docs", 1, "x").await, ["ship1"]);
        end(&w, sweep_first, "ship", 1, "x").await;
        assert_eq!(run(&w).status, RunStatus::Completed);
        assert_eq!(starts(&w).iter().filter(|s| *s == "ship1").count(), 1);
    }
}

/// Its source is at work: the route waits for it too.
#[tokio::test]
async fn a_route_forced_from_a_node_at_work_names_it_and_follows_its_end() {
    let w = launch(&yaml_of(&SHIP, "review, docs, beside, ship", "")).await;

    let answer = command(&w, force("review", "ship")).await;

    assert_waits_for(&answer, &["review", "docs"]);
    assert_eq!(end(&w, false, "review", 1, "FAIL").await, NOTHING);
    assert_eq!(end(&w, false, "docs", 1, "x").await, ["ship1"]);
}

#[tokio::test]
async fn a_route_forced_to_end_waits_for_the_branch_that_leads_to_it() {
    for sweep_first in [false, true] {
        let w = refused(&TO_END, "review, docs, beside", "", sweep_first).await;

        let answer = command(&w, force("review", "end")).await;

        assert_waits_for(&answer, &["docs"]);
        assert_eq!(run(&w).status, RunStatus::Running);
        assert_eq!(run(&w).nodes["docs"].status, NodeStatus::Running);
        end(&w, sweep_first, "docs", 1, "x").await;
        // `beside` does not lead to `End`: it was not waited for.
        assert_eq!(run(&w).status, RunStatus::Completed);
        assert_eq!(run(&w).nodes["docs"].status, NodeStatus::Completed);
        assert_eq!(run(&w).nodes["beside"].status, NodeStatus::Stopped);
    }
}

/// A Run that waits for its started nodes waits for `beside` too, and says so.
#[tokio::test]
async fn a_run_that_waits_for_its_started_nodes_names_them_all() {
    let yaml = yaml_of(&TO_END, "review, docs, beside", "").replace(
        "version: \"1.0\"\n",
        "version: \"1.0\"\nwait_for_started_nodes: true\n",
    );
    let w = launch(&yaml).await;
    end(&w, false, "review", 1, "FAIL").await;

    let answer = command(&w, force("review", "end")).await;

    assert_waits_for(&answer, &["docs", "beside"]);
    end(&w, false, "docs", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Running);
    end(&w, false, "beside", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
}

/// `docs` never leads to `ship` by its verdict, or through `check`, skipped.
#[tokio::test]
async fn a_branch_that_dies_releases_the_target_of_the_route() {
    let direct = with(&SHIP, "docs", &[("docs", "ship", "OK")]);
    let through = with(
        &SHIP,
        "docs",
        &[("docs", "check", "OK"), ("check", "ship", "")],
    );
    for (edges, nodes) in [
        (direct, "review, docs, beside, ship"),
        (through, "review, docs, beside, ship, check"),
    ] {
        for sweep_first in [false, true] {
            let w = refused(&edges, nodes, "", sweep_first).await;
            assert_waits_for(&command(&w, force("review", "ship")).await, &["docs"]);
            let started = end(&w, sweep_first, "docs", 1, "KO").await;
            assert_eq!(started, ["ship1"], "{edges:?}");
        }
    }
}

#[tokio::test]
async fn a_branch_that_dies_releases_a_route_forced_to_end() {
    let direct = with(&TO_END, "docs", &[("docs", "end", "OK")]);
    let through = with(
        &TO_END,
        "docs",
        &[("docs", "check", "OK"), ("check", "end", "")],
    );
    for (edges, nodes) in [
        (direct, "review, docs, beside"),
        (through, "review, docs, beside, check"),
    ] {
        for sweep_first in [false, true] {
            let w = refused(&edges, nodes, "", sweep_first).await;
            assert_waits_for(&command(&w, force("review", "end")).await, &["docs"]);
            end(&w, sweep_first, "docs", 1, "KO").await;
            assert_eq!(run(&w).status, RunStatus::Completed, "{edges:?}");
        }
    }
}

/// Dead before the route is forced, a branch holds nothing.
#[tokio::test]
async fn a_dead_branch_is_not_awaited() {
    let edges = with(
        &SHIP,
        "docs",
        &[("docs", "check", "OK"), ("check", "ship", "")],
    );
    let w = launch(&yaml_of(&edges, "review, docs, beside, ship, check", "")).await;
    end(&w, false, "docs", 1, "KO").await;
    end(&w, false, "review", 1, "FAIL").await;

    let answer = command(&w, force("review", "ship")).await;

    assert_eq!(answer["spawned"][0]["node_id"], "ship", "{answer}");
}

/// `check`, not started, waits for `docs`: the answer names the one at work, and
/// the target waits for both.
#[tokio::test]
async fn a_route_waits_for_the_whole_branch_and_names_its_node_at_work() {
    let edges = with(
        &SHIP,
        "docs",
        &[("docs", "check", ""), ("check", "ship", "")],
    );
    let w = refused(&edges, "review, docs, beside, ship, check", "", false).await;
    assert_waits_for(&command(&w, force("review", "ship")).await, &["docs"]);
    assert_eq!(end(&w, false, "docs", 1, "x").await, ["check1"]);
    assert_eq!(end(&w, false, "check", 1, "x").await, ["ship1"]);
}

/// `fix` only comes after `ship`, which would wait for it for ever: through its
/// own output, or round a loop whose first node nobody enters.
#[tokio::test]
async fn a_node_that_only_comes_after_the_target_is_not_awaited() {
    let loops = "  - { id: l, kind: bounded, members: [fix, ship], max_iter: 3 }\n";
    let edges = with(
        &SHIP,
        "review",
        &[
            ("review", "fix", "PASS"),
            ("ship", "fix", "AGAIN"),
            ("fix", "ship", ""),
        ],
    );
    let w = refused(&edges, "review, docs, beside, fix, ship", loops, false).await;
    assert_waits_for(&command(&w, force("review", "ship")).await, &["docs"]);
    assert_eq!(end(&w, false, "docs", 1, "x").await, ["ship1"]);
}

/// ▶ starts it at once, beside `docs`.
#[tokio::test]
async fn the_target_started_by_hand_does_not_wait() {
    let w = refused(&SHIP, "review, docs, beside, ship", "", false).await;
    command(&w, force("review", "ship")).await;

    let start = serde_json::json!({ "kind": "start_node", "node_id": "ship" });
    command(&w, start).await;

    assert_eq!(run(&w).node_status("ship"), Some(&NodeStatus::Running));
    assert_eq!(end(&w, false, "docs", 1, "x").await, NOTHING);
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(run(&w).status, RunStatus::Completed);
}

/// Out of an exhausted loop, from the loop or from its last node.
#[tokio::test]
async fn a_route_forced_out_of_a_loop_waits_for_the_branch_at_work() {
    let loops = "  - { id: l, kind: bounded, members: [build, review], max_iter: 1 }\n";
    let into = [("start", "build", ""), ("build", "review", "")];
    for (target, after) in [("ship", &SHIP[..]), ("end", &TO_END[..])] {
        for from in ["l", "review"] {
            let kept = after[1..].iter();
            let edges: Vec<Edge> = into
                .iter()
                .chain(&[("review", "build", "FAIL")])
                .chain(kept)
                .copied()
                .collect();
            let mut nodes = "build, review, docs, beside".to_string();
            if target == "ship" {
                nodes += ", ship";
            }
            let w = launch(&yaml_of(&edges, &nodes, loops)).await;
            end(&w, false, "build", 1, "x").await;
            end(&w, false, "review", 1, "FAIL").await;
            assert!(run(&w).is_parked_by_routing(), "{from}");

            let answer = command(&w, force(from, target)).await;

            assert_waits_for(&answer, &["docs"]);
            assert_eq!(run(&w).status, RunStatus::Running, "{from}");
            let started = end(&w, false, "docs", 1, "x").await;
            if target == "ship" {
                assert_eq!(started, ["ship1"], "{from}");
                end(&w, false, "ship", 1, "x").await;
            }
            assert_eq!(run(&w).status, RunStatus::Completed, "{from} -> {target}");
        }
    }
}

/// Into a collection, the same answer: `docs` may still bring its list.
#[tokio::test]
async fn a_route_forced_into_a_collection_names_the_producer_it_waits_for() {
    let loops = "  - { id: fan, kind: collection, over: topics, members: [ship] }\n";
    let w = refused(&SHIP, "review, docs, beside, ship", loops, false).await;

    let answer = command(&w, force("review", "ship")).await;

    assert_waits_for(&answer, &["docs"]);
}

/// A collection still at work: its barrier starts the target, once.
#[tokio::test]
async fn a_route_waits_for_the_items_of_a_collection() {
    let loops = "  - { id: fan, kind: collection, over: topics, members: [items] }\n";
    let edges = with(
        &SHIP,
        "docs",
        &[("docs", "items", ""), ("items", "ship", "")],
    );
    let w = refused(&edges, "review, docs, beside, items, ship", loops, false).await;
    let list = "x\ntopics: [one, two]";
    assert_eq!(end(&w, false, "docs", 1, list).await, ["items1", "items2"]);

    let answer = command(&w, force("review", "ship")).await;

    assert_waits_for(&answer, &["items"]);
    assert_eq!(end(&w, false, "items", 1, "x").await, NOTHING);
    assert_eq!(end(&w, false, "items", 2, "x").await, ["ship1"]);
}

/// Nothing leads to `End` any more: the Run is parked, yet the target of the
/// route is due, and starts once `docs` is done.
#[tokio::test]
async fn a_route_out_of_a_dead_end_waits_too() {
    let edges = [
        ("start", "review", ""),
        ("start", "docs", ""),
        ("review", "end", "PASS"),
        ("docs", "ship", "OK"),
    ];
    for sweep_first in [false, true] {
        for verdict in ["OK", "KO"] {
            let w = refused(&edges, "review, docs, ship", "", sweep_first).await;
            assert!(run(&w).is_parked_by_routing());

            let answer = command(&w, force("review", "ship")).await;

            assert_waits_for(&answer, &["docs"]);
            assert_eq!(run(&w).status, RunStatus::Running);
            assert_eq!(end(&w, sweep_first, "docs", 1, verdict).await, ["ship1"]);
        }
    }
}

/// `ship` needs `review`, whose verdict says no: the Run is parked, with `docs`
/// due since `Start` feeds it. The route takes back the skip of `ship`.
#[tokio::test]
async fn a_route_waits_for_a_branch_the_park_held() {
    let edges = [
        ("start", "review", ""),
        ("review", "docs", "PASS"),
        ("start", "docs", ""),
        ("review", "ship", "PASS"),
        ("docs", "ship", ""),
        ("start", "ship", ""),
        ("review", "end", "PASS"),
        ("ship", "end", ""),
    ];
    let yaml = yaml_of(&edges, "review, docs, ship", "").replace(
        "id: ship, name: ship, type: agent,",
        "id: ship, name: ship, type: agent, inputs: [{ name: review, required: true }],",
    );
    for sweep_first in [false, true] {
        let w = launch(&yaml).await;
        end(&w, sweep_first, "review", 1, "FAIL").await;
        assert!(run(&w).is_pruned("ship"));

        let answer = command(&w, force("review", "ship")).await;

        assert_waits_for(&answer, &["docs"]);
        assert_eq!(end(&w, sweep_first, "docs", 1, "x").await, ["ship1"]);
    }
}

/// `check`, fed by `Start` too, starts after `docs`: between the two, the Run is
/// not parked to ask for a route the person has forced.
#[tokio::test]
async fn a_route_out_of_a_dead_end_is_not_parked_before_the_next_node_it_waits_for() {
    let edges = [
        ("start", "review", ""),
        ("start", "docs", ""),
        ("docs", "check", ""),
        ("start", "check", ""),
        ("check", "ship", "OK"),
        ("review", "end", "PASS"),
    ];
    for sweep_first in [false, true] {
        let w = refused(&edges, "review, docs, check, ship", "", sweep_first).await;
        assert_waits_for(&command(&w, force("review", "ship")).await, &["docs"]);

        assert_eq!(end(&w, sweep_first, "docs", 1, "x").await, ["check1"]);

        assert_eq!(run(&w).status, RunStatus::Running, "{sweep_first}");
        assert_eq!(end(&w, sweep_first, "check", 1, "KO").await, ["ship1"]);
    }
}
