//! The branches a Run took, lap by lap, as its canvas, its edge panel and its Path
//! read them: per edge, never from what its target did.

use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::RunStatus;

use crate::end_race::command;
use crate::fakes::*;
use crate::loop_laps::{end, ends_in_the_log, launch, yaml_of, Edge};

/// `tester` sends `coder` back on FAIL and leads to `ship` on PASS.
const REVIEW: [Edge; 5] = [
    ("start", "coder", ""),
    ("coder", "tester", ""),
    ("tester", "coder", "FAIL"),
    ("tester", "ship", "PASS"),
    ("ship", "end", ""),
];

fn review_of(edges: &[Edge], nodes: &str, laps: i64) -> String {
    let loops =
        format!("  - {{ id: l, kind: bounded, members: [coder, tester], max_iter: {laps} }}\n");
    yaml_of(edges, nodes, &loops)
        .replace("when: { verdict: { eq: LIMIT } }", "limit: true")
        .replace("when: { verdict: { eq: ELSE } }", "else: true")
}

async fn review(laps: i64) -> World {
    launch(&review_of(&REVIEW, "coder, tester, ship", laps)).await
}

async fn lap(w: &World, lap: i64, verdict: &str) {
    end(w, false, "coder", lap, "x").await;
    end(w, false, "tester", lap, verdict).await;
}

async fn read(w: &World) -> serde_json::Value {
    let answer = pdo_run::application::run_branches::run_branches(&w.runs, "r1").await;
    assert_eq!(answer.status(), 200);
    let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

/// Each lap of an answer on one line: `3 taken verdict=PASS`.
fn lines(edge: &serde_json::Value) -> Vec<String> {
    let laps = edge["laps"].as_array().unwrap().iter();
    laps.map(|lap| {
        let mut line = Vec::new();
        line.extend(lap["lap"].as_i64().map(|n| n.to_string()));
        line.push(lap["outcome"].as_str().unwrap().to_string());
        line.extend((lap["forced"] == true).then(|| "forced".to_string()));
        for read in lap["read"].as_array().unwrap() {
            let value = read["value"].as_str().unwrap_or("?");
            line.push(format!("{}={value}", read["field"].as_str().unwrap()));
        }
        line.extend(lap["reason"].as_str().map(|why| format!("({why})")));
        line.join(" ")
    })
    .collect()
}

/// The answers of every edge from `from` to `to`.
async fn all(w: &World, from: &str, to: &str) -> Vec<Vec<String>> {
    let read = read(w).await;
    let edges = read["edges"].as_array().unwrap().iter();
    edges
        .filter(|e| e["source_node"] == from && e["target_node"] == to)
        .map(lines)
        .collect()
}

async fn laps(w: &World, from: &str, to: &str) -> Vec<String> {
    all(w, from, to).await.remove(0)
}

async fn waits(w: &World, from: &str, to: &str) -> serde_json::Value {
    let read = read(w).await;
    let mut edges = read["edges"].as_array().unwrap().iter();
    let edge = edges.find(|e| e["source_node"] == from && e["target_node"] == to);
    edge.unwrap()["waits_for"].clone()
}

#[tokio::test]
async fn a_loop_says_each_of_its_laps_the_latest_first() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "FAIL").await;
    lap(&w, 3, "PASS").await;
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);

    assert_eq!(
        laps(&w, "tester", "ship").await,
        [
            "3 taken verdict=PASS",
            "2 not_taken verdict=FAIL",
            "1 not_taken verdict=FAIL"
        ]
    );
    assert_eq!(
        laps(&w, "tester", "coder").await,
        [
            "3 not_taken verdict=PASS",
            "2 taken verdict=FAIL",
            "1 taken verdict=FAIL"
        ]
    );
    assert_eq!(
        laps(&w, "coder", "tester").await,
        ["3 taken", "2 taken", "1 taken"]
    );
    assert_eq!(laps(&w, "start", "coder").await, ["taken"]);
    assert_eq!(laps(&w, "ship", "end").await, ["taken"]);
}

#[tokio::test]
async fn a_lap_in_progress_is_not_judged_yet() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;

    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 pending", "1 not_taken verdict=FAIL"]
    );
    assert_eq!(laps(&w, "coder", "tester").await, ["2 pending", "1 taken"]);
    assert_eq!(laps(&w, "ship", "end").await, ["pending"]);
}

/// What the interface used to deduce: a target that ran says nothing of the edge.
#[tokio::test]
async fn a_target_reached_another_way_leaves_the_other_edge_not_taken() {
    let edges = [
        ("start", "tester", ""),
        ("start", "docs", ""),
        ("tester", "ship", "PASS"),
        ("tester", "ship", "MAYBE"),
        ("docs", "ship", ""),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "tester, docs, ship", "")).await;
    end(&w, false, "tester", 1, "FAIL").await;
    end(&w, false, "docs", 1, "x").await;
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);

    let refused = vec!["not_taken verdict=FAIL".to_string()];
    assert_eq!(
        all(&w, "tester", "ship").await,
        [refused.clone(), refused.clone()]
    );
    assert_eq!(laps(&w, "docs", "ship").await, ["taken"]);
}

#[tokio::test]
async fn two_edges_between_the_same_nodes_each_have_their_answer() {
    let edges = [
        ("start", "tester", ""),
        ("tester", "ship", "PASS"),
        ("tester", "ship", "MAYBE"),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "tester, ship", "")).await;
    end(&w, false, "tester", 1, "MAYBE").await;

    assert_eq!(
        all(&w, "tester", "ship").await,
        [["not_taken verdict=MAYBE"], ["taken verdict=MAYBE"]]
    );
}

#[tokio::test]
async fn an_else_says_the_value_its_sisters_read() {
    let mut edges = REVIEW;
    edges[3] = ("tester", "ship", "ELSE");
    let w = launch(&review_of(&edges, "coder, tester, ship", 3)).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "OK").await;

    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 taken verdict=OK", "1 not_taken verdict=FAIL"]
    );
}

/// `tester` also leads to `ask` when no lap is left.
async fn limited(laps: i64) -> World {
    let mut edges = REVIEW.to_vec();
    edges.extend([("tester", "ask", "LIMIT"), ("ask", "end", "")]);
    launch(&review_of(&edges, "coder, tester, ship, ask", laps)).await
}

#[tokio::test]
async fn the_edge_back_of_the_last_lap_leads_nowhere_and_the_limit_edge_is_taken() {
    let w = limited(2).await;
    lap(&w, 1, "FAIL").await;
    assert_eq!(
        laps(&w, "tester", "ask").await,
        ["2 pending", "1 not_taken"]
    );
    lap(&w, 2, "FAIL").await;
    end(&w, false, "ask", 1, "x").await;
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);

    assert_eq!(
        laps(&w, "tester", "coder").await,
        [
            "2 not_taken verdict=FAIL (no_lap_left)",
            "1 taken verdict=FAIL"
        ]
    );
    assert_eq!(
        laps(&w, "tester", "ask").await,
        ["2 taken verdict=FAIL", "1 not_taken"]
    );
    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 not_taken verdict=FAIL", "1 not_taken verdict=FAIL"]
    );
}

#[tokio::test]
async fn a_limit_edge_is_not_taken_when_the_loop_leaves_in_time() {
    let w = limited(2).await;
    lap(&w, 1, "PASS").await;
    end(&w, false, "ship", 1, "x").await;
    assert_eq!(laps(&w, "tester", "ask").await, ["1 not_taken"]);
    assert_eq!(laps(&w, "tester", "ship").await, ["1 taken verdict=PASS"]);
}

/// One more lap granted after the edge was followed: it was, and lap 2 opened one.
#[tokio::test]
async fn a_lap_granted_later_does_not_rewrite_the_limit_edge() {
    let w = limited(2).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "FAIL").await;
    let grant = serde_json::json!({
        "kind": "set_region_max_iter", "region_id": "l", "max_iter": 3
    });
    command(&w, grant).await;

    assert_eq!(
        laps(&w, "tester", "ask").await,
        ["3 pending", "2 taken verdict=FAIL", "1 not_taken"]
    );
}

#[tokio::test]
async fn a_forced_route_is_taken_and_names_who_its_target_waits_for() {
    let edges = [
        ("start", "tester", ""),
        ("start", "docs", ""),
        ("tester", "ship", "PASS"),
        ("docs", "ship", ""),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "tester, docs, ship", "")).await;
    end(&w, false, "tester", 1, "FAIL").await;
    let force = serde_json::json!({ "kind": "force_route", "from": "tester", "target": "ship" });
    command(&w, force).await;

    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["taken forced verdict=FAIL"]
    );
    assert_eq!(
        waits(&w, "tester", "ship").await,
        serde_json::json!(["docs"])
    );
    assert_eq!(laps(&w, "docs", "ship").await, ["pending"]);

    end(&w, false, "docs", 1, "x").await;
    assert_eq!(waits(&w, "tester", "ship").await, serde_json::json!([]));
}

/// The laps before the command were decided by the condition.
#[tokio::test]
async fn a_route_forced_out_of_a_loop_says_so_of_its_lap_only() {
    let w = review(2).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "FAIL").await;
    assert_eq!(state(&w, "r1").status, RunStatus::AwaitingUser);
    let force = serde_json::json!({ "kind": "force_route", "from": "tester", "target": "ship" });
    command(&w, force).await;

    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 taken forced verdict=FAIL", "1 not_taken verdict=FAIL"]
    );
    assert_eq!(
        laps(&w, "tester", "coder").await,
        [
            "2 not_taken verdict=FAIL (no_lap_left)",
            "1 taken verdict=FAIL"
        ]
    );
}

/// The same, forced from the loop.
#[tokio::test]
async fn a_route_forced_from_the_loop_is_taken_by_its_edge() {
    let w = review(2).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "FAIL").await;
    let force = serde_json::json!({ "kind": "force_route", "from": "l", "target": "ship" });
    command(&w, force).await;

    assert_eq!(
        laps(&w, "tester", "ship").await[0],
        "2 taken forced verdict=FAIL"
    );
}

#[tokio::test]
async fn a_taken_edge_names_the_branch_its_target_waits_for() {
    let edges = [
        ("start", "tester", ""),
        ("start", "docs", ""),
        ("tester", "ship", "PASS"),
        ("docs", "ship", ""),
        ("ship", "end", ""),
    ];
    let w = launch(&yaml_of(&edges, "tester, docs, ship", "")).await;
    end(&w, false, "tester", 1, "PASS").await;
    assert_eq!(laps(&w, "tester", "ship").await, ["taken verdict=PASS"]);
    assert_eq!(
        waits(&w, "tester", "ship").await,
        serde_json::json!(["docs"])
    );
}

#[tokio::test]
async fn an_output_that_is_gone_can_no_longer_be_judged() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "PASS").await;
    let gone = worktree(&w, "r1").join(".pdo/artifacts/tester/iter-1/out/output.md");
    std::fs::remove_file(gone).unwrap();

    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 taken verdict=PASS", "1 unknown (missing_output)"]
    );
    // Nothing to read on an unconditional edge.
    assert_eq!(laps(&w, "coder", "tester").await, ["2 taken", "1 taken"]);
}

/// Rewrite the pipeline of the Run on disk. The events of these tests are older than
/// any file: every lap over is a lap played before.
fn rewrite(w: &World, edited: impl Fn(String) -> String) {
    let path = w.repo.path().join(".pdo/runs/r1/pipeline.yaml");
    let yaml = std::fs::read_to_string(&path).unwrap();
    let after = edited(yaml.clone());
    assert_ne!(after, yaml);
    std::fs::write(&path, after).unwrap();
}

const CHANGED: &str = "unknown (pipeline_changed)";

#[tokio::test]
async fn a_condition_rewritten_since_can_no_longer_be_judged() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "PASS").await;
    let before = laps(&w, "tester", "coder").await;
    rewrite(&w, |yaml| yaml.replace("{ eq: PASS }", "{ eq: FAIL }"));

    assert_eq!(
        laps(&w, "tester", "ship").await,
        [format!("2 {CHANGED}"), format!("1 {CHANGED}")]
    );
    assert_eq!(laps(&w, "tester", "coder").await, before);
    assert_eq!(laps(&w, "coder", "tester").await, ["2 taken", "1 taken"]);

    // Written before the laps were played, it is the condition they were judged on.
    written(&w, std::time::UNIX_EPOCH);
    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 not_taken verdict=PASS", "1 taken verdict=FAIL"]
    );
}

#[tokio::test]
async fn an_edge_drawn_since_was_not_there_to_be_taken() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    rewrite(&w, |yaml| {
        let drawn = "  - source: { node: tester, port: out }\n    target: { node: ship, port: other }\nloops:";
        yaml.replace("loops:", drawn)
    });
    assert_eq!(
        all(&w, "tester", "ship").await,
        [
            vec!["2 pending".to_string(), "1 not_taken verdict=FAIL".into()],
            vec!["2 pending".to_string(), format!("1 {CHANGED}")],
        ]
    );
}

/// An `else` is decided by its sisters: one rewritten, or gone, decides otherwise.
#[tokio::test]
async fn an_else_whose_sister_changed_can_no_longer_be_judged() {
    let mut edges = REVIEW;
    edges[3] = ("tester", "ship", "ELSE");
    for (sister, other) in [("{ eq: FAIL }", "{ eq: OK }"), ("when:", "reason: x #")] {
        let w = launch(&review_of(&edges, "coder, tester, ship", 3)).await;
        lap(&w, 1, "OK").await;
        assert_eq!(laps(&w, "tester", "ship").await, ["1 taken verdict=OK"]);
        rewrite(&w, |yaml| yaml.replace(sister, other));
        assert_eq!(
            laps(&w, "tester", "ship").await,
            [format!("1 {CHANGED}")],
            "{other}"
        );
    }
}

/// Another number of laps does not say how the loop ended: only the laps it moves the
/// end of are concerned, and none that opened another one.
#[tokio::test]
async fn a_number_of_laps_changed_since_blurs_the_end_of_the_loop_only() {
    let w = limited(2).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "FAIL").await;
    end(&w, false, "ask", 1, "x").await;
    rewrite(&w, |yaml| yaml.replace("max_iter: 2", "max_iter: 4"));

    assert_eq!(
        laps(&w, "tester", "coder").await,
        [format!("2 {CHANGED}"), "1 taken verdict=FAIL".into()]
    );
    assert_eq!(
        laps(&w, "tester", "ask").await,
        [format!("2 {CHANGED}"), "1 not_taken".into()]
    );
    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 not_taken verdict=FAIL", "1 not_taken verdict=FAIL"]
    );
}

/// Date the pipeline of the Run.
fn written(w: &World, at: std::time::SystemTime) {
    let path = w.repo.path().join(".pdo/runs/r1/pipeline.yaml");
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(at).unwrap();
}

/// A Run launched before its rules were kept: once its pipeline is written again,
/// what its conditions were is lost.
#[tokio::test]
async fn an_older_run_edited_since_says_what_no_condition_decided() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    let forget = |e: &mut pdo_run::domain::event::Event| {
        if let Some(payload) = e.payload.as_mut().and_then(|p| p.as_object_mut()) {
            payload.remove("routing_rules");
        }
    };
    w.store.events.lock().unwrap().iter_mut().for_each(forget);
    written(&w, std::time::SystemTime::now());
    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 pending".to_string(), format!("1 {CHANGED}")]
    );
    assert_eq!(laps(&w, "coder", "tester").await, ["2 pending", "1 taken"]);

    written(&w, std::time::UNIX_EPOCH);
    let judged = ["2 pending", "1 not_taken verdict=FAIL"];
    assert_eq!(laps(&w, "tester", "ship").await, judged);

    // The watcher's own announcement dates an edit too, unless a prompt was written.
    for (kind, expected) in [("prompt", judged[1]), ("yaml", &format!("1 {CHANGED}"))] {
        let mut modified = event("r1", EventKind::PipelineModified, None);
        modified.payload = Some(serde_json::json!({ "kind": kind }));
        w.runs.append_event().execute(&modified).await.unwrap();
        assert_eq!(laps(&w, "tester", "ship").await[1], expected);
    }
}

/// A lap played again counts once, by its last outcome.
#[tokio::test]
async fn a_lap_played_again_is_judged_on_what_it_said_last() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    end(&w, false, "coder", 2, "x").await;
    ends_in_the_log(&w, "tester", 2, "PASS").await;
    assert_eq!(laps(&w, "tester", "ship").await[0], "2 taken verdict=PASS");
}

/// Lap `n` in the log, FAIL, and the next one opened.
async fn failed_lap_in_the_log(w: &World, n: i64) {
    let started = |node: &str, lap: i64| {
        let mut started = event("r1", EventKind::NodeStarted, Some(node));
        started.iter = Some(lap);
        started
    };
    let mut opened = event("r1", EventKind::LoopIterStarted, None);
    opened.payload = Some(serde_json::json!({
        "loop_node_id": "l", "iter": n + 1, "max_iter": MANY
    }));
    ends_in_the_log(w, "coder", n, "x").await;
    let append = w.runs.append_event();
    append.execute(&started("tester", n)).await.unwrap();
    ends_in_the_log(w, "tester", n, "FAIL").await;
    append.execute(&opened).await.unwrap();
    append.execute(&started("coder", n + 1)).await.unwrap();
}

const MANY: i64 = 150;

/// The time it takes is printed, and bounded far above what it is.
#[tokio::test]
async fn many_laps_are_read_in_one_pass() {
    let w = review(MANY).await;
    for n in 1..MANY {
        failed_lap_in_the_log(&w, n).await;
    }
    let begun = std::time::Instant::now();
    let read = laps(&w, "tester", "ship").await;
    let took = begun.elapsed();
    println!("{MANY} laps read in {took:?}");
    assert_eq!(read.len(), MANY as usize);
    assert_eq!(read[..2], ["150 pending", "149 not_taken verdict=FAIL"]);
    assert!(took.as_secs() < 5, "{took:?}");
}

/// `u` leads to `t` on GO only; the join `c` is fed by `b` and `t`.
#[tokio::test]
async fn a_branch_skipped_at_a_lap_is_not_taken_at_that_lap_only() {
    let edges = [
        ("start", "a", ""),
        ("a", "b", ""),
        ("a", "u", ""),
        ("u", "t", "GO"),
        ("t", "c", ""),
        ("b", "c", ""),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let loops = "  - { id: l, kind: bounded, members: [a, b, u, t, c], max_iter: 4 }\n";
    let w = launch(&yaml_of(&edges, "a, b, u, t, c", loops)).await;
    for (lap, go, verdict) in [(1, "GO", "FAIL"), (2, "NO", "FAIL"), (3, "GO", "PASS")] {
        end(&w, false, "a", lap, "x").await;
        end(&w, false, "b", lap, "x").await;
        end(&w, false, "u", lap, go).await;
        if go == "GO" {
            assert_eq!(laps(&w, "t", "c").await[0], format!("{lap} pending"));
            assert_eq!(waits(&w, "b", "c").await, serde_json::json!(["t"]));
            end(&w, false, "t", lap, "x").await;
        }
        end(&w, false, "c", lap, verdict).await;
    }
    assert_eq!(state(&w, "r1").status, RunStatus::Completed);

    assert_eq!(
        laps(&w, "u", "t").await,
        [
            "3 taken verdict=GO",
            "2 not_taken verdict=NO",
            "1 taken verdict=GO"
        ]
    );
    assert_eq!(
        laps(&w, "t", "c").await,
        ["3 taken", "2 not_taken", "1 taken"]
    );
    assert_eq!(laps(&w, "b", "c").await, ["3 taken", "2 taken", "1 taken"]);
}

/// `c` opens lap 2 while `slow` still plays lap 1: its edge is judged once it ends.
#[tokio::test]
async fn a_node_late_on_its_lap_is_judged_when_it_ends() {
    let edges = [
        ("start", "a", ""),
        ("a", "c", ""),
        ("a", "slow", ""),
        ("slow", "note", "KEEP"),
        ("c", "a", "FAIL"),
        ("c", "end", "PASS"),
    ];
    let loops = "  - { id: l, kind: bounded, members: [a, c, slow, note], max_iter: 3 }\n";
    let w = launch(&yaml_of(&edges, "a, c, slow, note", loops)).await;
    end(&w, false, "a", 1, "x").await;
    end(&w, false, "c", 1, "FAIL").await;
    assert_eq!(laps(&w, "slow", "note").await, ["2 pending", "1 pending"]);
    end(&w, false, "slow", 1, "KEEP").await;
    assert_eq!(laps(&w, "slow", "note").await[1], "1 taken verdict=KEEP");
    assert_eq!(laps(&w, "c", "a").await[1], "1 taken verdict=FAIL");
}

#[tokio::test]
async fn a_loop_closed_by_hand_opens_no_other_lap() {
    let w = review(3).await;
    end(&w, false, "coder", 1, "x").await;
    let close = serde_json::json!({ "kind": "end_region", "region_id": "l" });
    command(&w, close).await;
    end(&w, false, "tester", 1, "FAIL").await;

    assert_eq!(
        laps(&w, "tester", "coder").await,
        ["1 not_taken verdict=FAIL (loop_closed)"]
    );
}

/// Lap 2 played again from `tester`: what it said first is gone.
#[tokio::test]
async fn a_retry_answers_for_the_laps_it_played_again() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    lap(&w, 2, "PASS").await;
    end(&w, false, "ship", 1, "x").await;
    let retry = pdo_run::application::retry_node::RetryNode {
        run_id: "r1".into(),
        node_id: "tester".into(),
        iter: Some(2),
    };
    let answer = w
        .runs
        .retry_node(&pdo_kernel::Actor::LocalOperator, retry)
        .await;
    assert!(answer.status().is_success(), "{}", answer.status());
    settle().await;
    assert_eq!(
        laps(&w, "tester", "ship").await,
        ["2 pending", "1 not_taken verdict=FAIL"]
    );
    end(&w, false, "tester", 2, "FAIL").await;
    assert_eq!(
        laps(&w, "tester", "coder").await,
        ["3 pending", "2 taken verdict=FAIL", "1 taken verdict=FAIL"]
    );
}

/// Stopped for good, the Run judges nothing more.
#[tokio::test]
async fn a_cancelled_run_took_no_edge_of_a_node_that_never_ended() {
    let w = review(3).await;
    lap(&w, 1, "FAIL").await;
    command(&w, crate::end_race::cancel_run()).await;
    assert_eq!(
        laps(&w, "coder", "tester").await,
        ["2 not_taken", "1 taken"]
    );
    assert_eq!(laps(&w, "ship", "end").await, ["not_taken"]);
}
