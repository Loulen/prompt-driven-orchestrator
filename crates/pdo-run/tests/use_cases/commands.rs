//! What the operator asks of a Run, its commands and the buttons of a node: what each writes, and what
//! it answers (`play.rs` says how to read a play). A new command is a line in `EVERY_COMMAND` and a
//! gesture in the play of the Run it acts on.

use std::sync::Arc;
use std::time::Duration;

use pdo_kernel::{Actor, Operation, ResourceKind, Verb};
use pdo_run::application::scheduler::advance::advance_run;
use pdo_run::domain::event::EventKind;
use pdo_run::domain::state::{NodeStatus, RunStatus};
use serde_json::json;

use crate::fakes::*;
use crate::play::{plays, Play};

/// Every command with the least it needs, and what the authorization is asked about.
const EVERY_COMMAND: &[(&str, &str)] = &[
    (
        r#"{"kind": "mark_node_done", "node_id": "a"}"#,
        "node r1/a mark_node_done",
    ),
    (
        r#"{"kind": "release_node_completion", "node_id": "a"}"#,
        "node r1/a release_node_completion",
    ),
    (
        r#"{"kind": "extend_cycle", "node_id": "a", "additional_iter": 1}"#,
        "node r1/a extend_cycle",
    ),
    (
        r#"{"kind": "skip_node", "node_id": "a"}"#,
        "node r1/a skip_node",
    ),
    (
        r#"{"kind": "kill_node", "node_id": "a"}"#,
        "node r1/a kill_node",
    ),
    (
        r#"{"kind": "restart_node", "node_id": "a"}"#,
        "node r1/a restart_node",
    ),
    (
        r#"{"kind": "recover_node", "node_id": "a"}"#,
        "node r1/a recover_node",
    ),
    (
        r#"{"kind": "start_node", "node_id": "a"}"#,
        "node r1/a start_node",
    ),
    (
        r#"{"kind": "bump_region", "region_id": "fix", "additional_iter": 1}"#,
        "run r1 bump_region",
    ),
    (
        r#"{"kind": "end_region", "region_id": "fix"}"#,
        "run r1 end_region",
    ),
    (
        r#"{"kind": "set_region_max_iter", "region_id": "fix", "max_iter": 1}"#,
        "run r1 set_region_max_iter",
    ),
    (
        r#"{"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 1}"#,
        "run r1 set_region_max_cost",
    ),
    (
        r#"{"kind": "force_route", "from": "a", "target": "end"}"#,
        "run r1 force_route",
    ),
    (r#"{"kind": "pause_run"}"#, "run r1 pause_run"),
    (r#"{"kind": "resume_run"}"#, "run r1 resume_run"),
    (r#"{"kind": "cancel_run"}"#, "run r1 cancel_run"),
    (r#"{"kind": "reopen_run"}"#, "run r1 reopen_run"),
    (
        r#"{"kind": "inject_artifact", "path": "a", "content": ""}"#,
        "run r1 inject_artifact",
    ),
    (r#"{"kind": "rename_run"}"#, "run r1 rename_run"),
    (r#"{"kind": "cleanup_run"}"#, "run r1 cleanup_run"),
    // Retrying a teardown asks the right to archive.
    (r#"{"kind": "retry_teardown"}"#, "run r1 cleanup_run"),
    (r#"{"kind": "purge_caches"}"#, "run r1 purge_caches"),
    (r#"{"kind": "retry_all"}"#, "run r1 retry_all"),
    ("done a", "node r1/a complete"),
    ("release a", "node r1/a release_completion"),
    (r#"fail a {"reason": "broken"}"#, "node r1/a fail"),
    (r#"skip a {"reason": "nothing to do"}"#, "node r1/a skip"),
    ("start a", "node r1/a start"),
    ("stop a", "node r1/a stop"),
    ("retry a", "node r1/a retry"),
];

/// Each command and each button asks the authorization first, for who makes the gesture, and a refusal
/// writes nothing.
#[tokio::test(start_paused = true)]
async fn every_command_and_button_asks_the_authorization_first() {
    let mut play = Play::on("start -> a\na -> end").await;
    play.gesture("launch").await;
    *play.w.host.refuse.lock().unwrap() = true;
    let before = kinds(&play.w, "r1");
    let (run_id, node_id) = ("r1".to_string(), "b".to_string());
    let agent = Actor::Agent { run_id, node_id };
    let mut asked = String::new();
    let twice = EVERY_COMMAND.iter().chain(EVERY_COMMAND);
    for (i, (command, _)) in twice.enumerate() {
        if i == EVERY_COMMAND.len() {
            play.actor = agent.clone();
        }
        play.w.host.asked.lock().unwrap().clear();
        let answer = play.gesture(command).await;
        let refused = answer.contains("answered 403") && answer.contains("operation_refused");
        assert!(refused, "{command}: {answer}");
        for (actor, operation) in play.w.host.asked.lock().unwrap().iter() {
            assert_eq!(*actor, play.actor, "{command}");
            asked += &format!("{command} asks {}\n", told(operation));
        }
    }
    let expected: String = EVERY_COMMAND
        .iter()
        .map(|(command, operation)| format!("{command} asks {operation}\n"))
        .collect();
    pretty_assertions::assert_str_eq!(asked, expected.repeat(2));
    // A command that does not read is told so first, and nothing is asked.
    play.w.host.asked.lock().unwrap().clear();
    let answer = play.gesture(r#"{"kind": "ghost"}"#).await;
    assert!(answer.contains("answered 400"), "{answer}");
    assert!(play.w.host.asked.lock().unwrap().is_empty());
    assert_eq!(kinds(&play.w, "r1"), before);
}

fn told(operation: &Operation) -> String {
    let kind = match operation.resource {
        ResourceKind::Run => "run",
        ResourceKind::Node => "node",
        ref other => panic!("{other:?}"),
    };
    let Verb::Action(action) = &operation.verb else {
        panic!("{operation:?}");
    };
    let id = operation.target.as_deref().unwrap_or("?");
    format!("{kind} {id} {action}")
}

/// A command that does not read answers 400 with the first thing it lacks, and writes nothing.
#[tokio::test(start_paused = true)]
async fn commands_that_do_not_read() {
    plays(
        "start -> a\na -> end",
        r#"
> {"kind": "ghost"}
  answered 400 {"error":"unknown command: ghost"}
> {"kind": "mark_node_done"}
  answered 400 {"error":"node_id required for mark_node_done"}
> {"kind": "release_node_completion"}
  answered 400 {"error":"node_id required for release_node_completion"}
> {"kind": "extend_cycle"}
  answered 400 {"error":"node_id required for extend_cycle"}
> {"kind": "extend_cycle", "node_id": "a"}
  answered 400 {"error":"additional_iter required for extend_cycle"}
> {"kind": "extend_cycle", "node_id": "a", "additional_iter": 0}
  answered 400 {"error":"additional_iter must be positive"}
> {"kind": "skip_node"}
  answered 400 {"error":"node_id required for skip_node"}
> {"kind": "kill_node"}
  answered 400 {"error":"node_id required for kill_node"}
> {"kind": "restart_node"}
  answered 400 {"error":"node_id required for restart_node"}
> {"kind": "recover_node"}
  answered 400 {"error":"node_id required for recover_node"}
> {"kind": "start_node"}
  answered 400 {"error":"node_id required for start_node"}
> {"kind": "bump_region"}
  answered 400 {"error":"region_id required for bump_region"}
> {"kind": "bump_region", "region_id": "fix"}
  answered 400 {"error":"additional_iter required for bump_region"}
> {"kind": "bump_region", "region_id": "fix", "additional_iter": -1}
  answered 400 {"error":"additional_iter must be positive"}
> {"kind": "end_region"}
  answered 400 {"error":"region_id required for end_region"}
> {"kind": "set_region_max_iter"}
  answered 400 {"error":"region_id required for set_region_max_iter"}
> {"kind": "set_region_max_iter", "region_id": "fix"}
  answered 400 {"error":"max_iter required for set_region_max_iter"}
> {"kind": "set_region_max_iter", "region_id": "fix", "max_iter": 0}
  answered 400 {"error":"max_iter must be positive"}
> {"kind": "set_region_max_cost"}
  answered 400 {"error":"region_id required for set_region_max_cost"}
> {"kind": "set_region_max_cost", "region_id": "fix"}
  answered 400 {"error":"max_cost_usd required for set_region_max_cost (a positive amount in dollars, or null to remove the cap)"}
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 0}
  answered 400 {"error":"max_cost_usd must be a positive amount in dollars"}
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": "five"}
  answered 400 {"error":"max_cost_usd must be a positive amount in dollars, or null"}
> {"kind": "force_route"}
  answered 400 {"error":"from required for force_route"}
> {"kind": "force_route", "from": "a"}
  answered 400 {"error":"target required for force_route"}
> {"kind": "inject_artifact"}
  answered 400 {"error":"path required for inject_artifact"}
> {"kind": "inject_artifact", "path": "../x"}
  answered 400 {"error":"content required for inject_artifact"}
> {"kind": "inject_artifact", "path": "../../etc/passwd", "content": "x"}
  answered 400 {"error":"path traversal not allowed"}
> {"kind": "inject_artifact", "path": "/absolute/path.md", "content": "x"}
  answered 400 {"error":"path traversal not allowed"}
> {"kind": "inject_artifact", "path": "ok/../../../escape", "content": "x"}
  answered 400 {"error":"path traversal not allowed"}
"#,
    )
    .await;
}

/// What a command names must exist in the Run, whatever the Run is doing.
#[tokio::test(start_paused = true)]
async fn commands_on_what_the_run_does_not_have() {
    plays(
        r#"
start -> list
list -> work
work -> end
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#,
        r#"
> launch
  node_started list#1
> {"kind": "extend_cycle", "node_id": "ghost", "additional_iter": 2}
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> {"kind": "bump_region", "region_id": "ghost", "additional_iter": 2}
  answered 400 {"error":"region 'ghost' not found in pipeline"}
> {"kind": "end_region", "region_id": "ghost"}
  answered 400 {"error":"region 'ghost' not found in pipeline"}
> {"kind": "set_region_max_iter", "region_id": "ghost", "max_iter": 2}
  answered 400 {"error":"region 'ghost' not found in pipeline"}
> {"kind": "set_region_max_cost", "region_id": "ghost", "max_cost_usd": 2}
  answered 400 {"error":"region 'ghost' not found in pipeline"}
> {"kind": "set_region_max_cost", "region_id": "fan", "max_cost_usd": 2}
  answered 400 {"error":"region 'fan' is a collection: cost caps apply to bounded loops only"}
> {"kind": "force_route", "from": "ghost", "target": "end"}
  answered 400 {"error":"force_route source 'ghost' is neither a node nor a region in the pipeline"}
> {"kind": "force_route", "from": "list", "target": "ghost"}
  answered 400 {"error":"force_route target 'ghost' is not a node in the pipeline"}
> {"kind": "mark_node_done", "node_id": "ghost"}
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> {"kind": "restart_node", "node_id": "ghost"}
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> {"kind": "recover_node", "node_id": "ghost"}
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> {"kind": "start_node", "node_id": "ghost"}
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> {"kind": "skip_node", "node_id": "ghost"}
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> stop ghost
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in run state","node_id":"ghost"}
> retry ghost
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> start ghost
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
"#,
    )
    .await;
}

/// A Run that runs: what may be done to it, and what must wait for its end. Left open: what `resume_run`
/// answers when it wakes the Run and starts no node.
#[tokio::test(start_paused = true)]
async fn commands_on_a_run_that_runs() {
    plays(
        r#"
start -> work
work -> check
check -> work when {"ok": {"eq": false}}
check -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["work", "check"], "max_iter": 2}
"#,
        r#"
> launch
  node_started work#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> {"kind": "rename_run", "name": "Fix the login"}
  run_renamed {"name":"Fix the login"}
  answered 200 {"ok":true}
> {"kind": "rename_run"}
  run_renamed {"name":""}
  answered 200 {"ok":true}
> {"kind": "resume_run"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> {"kind": "reopen_run"}
  answered 409 {"error":"not_reopenable","message":"run r1 is Running: reopen_run only re-opens a terminal or incident-parked run"}
> {"kind": "retry_all"}
  answered 409 {"error":"retry_all requires a terminal state, run is Running"}
> {"kind": "purge_caches"}
  answered 409 {"error":"run is running: its build caches are in use"}
> {"kind": "extend_cycle", "node_id": "work", "additional_iter": 2}
  answered 409 {"error":"node 'work' is a member of loop region 'fix'; use bump_region with region_id 'fix'"}
> {"kind": "start_node", "node_id": "work"}
  answered 409 {"error":"node is already running"}
> start work
  answered 409 {"error":"node is already running"}
> {"kind": "mark_node_done", "node_id": "work"}
  answered 409 {"error":"missing_outputs","missing":["out"],"recoverable":true}
> done work
  answered 409 {"error":"missing_outputs","missing":["out"],"recoverable":true}
> {"kind": "set_region_max_iter", "region_id": "fix", "max_iter": 3}
  command_issued {"command":"set_region_max_iter","max_iter":3,"region_id":"fix"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> work
  node_completed work#1
  node_started check#1
     - in: read work#1/out
> check {"ok": false}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_started work#2
     - in: read check#1/out
> {"kind": "restart_node", "node_id": "work", "iter": 1}
  answered 409 {"error":"restart_refused","message":"node work iter 2 is still live: refusing concurrent iter 1","recoverable":true,"session_killed":false}
> work
  node_completed work#2
  node_started check#2
     - in: read work#2/out
> check {"ok": false}
  node_completed check#2
  loop_iter_started {"iter":3,"loop_node_id":"fix","max_iter":3}
  node_started work#3
     - in: read check#2/out
> work
  node_completed work#3
  node_started check#3
     - in: read work#3/out
> {"kind": "end_region", "region_id": "fix", "additional_iter": 5}
  command_issued {"command":"end_region","region_id":"fix"}
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> {"kind": "pause_run"}
  run_paused
  (paused)
  answered 200 {"ok":true}
> {"kind": "pause_run"}
  (paused)
  answered 409 {"error":"cannot pause run in Paused state"}
> {"kind": "resume_run"}
  run_resumed
  answered 200 ?
> check {"ok": true}
  node_completed check#3
  run_completed
  (completed)
> {"kind": "pause_run"}
  (completed)
  answered 409 {"error":"cannot pause run in Completed state"}
> {"kind": "resume_run"}
  (completed)
  answered 200 {"noop":true,"ok":true,"reason":"run completed"}
> stop work
  (completed)
  answered 409 {"error":"node is not running"}
> {"kind": "cleanup_run", "dry_run": true}
  (completed)
  answered 200 {"dry_run":true,"retained":true,"runs":[],"would_archive":["r1"]}
> {"kind": "retry_teardown"}
  (completed)
  answered 409 {"error":"run is not archived: only the teardown of an archived run can be retried"}
> {"kind": "cleanup_run"}
  run_archived
  (archived)
  answered 200 {"archived_children":[],"status":"archived"}
> {"kind": "rename_run", "name": "too late"}
  run_renamed {"name":"too late"}
  (archived)
  answered 200 {"ok":true}
> {"kind": "reopen_run"}
  (archived)
  answered 409 {"error":"not_reopenable","message":"run r1 is Archived: reopen_run only re-opens a terminal or incident-parked run"}
"#,
    )
    .await;
    // A node that ends during a pause: what comes after it starts with the Run, and the answer names it.
    plays(
        "start -> a\na -> b\nb -> end",
        r#"
> launch
  node_started a#1
> {"kind": "pause_run"}
  run_paused
  (paused)
  answered 200 {"ok":true}
> a
  node_completed a#1
  (paused)
> {"kind": "resume_run"}
  run_resumed
  node_started b#1
     - in: read a#1/out
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"b"}]}
"#,
    )
    .await;
}

/// The commands on a loop are kept when the graph of the Run cannot be read: they wait in its log.
#[tokio::test(start_paused = true)]
async fn a_loop_commanded_when_the_graph_cannot_be_read() {
    let play = Play::on("start -> a\na -> end").await;
    play.gesture("launch").await;
    std::fs::remove_file(play.w.repo.path().join(".pdo/runs/r1/pipeline.yaml")).unwrap();
    for (command, _) in EVERY_COMMAND.iter().filter(|(c, _)| c.contains("_region")) {
        let before = kinds(&play.w, "r1").len();
        let answer = play.gesture(command).await;
        assert!(answer.contains("answered 200"), "{command}: {answer}");
        let written = &kinds(&play.w, "r1")[before..];
        assert_eq!(written, [EventKind::CommandIssued], "{command}");
    }
}

/// What is wrong with a node, and each way out of it.
#[tokio::test(start_paused = true)]
async fn a_node_that_failed_or_died() {
    const GRAPH: &str = "start -> a\na -> b\nb -> end";
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
> {"kind": "kill_node", "node_id": "a"}
  node_failed a#1 {"reason":"killed via kill_node command","source":"kill_node"}
  command_issued a#1 {"command":"kill_node","iter":1,"node_id":"a"}
  answered 200 {"ok":true}
> {"kind": "kill_node", "node_id": "a"}
  command_issued a#1 {"command":"kill_node","iter":1,"node_id":"a"}
  answered 200 {"noop":true,"ok":true,"reason":"node a iter 1 is already terminal: failure ignored"}
> {"kind": "restart_node", "node_id": "a"}
  command_issued a#1 {"command":"restart_node","iter":1,"node_id":"a"}
  node_started a#1
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"a"}]}
> a
  node_completed a#1
  node_started b#1
     - in: read a#1/out
> {"kind": "kill_node", "node_id": "a"}
  command_issued a#1 {"command":"kill_node","iter":1,"node_id":"a"}
  answered 200 {"noop":true,"ok":true,"reason":"node a iter 1 is already terminal: failure ignored"}
> {"kind": "restart_node", "node_id": "a"}
  answered 409 {"error":"restart_refused","message":"node a iter 1 already completed: refusing to re-run it","recoverable":true,"session_killed":false}
> {"kind": "recover_node", "node_id": "a"}
  answered 409 {"error":"recover_refused","mechanism":"reattach","message":"node a iter 1 already completed: refusing to re-run it","recoverable":true}
> b
  node_completed b#1
  run_completed
  (completed)
> {"kind": "restart_node", "node_id": "a"}
  (completed)
  answered 409 {"error":"restart_refused","message":"node a iter 1 already completed: refusing to re-run it","recoverable":true,"session_killed":false}
> {"kind": "recover_node", "node_id": "a"}
  (completed)
  answered 409 {"error":"recover_refused","mechanism":"reattach","message":"node a iter 1 already completed: refusing to re-run it","recoverable":true}
"#,
    )
    .await;
    // The agent says it cannot, then the daemon loses its session: the operator takes it up again. A
    // command that names no lap is about the first one.
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
> fail a {"reason": "broken"}
  node_failed a#1 {"reason":"broken"}
  run_interrupted {"reason":"agent_fail_awaiting: node a failed (awaiting your confirmation): broken","reason_code":"agent_fail_awaiting"}
  (awaiting_user)
  answered 200 ok
> retry a
  command_issued {"command":"reopen_run"}
  node_invalidated a, b, end
  node_started a#2
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["b","end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"a"}]}
> {"kind": "kill_node", "node_id": "a"}
  command_issued a#1 {"command":"kill_node","iter":1,"node_id":"a"}
  answered 200 {"noop":true,"ok":true,"reason":"node a iter 1 has no started iteration: failure ignored"}
> {"kind": "kill_node", "node_id": "a", "iter": 2}
  node_failed a#2 {"reason":"killed via kill_node command","source":"kill_node"}
  command_issued a#2 {"command":"kill_node","iter":2,"node_id":"a"}
  answered 200 {"ok":true}
> {"kind": "restart_node", "node_id": "a", "iter": 2}
  command_issued a#2 {"command":"restart_node","iter":2,"node_id":"a"}
  node_started a#2
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"a"}]}
> node_interrupted a#2 {"reason": "session died"}
  node_interrupted a#2 {"reason":"session died"}
  (awaiting_user)
> {"kind": "recover_node", "node_id": "a", "iter": 2}
  command_issued {"command":"reopen_run"}
  command_issued a#2 {"command":"recover_node","iter":2,"mechanism":"restart_with_artifacts","node_id":"a","reason":"no conversation to resume: the session died before its agent wrote one, so the node starts fresh with its partial artifacts"}
  command_issued a#2 {"command":"restart_node","iter":2,"node_id":"a"}
  node_started a#2
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"mechanism":"restart_with_artifacts","ok":true,"reason":"no conversation to resume: the session died before its agent wrote one, so the node starts fresh with its partial artifacts","reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"a"}]}
> a
  node_completed a#2
  node_started b#1
     - in: read a#2/out
> run_failed
  run_failed
  (failed)
> retry b
  command_issued {"command":"reopen_run"}
  node_stopped b#1 {"reason":"stopped_by_user"}
  node_invalidated b, end
  node_started b#2
     - in: read a#2/out
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"b"}]}
> b
  node_completed b#2
  run_completed
  (completed)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
> node_failed a#1 {"reason": "out of credit"}
  node_failed a#1 {"reason":"out of credit"}
> run_failed
  run_failed
  (failed)
> {"kind": "restart_node", "node_id": "a"}
  command_issued {"command":"reopen_run"}
  command_issued a#1 {"command":"restart_node","iter":1,"node_id":"a"}
  node_started a#1
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"a"}]}
> a
  node_completed a#1
  node_started b#1
     - in: read a#1/out
> skip b {"reason": "nothing to do"}
  node_completed b#1 {"ends_run":true,"reason":"nothing to do","skipped":true}
  run_skipped {"reason":"nothing to do"}
  (skipped)
  answered 200 {"ok":true,"reason":"nothing to do","skipped":true}
"#,
    )
    .await;
}

/// The buttons of a node: Stop only what runs, Retry anything, with all that came after it.
#[tokio::test(start_paused = true)]
async fn the_buttons_of_a_node() {
    plays(
        "start -> a\na -> b\nb -> c\nc -> end\nstart -> aside\naside -> end",
        r#"
> launch
  node_started a#1
  node_started aside#1
> stop a
  node_stopped a#1 {"reason":"stopped_by_user"}
  answered 200 {"ok":true}
> stop a
  answered 409 {"error":"node is not running"}
> retry a
  node_invalidated a, b, c, end
  node_started a#2
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["b","c","end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"a"}]}
> preview a
  answered 200 {"affected_count":0,"downstream":["b","c","end"],"sessions_ended":[{"iter":2,"node_id":"a"}],"with_artifacts":[]}
> a
  node_completed a#2
  node_started b#1
     - in: read a#2/out
> b
  node_completed b#1
  node_started c#1
     - in: read b#1/out
> preview a
  answered 200 {"affected_count":2,"downstream":["b","c","end"],"sessions_ended":[{"iter":1,"node_id":"c"}],"with_artifacts":["b","c"]}
> retry a
  node_stopped c#1 {"reason":"stopped_by_user"}
  node_invalidated a, b, c, end
  node_started a#3
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["b","c","end"],"iter":3,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":3,"node_id":"a"}]}
> preview a
  answered 200 {"affected_count":0,"downstream":["b","c","end"],"sessions_ended":[{"iter":3,"node_id":"a"}],"with_artifacts":[]}
> retry c
  node_invalidated c, end
  node_started c#2
     - in: not available yet — its upstream b has produced nothing in this Run. Work without it.
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"c"}]}
> preview c
  answered 200 {"affected_count":0,"downstream":["end"],"sessions_ended":[{"iter":2,"node_id":"c"}],"with_artifacts":[]}
> preview ghost
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
"#,
    )
    .await;
    // In a loop the same lap is played again, and what it had written no longer counts.
    plays(
        r#"
start -> work
work -> check
check -> work when {"ok": {"eq": false}}
check -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["work", "check"], "max_iter": 2}
"#,
        r#"
> launch
  node_started work#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> work
  node_completed work#1
  node_started check#1
     - in: read work#1/out
> stop check
  node_stopped check#1 {"reason":"stopped_by_user"}
  answered 200 {"ok":true}
> retry work
  node_invalidated check, end, work
  node_started work#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["check","end"],"iter":1,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"work"}]}
> done work
  answered 409 {"error":"missing_outputs","missing":["out"],"recoverable":true}
"#,
    )
    .await;
    // None of them starts anything in a Run on pause. Left open: what `resume_run` answers when it wakes
    // the Run and starts no node.
    plays(
        "start -> a\na -> b\nb -> end",
        r#"
> launch
  node_started a#1
> a
  node_completed a#1
  node_started b#1
     - in: read a#1/out
> {"kind": "pause_run"}
  run_paused
  (paused)
  answered 200 {"ok":true}
> retry a
  (paused)
  answered 409 {"error":"retry_refused","message":"run r1 is Paused: no scheduling on a non-running run — resume the run first","recoverable":true,"session_killed":false}
> stop b
  node_stopped b#1 {"reason":"stopped_by_user"}
  (paused)
  answered 200 {"ok":true}
> start b
  (paused)
  answered 409 {"error":"run r1 is Paused: no scheduling on a non-running run — resume the run first"}
> {"kind": "resume_run"}
  run_resumed
  answered 200 ?
> sweep
  run_interrupted {"reason":"run_stalled: no live node and nothing schedulable; blocked behind: b","reason_code":"run_stalled"}
  (awaiting_user)
"#,
    )
    .await;
}

/// A Retry refused leaves an ended Run ended: its reopening is written with it, never ahead of a refusal.
#[tokio::test(start_paused = true)]
async fn a_retry_refused_on_a_run_that_is_over() {
    // Its sandbox never came up; its graph cannot be read any more; its node has left the graph.
    let mut told = String::new();
    for what in ["sandbox", "unreadable", "removed"] {
        let play = Play::on("start -> a\na -> end").await;
        let run_dir = play.w.repo.path().join(".pdo/runs/r1");
        match what {
            "sandbox" => {
                let mut events = play.w.store.events.lock().unwrap();
                events[0].payload.as_mut().unwrap()["sandbox"] = json!("full");
                let mut preparing = event("r1", EventKind::SandboxPrepStarted, None);
                preparing.id = Some(events.len() as i64 + 1);
                events.push(preparing);
            }
            "unreadable" => {
                play.gesture("launch").await;
                std::fs::remove_file(run_dir.join("pipeline.yaml")).unwrap();
            }
            _ => {
                play.gesture("launch").await;
                let without = crate::graph_text::pipeline("start -> b\nb -> end").to_string();
                std::fs::write(run_dir.join("pipeline.yaml"), without).unwrap();
            }
        }
        play.gesture("run_failed").await;
        let before = kinds(&play.w, "r1");
        let here = play.w.repo.path().display().to_string();
        let answer = play.gesture("retry a").await.replace(&here, "HERE");
        told += &format!("{what}\n{answer}");
        assert_eq!(kinds(&play.w, "r1"), before, "{what}");
        assert_eq!(state(&play.w, "r1").status, RunStatus::Failed, "{what}");
    }
    pretty_assertions::assert_str_eq!(
        told,
        r#"sandbox
  answered 409 {"error":"sandbox_prep_not_ready","message":"sandbox prep for run r1 (profile `full`) did not finish: its container never came up. Resume or reopen the run to prepare it again","recoverable":true,"session_killed":false}
unreadable
  answered 500 {"error":"cannot read pipeline","path":"HERE/.pdo/pipelines/played.yaml","reason":"No such file or directory (os error 2)"}
removed
  answered 404 {"error":"node_not_found","message":"node 'a' not found in the run's pipeline","node_id":"a","recoverable":true,"session_killed":false}
"#
    );
}

/// The operator gives a Run the file it waits for, or its loop the laps it lacks. `resume_run` and
/// `reopen_run` name the node they start again (CORE-655). Left open: what `force_route` answers when
/// it ends the Run.
#[tokio::test(start_paused = true)]
async fn a_run_that_waits_for_the_operator() {
    plays(
        "start -> a\na -> end",
        r#"
> launch
  node_started a#1
> {"kind": "inject_artifact", "path": "a/iter-1/out/output.md", "content": "by hand"}
  command_issued {"command":"inject_artifact","path":"a/iter-1/out/output.md"}
  answered 200 {"ok":true}
> {"kind": "cancel_run"}
  run_paused
  node_stopped a#1 {"reason":"stopped_by_user"}
  run_halted {"command":"cancel_run","message":"cancelled"}
  (halted)
  answered 200 {"reason":"cancelled","status":"halted","stopped":["a"]}
> {"kind": "cancel_run"}
  (halted)
  answered 409 {"error":"cannot cancel run in Halted state"}
> {"kind": "resume_run"}
  command_issued {"command":"resume_run"}
  node_started a#1
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"a"}]}
> {"kind": "mark_node_done", "node_id": "a"}
  node_completed a#1 {"source":"mark_node_done"}
  command_issued a#1 {"command":"mark_node_done","iter":1,"node_id":"a"}
  run_completed
  (completed)
  answered 200 {"ok":true}
"#,
    )
    .await;
    // What a file unlocks: the Run its routing had parked. So does a route given by hand.
    plays(
        "start -> a\na -> end when {\"ok\": {\"eq\": true}}",
        r#"
> launch
  node_started a#1
> a {"ok": false}
  node_completed a#1
  run_interrupted {"reason":"unrouted: node 'a' (iter 1) completed but conditional routing suppressed every path to End (no live branch reaches End). Candidate edges:\n  - a.out -> end  when ok:   eq: true  => not fired (read ok=false)\nRoute it explicitly with force_route (source 'a' -> a target), or adjust the verdict the edges read.","reason_code":"unrouted"}
  (awaiting_user)
> {"kind": "inject_artifact", "path": "a/iter-1/out/output.md", "content": "---\nok: true\n---\n"}
  command_issued {"command":"inject_artifact","path":"a/iter-1/out/output.md"}
  command_issued {"command":"reopen_run"}
  run_completed
  (completed)
  answered 200 {"ok":true}
"#,
    )
    .await;
    plays(
        "start -> a\na -> end when {\"ok\": {\"eq\": true}}",
        r#"
> launch
  node_started a#1
> a {"ok": false}
  node_completed a#1
  run_interrupted {"reason":"unrouted: node 'a' ?
  (awaiting_user)
> {"kind": "force_route", "from": "a", "target": "end"}
  command_issued {"command":"force_route","from":"a","target":"end"}
  command_issued {"command":"resume_run"}
  run_completed
  (completed)
  answered 200 ?
"#,
    )
    .await;
    // A loop at its bound, given one more lap: it starts at once.
    plays(
        r#"
start -> work
work -> check
check -> work when {"ok": {"eq": false}}
check -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["work", "check"], "max_iter": "$MAX"}
set {"variables": {"MAX": 1}}
"#,
        r#"
> launch
  node_started work#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> work
  node_completed work#1
  node_started check#1
     - in: read work#1/out
> check {"ok": false}
  node_completed check#1
  run_interrupted {"reason":"exhausted — unrouted: bounded region 'fix' reached max_iter 1 with the continuation condition still true and no matching exit edge. Exit edges:\n  - check.out -> end  when ok:   eq: true  => not fired (read ok=false)\nRaise the cap with set_region_max_iter, or route the exit with force_route (source 'fix' -> a target).","reason_code":"region_exhausted","region_id":"fix"}
  (awaiting_user)
> {"kind": "bump_region", "region_id": "fix", "additional_iter": 1}
  command_issued {"additional_iter":1,"command":"bump_region","region_id":"fix"}
  command_issued {"command":"resume_run"}
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":2}
  node_started work#2
     - in: read check#1/out
  answered 200 {"ok":true,"spawned":[{"iter":2,"node_id":"work"}]}
"#,
    )
    .await;
    // A Run given back to the operator, and the node that held it.
    plays(
        "start -> a\na -> end",
        r#"
> launch
  node_started a#1
> node_interrupted a#1 {"reason": "gone"}
  node_interrupted a#1 {"reason":"gone"}
  (awaiting_user)
> run_interrupted {"reason": "run_stalled: blocked behind: a", "reason_code": "run_stalled"}
  run_interrupted {"reason":"run_stalled: blocked behind: a","reason_code":"run_stalled"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started a#1
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"a"}]}
"#,
    )
    .await;
}

/// The operator gives up on the result of a node that ended without one, stopped or interrupted: it
/// is skipped at once, whatever the other nodes of the Run do (CORE-658). Given nothing in its place,
/// it leaves an empty file, which a play tells like a missing one.
#[tokio::test(start_paused = true)]
async fn a_node_that_ended_is_skipped_by_hand() {
    const JOIN: &str = r#"
start -> a
start -> b
a -> c.from_a
b -> c.from_b
c -> end
"#;
    plays(
        JOIN,
        r#"
> launch
  node_started a#1
  node_started b#1
> stop a
  node_stopped a#1 {"reason":"stopped_by_user"}
  answered 200 {"ok":true}
> {"kind": "mark_node_done", "node_id": "a"}
  answered 409 {"error":"completion_rejected","message":"node a iter 1 is Stopped: cannot complete","recoverable":false}
> {"kind": "skip_node", "node_id": "a", "iter": 1, "overrides": {"out": "by hand"}}
  node_completed a#1 {"override_ports":["out"],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued a#1 {"command":"skip_node","iter":1,"node_id":"a"}
  answered 200 {"ok":true,"skipped":true}
> b
  node_completed b#1
  node_started c#1
     - from_a: read a#1/out
     - from_b: read b#1/out
> c
  node_completed c#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Once the Run is parked behind it, too.
    plays(
        JOIN,
        r#"
> launch
  node_started a#1
  node_started b#1
> stop a
  node_stopped a#1 {"reason":"stopped_by_user"}
  answered 200 {"ok":true}
> b
  node_completed b#1
> sweep
  run_interrupted {"reason":"run_stalled: no live node and nothing schedulable; blocked behind: a","reason_code":"run_stalled"}
  (awaiting_user)
> {"kind": "skip_node", "node_id": "a"}
  command_issued {"command":"reopen_run"}
  node_completed a#1 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued a#1 {"command":"skip_node","iter":1,"node_id":"a"}
  node_started c#1
     - from_a: read a#1/out (NO SUCH FILE)
     - from_b: read b#1/out
  answered 200 {"ok":true,"skipped":true}
"#,
    )
    .await;
    // Two sessions died: the Run waits for its user until neither is left.
    plays(
        JOIN,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_interrupted a#1 {"reason": "session_died: gone"}
  node_interrupted a#1 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "skip_node", "node_id": "a"}
  command_issued {"command":"reopen_run"}
  node_completed a#1 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued a#1 {"command":"skip_node","iter":1,"node_id":"a"}
  answered 200 {"ok":true,"skipped":true}
> node_interrupted b#1 {"reason": "session_died: gone"}
  node_interrupted b#1 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "skip_node", "node_id": "b"}
  command_issued {"command":"reopen_run"}
  node_completed b#1 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued b#1 {"command":"skip_node","iter":1,"node_id":"b"}
  node_started c#1
     - from_a: read a#1/out (NO SUCH FILE)
     - from_b: read b#1/out (NO SUCH FILE)
  answered 200 {"ok":true,"skipped":true}
"#,
    )
    .await;
    plays(
        JOIN,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_interrupted a#1 {"reason": "session_died: gone"}
  node_interrupted a#1 {"reason":"session_died: gone"}
  (awaiting_user)
> node_interrupted b#1 {"reason": "session_died: gone"}
  node_interrupted b#1 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "skip_node", "node_id": "a"}
  command_issued {"command":"reopen_run"}
  node_completed a#1 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued a#1 {"command":"skip_node","iter":1,"node_id":"a"}
  (awaiting_user)
  answered 200 {"ok":true,"skipped":true}
> {"kind": "skip_node", "node_id": "b"}
  command_issued {"command":"reopen_run"}
  node_completed b#1 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued b#1 {"command":"skip_node","iter":1,"node_id":"b"}
  node_started c#1
     - from_a: read a#1/out (NO SUCH FILE)
     - from_b: read b#1/out (NO SUCH FILE)
  answered 200 {"ok":true,"skipped":true}
"#,
    )
    .await;
    // One lap of a collection: what follows it starts.
    plays(
        r#"
start -> gen
gen -> item
item -> last
last -> end
loop {"id": "fan", "kind": "collection", "members": ["item"], "over": "topics"}
"#,
        r#"
> launch
  node_started gen#1
> gen {"topics": ["x", "y"]}
  node_completed gen#1
  collection_started {"entry":"item","members":["item"],"region_id":"fan","total_items":2}
  node_started item#1
     item 1 of 2: x
     - in: read gen#1/out
  node_started item#2
     item 2 of 2: y
     - in: read gen#1/out
> stop item
  node_stopped item#2 {"reason":"stopped_by_user"}
  answered 200 {"ok":true}
> item#1
  node_completed item#1
> {"kind": "skip_node", "node_id": "item", "iter": 2}
  node_completed item#2 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued item#2 {"command":"skip_node","iter":2,"node_id":"item"}
  collection_done {"region_id":"fan"}
  node_started last#1
     - in (accumulated): read all of these files:
       - item#1/out
       - item#2/out (NO SUCH FILE)
  answered 200 {"ok":true,"skipped":true}
"#,
    )
    .await;
    // What is given in its place is what the next node reads.
    let play = Play::on(JOIN).await;
    for gesture in [
        "launch",
        "stop a",
        r#"{"kind": "skip_node", "node_id": "a", "overrides": {"out": "by hand"}}"#,
    ] {
        play.gesture(gesture).await;
    }
    assert_eq!(state(&play.w, "r1").nodes["a"].status, NodeStatus::Skipped);
    let given = worktree(&play.w, "r1").join(".pdo/artifacts/a/iter-1/out/output.md");
    assert_eq!(std::fs::read_to_string(given).unwrap(), "by hand");
}

/// A Run parked by dead sessions is reopened: each of them starts again on its own lap, nothing else
/// does, and the answer names them (CORE-655).
#[tokio::test(start_paused = true)]
async fn a_run_reopened_after_its_sessions_died() {
    const LOOP: &str = r#"
start -> w
w -> c
c -> w when {"verdict": {"eq": "FAIL"}}
c -> end when {"verdict": {"eq": "PASS"}}
loop {"id": "turn", "kind": "bounded", "members": ["w", "c"], "max_iter": 5}
"#;
    plays(
        LOOP,
        r#"
> launch
  node_started w#1
     - in: not available yet — its upstream c has produced nothing in this Run. Work without it.
> w
  node_completed w#1
  node_started c#1
     - in: read w#1/out
> c {"verdict": "FAIL"}
  node_completed c#1
  loop_iter_started {"iter":2,"loop_node_id":"turn","max_iter":5}
  node_started w#2
     - in: read c#1/out
> session w dies
> sweep
  node_interrupted w#2 {"diagnostics":{"correlated_deaths":0,"harness_error":null,"tmux_server_alive":true},"reason":"session_died: tmux session pdo-r1-w-iter-2 no longer exists · it ended within 2 s of its start: check that its harness is logged in and knows the node's model"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started w#2
     - in: read c#1/out
  answered 200 {"ok":true,"spawned":[{"iter":2,"node_id":"w"}]}
> w
  node_completed w#2
  node_started c#2
     - in: read w#2/out
> node_interrupted c#2 {"reason": "session_died: gone"}
  node_interrupted c#2 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started c#2
     - in: read w#2/out
  answered 200 {"ok":true,"spawned":[{"iter":2,"node_id":"c"}]}
"#,
    )
    .await;
    // Its next lap could not be launched: that lap starts, the one before is not run again (CORE-684).
    plays(
        LOOP,
        r#"
> launch
  node_started w#1
     - in: not available yet — its upstream c has produced nothing in this Run. Work without it.
> w
  node_completed w#1
  node_started c#1
     - in: read w#1/out
> c answers {"verdict": "FAIL"}
  node_completed c#1
> loop_iter_started {"loop_node_id": "turn", "iter": 2, "max_iter": 5}
  loop_iter_started {"iter":2,"loop_node_id":"turn","max_iter":5}
> node_interrupted w#2 {"reason": "spawn_aborted: no binary"}
  node_interrupted w#2 {"reason":"spawn_aborted: no binary"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started w#2
     - in: read c#1/out
  answered 200 {"ok":true,"spawned":[{"iter":2,"node_id":"w"}]}
"#,
    )
    .await;
    // Its first launch failed: Start opens lap 1, not lap 2.
    plays(
        "start -> a\na -> end",
        r#"
> node_interrupted a#1 {"reason": "spawn_aborted: no binary"}
  node_interrupted a#1 {"reason":"spawn_aborted: no binary"}
  (awaiting_user)
> {"kind": "start_node", "node_id": "a"}
  command_issued {"command":"reopen_run"}
  command_issued a {"command":"start_node","node_id":"a","override_ports":null}
  node_started a#1
  answered 200 {"iter":1,"ok":true}
"#,
    )
    .await;
    // The dead laps of a collection, and only them: the second time, lap 2 lives on.
    plays(
        r#"
start -> plan
plan -> fan
fan -> end
loop {"id": "items", "kind": "collection", "members": ["fan"], "over": "items"}
"#,
        r#"
> launch
  node_started plan#1
> plan {"items": ["x", "y", "z"]}
  node_completed plan#1
  collection_started {"entry":"fan","members":["fan"],"region_id":"items","total_items":3}
  node_started fan#1
     item 1 of 3: x
     - in: read plan#1/out
  node_started fan#2
     item 2 of 3: y
     - in: read plan#1/out
  node_started fan#3
     item 3 of 3: z
     - in: read plan#1/out
> fan#1
  node_completed fan#1
> node_interrupted fan#3 {"reason": "session_died: gone"}
  node_interrupted fan#3 {"reason":"session_died: gone"}
  (awaiting_user)
> node_interrupted fan#2 {"reason": "session_died: gone"}
  node_interrupted fan#2 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started fan#2
     item 2 of 3: y
     - in: read plan#1/out
  node_started fan#3
     item 3 of 3: z
     - in: read plan#1/out
  answered 200 {"ok":true,"spawned":[{"iter":2,"node_id":"fan"},{"iter":3,"node_id":"fan"}]}
> node_interrupted fan#3 {"reason": "session_died: gone"}
  node_interrupted fan#3 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started fan#3
     item 3 of 3: z
     - in: read plan#1/out
  answered 200 {"ok":true,"spawned":[{"iter":3,"node_id":"fan"}]}
> sweep
"#,
    )
    .await;
    const PAIR: &str = "start -> a\nstart -> b\na -> end\nb -> end";
    // Its neighbours are left alone, at work or waiting for their user: `sweep` finds their sessions.
    plays(
        PAIR,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_interrupted a#1 {"reason": "session_died: gone"}
  node_interrupted a#1 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started a#1
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"a"}]}
> sweep
> node_awaiting_user b#1 {"cause": "declared", "message": "Which one?"}
  node_awaiting_user b#1 {"cause":"declared","message":"Which one?"}
  (awaiting_user)
> node_interrupted a#1 {"reason": "session_died: gone"}
  node_interrupted a#1 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started a#1
  (awaiting_user)
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"a"}]}
> sweep
  (awaiting_user)
"#,
    )
    .await;
    // Taken up again alone, one of two leaves the other in sight; only the reopening starts it.
    plays(
        PAIR,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_interrupted a#1 {"reason": "session_died: gone"}
  node_interrupted a#1 {"reason":"session_died: gone"}
  (awaiting_user)
> node_interrupted b#1 {"reason": "session_died: gone"}
  node_interrupted b#1 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "restart_node", "node_id": "a"}
  command_issued {"command":"reopen_run"}
  command_issued a#1 {"command":"restart_node","iter":1,"node_id":"a"}
  node_started a#1
  (awaiting_user)
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"a"}]}
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started b#1
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"b"}]}
> node_interrupted a#1 {"reason": "session_died: gone"}
  node_interrupted a#1 {"reason":"session_died: gone"}
  (awaiting_user)
> node_interrupted b#1 {"reason": "session_died: gone"}
  node_interrupted b#1 {"reason":"session_died: gone"}
  (awaiting_user)
> {"kind": "recover_node", "node_id": "a"}
  command_issued {"command":"reopen_run"}
  command_issued a#1 {"command":"recover_node","iter":1,"mechanism":"restart_with_artifacts","node_id":"a","reason":"no conversation to resume: the session died before its agent wrote one, so the node starts fresh with its partial artifacts"}
  command_issued a#1 {"command":"restart_node","iter":1,"node_id":"a"}
  node_started a#1
  (awaiting_user)
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"mechanism":"restart_with_artifacts","ok":true,"reason":"no conversation to resume: the session died before its agent wrote one, so the node starts fresh with its partial artifacts","reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"a"}]}
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started b#1
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"b"}]}
"#,
    )
    .await;
    // No place for it: it waits, and the answer says so.
    plays(
        PAIR,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_interrupted a#1 {"reason": "session_died: gone"}
  node_interrupted a#1 {"reason":"session_died: gone"}
  (awaiting_user)
> cap 1
  (awaiting_user)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_waiting a#1 {"cap":1,"live_sessions":1}
  answered 200 {"noop":true,"ok":true,"reason":"node 'a' iter 1 throttled into waiting (session cap)"}
"#,
    )
    .await;
    // An interruption may leave the session alive: it is replaced, its neighbour's is not. Nor is that
    // of a lap already done.
    let died = r#"node_interrupted a#1 {"reason": "outputs refused"}"#;
    let lap_2 = r#"loop_iter_started {"loop_node_id": "turn", "iter": 2, "max_iter": 5}"#;
    let not_launched = r#"node_interrupted w#2 {"reason": "spawn_aborted: no binary"}"#;
    // The same lap by the button or a command of its node, given the lap it reads.
    for kind in ["restart_node", "recover_node", "start_node"] {
        let play = Play::on(LOOP).await;
        let before = ["launch", "w", r#"c answers {"verdict": "FAIL"}"#, lap_2];
        for gesture in before.into_iter().chain([not_launched]) {
            play.gesture(gesture).await;
        }
        let lap = state(&play.w, "r1").nodes["w"].iter;
        let command = json!({ "kind": kind, "node_id": "w", "iter": lap }).to_string();
        let answer = play.gesture(&command).await;
        assert!(answer.starts_with("  answered 200"), "{kind}: {answer}");
        assert_eq!(launched(&play.w, "w"), [1, 2], "{kind}: {answer}");
        let run = state(&play.w, "r1");
        assert_eq!(run.status, RunStatus::Running, "{kind}");
        assert_eq!(run.nodes["w"].status, NodeStatus::Running, "{kind}");
    }
    let fail = r#"c answers {"verdict": "FAIL"}"#;
    for (graph, before, expected) in [
        (PAIR, &["launch", died][..], &["pdo-r1-a-iter-1"][..]),
        (
            LOOP,
            &["launch", "w", fail, lap_2, not_launched],
            &["pdo-r1-w-iter-2"],
        ),
    ] {
        let play = Play::on(graph).await;
        for gesture in before {
            play.gesture(gesture).await;
        }
        play.w.tmux.killed.lock().unwrap().clear();
        let answer = play.gesture(r#"{"kind": "reopen_run"}"#).await;
        assert!(answer.starts_with("  answered 200"), "{answer}");
        let mut killed = play.w.tmux.killed.lock().unwrap().clone();
        killed.retain(|session| session.contains("-iter-"));
        assert_eq!(killed, expected);
    }
}

/// The laps of `node` launched so far.
fn launched(w: &World, node: &str) -> Vec<i64> {
    let events = w.store.events.lock().unwrap();
    let starts = events.iter().filter(|event| {
        event.kind == EventKind::NodeStarted && event.node_id.as_deref() == Some(node)
    });
    starts.filter_map(|event| event.iter).collect()
}

/// On a finished Run it is the scheduler that starts the nodes: the answer names them all the same
/// (CORE-655).
#[tokio::test(start_paused = true)]
async fn a_finished_run_reopened_names_what_it_starts() {
    plays(
        "start -> a\na -> end",
        r#"
> launch
  node_started a#1
> {"kind": "cancel_run"}
  run_paused
  node_stopped a#1 {"reason":"stopped_by_user"}
  run_halted {"command":"cancel_run","message":"cancelled"}
  (halted)
  answered 200 {"reason":"cancelled","status":"halted","stopped":["a"]}
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  node_started a#1
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"a"}]}
"#,
    )
    .await;
    // The body of an old loop node, which no edge starts.
    plays(
        r#"
start -> turn
turn.body -> w
w -> turn.break
turn.done -> end
node {"id": "turn", "type": "loop", "max_iter": 3, "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
"#,
        r#"
> run_halted {"message": "cancelled"}
  run_halted {"message":"cancelled"}
  (halted)
> {"kind": "reopen_run"}
  command_issued {"command":"reopen_run"}
  loop_iter_started {"iter":1,"loop_node_id":"turn","max_iter":3}
  node_started w#1
     - in: not available yet — its upstream turn has produced nothing in this Run. Work without it.
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"w"}]}
"#,
    )
    .await;
    // Another Run took the one place there is.
    let play = Play::on("start -> a\na -> end").await;
    for gesture in ["cap 1", "launch", r#"{"kind": "cancel_run"}"#] {
        play.gesture(gesture).await;
    }
    seed_relay(&play.w, "blocker").await;
    advance_run(&play.w.runs, "blocker").await;
    assert_eq!(
        play.gesture(r#"{"kind": "reopen_run"}"#).await,
        "  answered 200 {\"noop\":true,\"ok\":true,\"reason\":\"node 'a' iter 1 throttled into waiting (session cap)\"}\n"
    );
}

/// What is given to a Run that failed or was halted starts it again. Left open: what a command answers
/// when it wakes the Run and starts no node, and whether a route forced to `End` waits for the nodes
/// that still lead there when the Run is not told to wait for them (`plays.rs` says it does otherwise).
#[tokio::test(start_paused = true)]
async fn a_run_that_failed_is_given_something() {
    plays(
        "start -> a\nstart -> b\na -> end\nb -> end",
        r#"
> launch
  node_started a#1
  node_started b#1
> a
  node_completed a#1
> run_failed
  run_failed
  (failed)
> {"kind": "inject_artifact", "path": "b/iter-1/out/output.md", "content": "by hand"}
  command_issued {"command":"inject_artifact","path":"b/iter-1/out/output.md"}
  command_issued {"command":"reopen_run"}
  answered 200 {"ok":true}
> run_failed
  run_failed
  (failed)
> {"kind": "extend_cycle", "node_id": "a", "additional_iter": 1}
  command_issued a {"additional_iter":1,"command":"extend_cycle","node_id":"a"}
  command_issued {"command":"resume_run"}
  answered 200 ?
> run_halted {"message": "no way out"}
  run_halted {"message":"no way out"}
  (halted)
> {"kind": "extend_cycle", "node_id": "a", "additional_iter": 1}
  command_issued a {"additional_iter":1,"command":"extend_cycle","node_id":"a"}
  command_issued {"command":"resume_run"}
  answered 200 ?
> run_failed
  run_failed
  (failed)
> {"kind": "force_route", "from": "a", "target": "b"}
  command_issued {"command":"force_route","from":"a","target":"b"}
  command_issued {"command":"resume_run"}
  answered 200 ?
"#,
    )
    .await;
    plays(
        r#"
start -> work
work -> check
check -> work when {"ok": {"eq": false}}
check -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["work", "check"], "max_iter": 2}
"#,
        r#"
> launch
  node_started work#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> run_halted {"message": "no way out"}
  run_halted {"message":"no way out"}
  (halted)
> {"kind": "bump_region", "region_id": "fix", "additional_iter": 1}
  command_issued {"additional_iter":1,"command":"bump_region","region_id":"fix"}
  command_issued {"command":"resume_run"}
  answered 200 ?
> run_failed
  run_failed
  (failed)
> {"kind": "end_region", "region_id": "fix"}
  command_issued {"command":"end_region","region_id":"fix"}
  command_issued {"command":"resume_run"}
  answered 200 ?
> run_failed
  run_failed
  (failed)
> {"kind": "set_region_max_iter", "region_id": "fix", "max_iter": 4}
  command_issued {"command":"set_region_max_iter","max_iter":4,"region_id":"fix"}
  command_issued {"command":"resume_run"}
  answered 200 ?
> run_halted {"message": "no way out"}
  run_halted {"message":"no way out"}
  (halted)
> {"kind": "set_region_max_cost", "region_id": "fix", "max_cost_usd": 5}
  command_issued {"command":"set_region_max_cost","max_cost_usd":5.0,"region_id":"fix"}
  command_issued {"command":"resume_run"}
  answered 200 ?
"#,
    )
    .await;
}

/// A node that waits for its user goes on waiting, whatever the operator gives to its Run.
#[tokio::test(start_paused = true)]
async fn a_wait_no_command_ends() {
    plays(
        r#"
start -> work
work -> check
check -> work when {"ok": {"eq": false}}
check -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["work", "check"], "max_iter": "$MAX"}
node {"id": "work", "interactive": true}
set {"variables": {"MAX": 1}}
"#,
        r#"
> launch
  node_started work#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> node_awaiting_user work#1 {"cause": "turn_ended"}
  node_awaiting_user work#1 {"cause":"turn_ended"}
  (awaiting_user)
> {"kind": "reopen_run"}
  (awaiting_user)
  answered 409 {"error":"not_reopenable","message":"run r1 is AwaitingUser: reopen_run only re-opens a terminal or incident-parked run"}
> {"kind": "inject_artifact", "path": "work/iter-1/out/output.md", "content": "by hand"}
  command_issued {"command":"inject_artifact","path":"work/iter-1/out/output.md"}
  (awaiting_user)
  answered 200 {"ok":true}
> {"kind": "bump_region", "region_id": "fix", "additional_iter": 1}
  command_issued {"additional_iter":1,"command":"bump_region","region_id":"fix"}
  (awaiting_user)
  answered 200 {"noop":true,"ok":true,"reason":"no eligible spawn"}
> {"kind": "mark_node_done", "node_id": "work"}
  node_completed work#1 {"source":"mark_node_done"}
  command_issued work#1 {"command":"mark_node_done","iter":1,"node_id":"work"}
  node_started check#1
     - in: read work#1/out
  answered 200 {"ok":true}
"#,
    )
    .await;
}

/// A Run stopped before it got to a Runner has nothing to go on with: only a whole retry.
#[tokio::test(start_paused = true)]
async fn a_run_that_never_got_to_its_runner() {
    plays(
        "start -> a\na -> end",
        r#"
> run_waiting_for_runner
  run_waiting_for_runner
  (waiting_for_runner)
> {"kind": "cancel_run"}
  run_halted {"command":"cancel_run","message":"cancelled"}
  (halted)
  answered 200 {"reason":"cancelled","status":"halted","stopped":[]}
> {"kind": "resume_run"}
  (halted)
  answered 409 {"error":"never_had_a_runner","message":"run r1 never got to its Runner (stopped while it waited for one, or while it was prepared there, or its preparation failed): nothing of it ever started. Retry it whole instead."}
> {"kind": "reopen_run"}
  (halted)
  answered 409 {"error":"never_had_a_runner","message":"run r1 never got to its Runner (stopped while it waited for one, or while it was prepared there, or its preparation failed): nothing of it ever started. Retry it whole instead."}
"#,
    )
    .await;
}

/// The operator writes in the place of a node what it would have made.
#[tokio::test(start_paused = true)]
async fn a_node_given_its_files_by_hand() {
    plays(
        "start -> a\na -> b\nb -> c\nc -> end",
        r#"
> launch
  node_started a#1
> a
  node_completed a#1
  node_started b#1
     - in: read a#1/out
> {"kind": "skip_node", "node_id": "b", "overrides": {"out": "made by hand"}}
  node_completed b#1 {"override_ports":["out"],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued b#1 {"command":"skip_node","iter":1,"node_id":"b"}
  node_started c#1
     - in: read b#1/out
  answered 200 {"ok":true,"skipped":true}
> stop c
  node_stopped c#1 {"reason":"stopped_by_user"}
  answered 200 {"ok":true}
> {"kind": "start_node", "node_id": "c", "iter": 99}
  command_issued c {"command":"start_node","node_id":"c","override_ports":null}
  node_started c#2
     - in: read b#1/out
  answered 200 {"iter":2,"ok":true}
> {"kind": "skip_node", "node_id": "c", "iter": 2}
  node_completed c#2 {"override_ports":[],"reason":"skipped locally by operator","skipped":true,"source":"skip_node"}
  command_issued c#2 {"command":"skip_node","iter":2,"node_id":"c"}
  run_completed
  (completed)
  answered 200 {"ok":true,"skipped":true}
"#,
    )
    .await;
}

/// A file given to a node the operator starts is kept in its lap, and the log says where.
#[tokio::test(start_paused = true)]
async fn a_file_given_to_a_node_started_by_hand() {
    let play = Play::on("start -> a\na -> b\nb -> end").await;
    play.gesture("launch").await;
    let start = r#"{"kind": "start_node", "node_id": "b", "overrides": {"in": "read by hand"}}"#;
    let answer = play.gesture(start).await;
    assert_eq!(answer, "  answered 200 {\"iter\":1,\"ok\":true}\n");
    let events = play.w.store.events.lock().unwrap().clone();
    let started = events
        .iter()
        .rfind(|event| event.kind == EventKind::NodeStarted)
        .unwrap();
    let paths = &started.payload.as_ref().unwrap()["input_paths"];
    let lap = worktree(&play.w, "r1").join(".pdo/artifacts/b/iter-1");
    let given = lap.join("__override__/in/output.md");
    assert_eq!(paths, &json!({ "in": given }));
    assert_eq!(std::fs::read_to_string(given).unwrap(), "read by hand");
}

/// A node that talks with its user ends when the user lets it go.
#[tokio::test(start_paused = true)]
async fn the_user_lets_a_node_end() {
    plays(
        r#"
start -> chat
start -> a
a -> end
chat -> end
node {"id": "chat", "interactive": true}
"#,
        r#"
> launch
  node_started chat#1
  node_started a#1
> release a
  answered 409 {"error":"node_not_interactive","message":"node a is not interactive","recoverable":false}
> release ghost
  answered 404 {"error":"node_not_found","message":"node 'ghost' not found in the run's pipeline","node_id":"ghost"}
> chat
  answered 409 {"error":"completion_not_released","message":"this interactive node has not been released; ask the user to choose \"Auto-approve when ready\" in the Approve menu (or to click \"Approve\"), then retry","recoverable":true}
> release chat
  node_completion_released chat#1
  answered 200 {"ok":true,"released":true}
> release chat
  answered 200 {"noop":true,"ok":true,"released":true}
> {"kind": "release_node_completion", "node_id": "chat", "iter": 2}
  answered 409 {"error":"node_session_not_live","message":"node chat iter 2 has no live session","recoverable":false}
> chat
  node_completed chat#1
> release chat
  answered 409 {"error":"node_session_not_live","message":"node chat iter 1 has no live session","recoverable":false}
> a
  node_completed a#1
  run_completed
  (completed)
> release chat
  (completed)
  answered 409 {"error":"run_not_live","message":"run r1 has no live session to release","recoverable":false}
"#,
    )
    .await;
}

/// No node starts over the number of sessions the machine takes, by hand either; one that waits for
/// its turn may be settled without having run.
#[tokio::test(start_paused = true)]
async fn the_operator_and_the_cap() {
    plays(
        "start -> a\nstart -> b\na -> c\nb -> c\nc -> end",
        r#"
> cap 1
> launch
  node_started a#1
  node_waiting b#1 {"cap":1,"live_sessions":1}
> start c
  answered 409 {"cap":1,"error":"session cap reached","live_sessions":1}
> {"kind": "start_node", "node_id": "c"}
  answered 409 {"cap":1,"error":"session cap reached","live_sessions":1}
> {"kind": "inject_artifact", "path": "b/iter-1/out/output.md", "content": "by hand"}
  command_issued {"command":"inject_artifact","path":"b/iter-1/out/output.md"}
  answered 200 {"ok":true}
> {"kind": "mark_node_done", "node_id": "b"}
  node_completed b#1 {"source":"mark_node_done"}
  command_issued b#1 {"command":"mark_node_done","iter":1,"node_id":"b"}
  answered 200 {"ok":true}
> a
  node_completed a#1
  node_started c#1
     - in: read a#1/out
     - in: read b#1/out
"#,
    )
    .await;
}

/// The failure an agent declares ends its Run only when its own node says so.
#[tokio::test(start_paused = true)]
async fn a_node_whose_failure_is_final() {
    plays(
        r#"
start -> a
start -> b
a -> end
b -> end
node {"id": "b", "auto_fail": true}
"#,
        r#"
> launch
  node_started b#1
  node_started a#1
> fail a {"reason": "broken"}
  node_failed a#1 {"reason":"broken"}
  run_interrupted {"reason":"agent_fail_awaiting: node a failed (awaiting your confirmation): broken","reason_code":"agent_fail_awaiting"}
  (awaiting_user)
  answered 200 ok
> retry a
  command_issued {"command":"reopen_run"}
  node_invalidated a, end
  node_started a#2
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"a"}]}
> fail b {"reason": "broken"}
  node_failed b#1 {"ends_run":true,"reason":"broken"}
  run_failed {"reason":"broken"}
  (failed)
  answered 200 ok
"#,
    )
    .await;
}

/// A command looks at the whole Run again, the old loops, the collections and the variables its
/// extended cycles raise included.
#[tokio::test(start_paused = true)]
async fn a_command_catches_up_with_the_run() {
    plays(
        r#"
start -> check
check -> sw
sw.more -> build
sw.default -> end
build -> end
node {"id": "check", "outputs": [{"name": "out", "frontmatter": {"score": {"type": "number"}}}]}
node {"id": "sw", "type": "switch", "inputs": [{"name": "in"}], "outputs": [{"name": "more", "when": {"score": {"lt": "$LAPS"}}}, {"name": "default"}]}
set {"variables": {"LAPS": 1}}
"#,
        r#"
> launch
  node_started check#1
> check answers {"score": 1}
  node_completed check#1
> {"kind": "extend_cycle", "node_id": "check", "additional_iter": 1}
  command_issued check {"additional_iter":1,"command":"extend_cycle","node_id":"check"}
  switch_routed {"chosen_branch":"more","node_id":"sw"}
  node_started build#1
     - in: read sw#1/more
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"build"}]}
"#,
    )
    .await;
    let play = Play::on(
        r#"
start -> plan
plan -> lap
lap.body -> work
work -> lap.break when {"done": {"eq": true}}
lap.done -> end
node {"id": "lap", "type": "loop", "max_iter": "$LAPS", "inputs": [{"name": "in"}, {"name": "break"}], "outputs": [{"name": "body"}, {"name": "done"}]}
set {"variables": {"LAPS": 1}}
"#,
    )
    .await;
    for gesture in ["launch", "plan", r#"work answers {"done": false}"#] {
        play.gesture(gesture).await;
    }
    let extend = r#"{"kind": "extend_cycle", "node_id": "plan", "additional_iter": 1}"#;
    let answer = play.gesture(extend).await;
    let lap_2 = "  answered 200 {\"ok\":true,\"spawned\":[{\"iter\":2,\"node_id\":\"work\"}]}\n";
    assert_eq!(answer, lap_2);
    plays(
        r#"
start -> list
list -> work
work -> join
join -> end
loop {"id": "fan", "kind": "collection", "members": ["work"], "over": "items"}
"#,
        r#"
> launch
  node_started list#1
> list {"items": ["a", "b"]}
  node_completed list#1
  collection_started {"entry":"work","members":["work"],"region_id":"fan","total_items":2}
  node_started work#1
     item 1 of 2: a
     - in: read list#1/out
  node_started work#2
     item 2 of 2: b
     - in: read list#1/out
> work#1 answers
  node_completed work#1
> work#2 answers
  node_completed work#2
> {"kind": "rename_run", "name": "x"}
  run_renamed {"name":"x"}
  answered 200 {"ok":true}
> {"kind": "extend_cycle", "node_id": "list", "additional_iter": 1}
  command_issued list {"additional_iter":1,"command":"extend_cycle","node_id":"list"}
  collection_done {"region_id":"fan"}
  node_started join#1
     - in (accumulated): read all of these files:
       - work#1/out
       - work#2/out
  answered 200 {"ok":true,"spawned":[{"iter":1,"node_id":"join"}]}
"#,
    )
    .await;
}

/// A mistyped Run never reads as a success: whatever is asked of it, the answer is the same and nothing
/// is left under its name (CORE-664). A Run erased says so before it reads what is asked.
#[tokio::test(start_paused = true)]
async fn commands_on_a_run_that_is_not_there() {
    const NOT_FOUND: &str = "  answered 404 {\"error\":\"run not found\"}\n";
    let unread = [
        (
            r#"{"kind": "kill_node"}"#,
            "  answered 400 {\"error\":\"node_id required for kill_node\"}\n",
        ),
        (
            r#"{"kind": "ghost"}"#,
            "  answered 400 {\"error\":\"unknown command: ghost\"}\n",
        ),
    ];
    let commands = EVERY_COMMAND.iter().map(|(command, _)| *command);
    let commands = commands.filter(|command| command.starts_with('{'));
    let commands = commands.map(|command| (command, NOT_FOUND));
    for (command, expected) in commands.chain(unread) {
        let play = Play::of(world());
        let nothing_written = |why: &str| {
            assert!(kinds(&play.w, "r1").is_empty(), "{command}, {why}");
            let folder = play.w.repo.path().join(".pdo/runs/r1");
            assert!(!folder.exists(), "{command}, {why}");
        };
        assert_eq!(play.gesture(command).await, expected, "{command}");
        nothing_written("asked");
        // Who may not send it does not learn which Runs there are.
        *play.w.host.refuse.lock().unwrap() = true;
        let refused = if expected == NOT_FOUND {
            "answered 403"
        } else {
            expected
        };
        let answer = play.gesture(command).await;
        assert!(answer.contains(refused), "{command}: {answer}");
        nothing_written("refused");
        play.w.store.forgotten.lock().unwrap().insert("r1".into());
        play.w.host.asked.lock().unwrap().clear();
        assert_eq!(
            play.gesture(command).await,
            "  answered 410 {\"error\":\"run r1 has been forgotten\"}\n",
            "{command}"
        );
        nothing_written("forgotten");
        assert!(play.w.host.asked.lock().unwrap().is_empty(), "{command}");
    }
    for button in ["start a", "stop a", "retry a", "preview a"] {
        let play = Play::of(world());
        assert_eq!(play.gesture(button).await, NOT_FOUND, "{button}");
        assert!(kinds(&play.w, "r1").is_empty(), "{button}");
    }
    // Its name is one of a Run, never of a place on the disk.
    let w = world();
    let inject = json!({ "kind": "inject_artifact", "path": "a/b.md", "content": "x" });
    let inject = serde_json::from_value(inject).unwrap();
    let elsewhere = "../elsewhere".to_string();
    let answer = w
        .runs
        .run_command(&Actor::LocalOperator, elsewhere, inject)
        .await;
    assert_eq!(answer.status(), 404);
    assert!(!w.repo.path().join(".pdo/elsewhere").exists());
}

/// The session of a node ends with it, whoever ends it, and no other does but by the end of its Run.
#[tokio::test(start_paused = true)]
async fn a_node_that_ends_takes_its_session_with_it() {
    const SKIP: &str = r#"{"kind": "skip_node", "node_id": "a"}"#;
    const CANCEL: &str = r#"{"kind": "cancel_run"}"#;
    let asks = r#"node_awaiting_user a#1 {"cause": "declared"}"#;
    for (before, gesture) in [
        ("tick", "a"),
        ("tick", r#"{"kind": "mark_node_done", "node_id": "a"}"#),
        ("tick", r#"{"kind": "kill_node", "node_id": "a"}"#),
        ("tick", r#"{"kind": "restart_node", "node_id": "a"}"#),
        ("tick", SKIP),
        (asks, SKIP),
        ("tick", CANCEL),
        ("tick", "stop a"),
        ("tick", "retry a"),
        ("tick", r#"fail a {"reason": "broken"}"#),
    ] {
        let play = Play::on("start -> a\nstart -> b\na -> c\nb -> c\nc -> end").await;
        play.gesture("launch").await;
        let sessions = ["pdo-r1-a-iter-1", "pdo-r1-b-iter-1"].map(String::from);
        let live = play.w.tmux.live.lock().unwrap().clone();
        assert!(sessions.iter().all(|session| live.contains(session)));
        write_out(&play.w, "r1", "a");
        play.gesture(before).await;
        let answer = play.gesture(gesture).await;
        assert!(!answer.contains("error"), "{gesture}: {answer}");
        let killed = play.w.tmux.killed.lock().unwrap();
        let killed = sessions.map(|session| killed.contains(&session));
        assert_eq!(killed, [true, gesture == CANCEL], "{before}, {gesture}");
    }
    // An item of a collection: its session alone.
    let play = Play::on(
        r#"
start -> gen
gen -> item
item -> end
loop {"id": "fan", "kind": "collection", "members": ["item"], "over": "topics"}
"#,
    )
    .await;
    let live = || {
        let live = play.w.tmux.live.lock().unwrap();
        [1, 2].map(|item| live.contains(&format!("pdo-r1-item-iter-{item}")))
    };
    play.gesture("launch").await;
    play.gesture(r#"gen {"topics": ["x", "y"]}"#).await;
    assert_eq!(live(), [true, true]);
    play.gesture(r#"{"kind": "skip_node", "node_id": "item", "iter": 1}"#)
        .await;
    assert_eq!(live(), [false, true]);
}

/// The request of a node settled by hand is abandoned while the Run goes on: the next node starts all
/// the same, in the name of who asked (CORE-678).
#[tokio::test]
async fn a_node_settled_by_a_request_that_is_abandoned() {
    for command in ["skip_node", "mark_node_done"] {
        let w = world();
        seed_relay(&w, "r1").await;
        advance_run(&w.runs, "r1").await;
        write_out(&w, "r1", "worker");
        let alive = |node: &str| {
            let live = w.tmux.live.lock().unwrap();
            live.contains(&format!("pdo-r1-{node}-iter-1"))
        };
        assert!(alive("worker"), "{command}");
        let starting = Arc::new(Pause {
            kind: EventKind::NodeStarted,
            reached: Default::default(),
            go: Default::default(),
        });
        *w.store.pause.lock().unwrap() = Some(starting.clone());
        let alice = Actor::Identified {
            namespace: "test".into(),
            id: "alice".into(),
        };
        let (runs, who) = (w.runs.clone(), alice.clone());
        let json = json!({ "kind": command, "node_id": "worker", "iter": 1 });
        let request = tokio::spawn(async move {
            let request = serde_json::from_value(json).unwrap();
            runs.run_command(&who, "r1".into(), request).await.status()
        });
        let reached = starting.reached.notified();
        let reached = tokio::time::timeout(Duration::from_secs(10), reached).await;
        reached.expect("`second` never started");
        assert!(
            !alive("worker"),
            "{command}: its agent ends before the next"
        );
        request.abort();
        assert!(request.await.unwrap_err().is_cancelled(), "{command}");
        starting.go.notify_one();
        settle().await;
        assert!(alive("second"), "{command}: started without a session");
        let events = w.store.events.lock().unwrap();
        let second = events.iter().find(|event| {
            event.kind == EventKind::NodeStarted && event.node_id.as_deref() == Some("second")
        });
        assert_eq!(second.unwrap().actor(), Some(alice), "{command}");
    }
}

/// The caches of a Run go when it ends, or on demand while nothing builds.
#[tokio::test(start_paused = true)]
async fn the_caches_of_a_run_are_purged_when_nothing_builds() {
    let purge = r#"{"kind": "purge_caches"}"#;
    for (event, by_itself, on_demand) in [
        ("run_completed", true, 200),
        ("run_failed", true, 200),
        ("run_halted", true, 200),
        ("run_skipped", true, 200),
        ("run_paused", false, 200),
        ("run_interrupted", false, 200),
        ("run_renamed {\"name\": \"\"}", false, 409),
        ("run_archived", false, 409),
    ] {
        let play = Play::on("start -> a\na -> end").await;
        let caches = [play.w.repo.path().join(".pdo/runs/r1")];
        let purged = || std::mem::take(&mut *play.w.caches.0.lock().unwrap());
        play.gesture(event).await;
        let expected = if by_itself { &caches[..] } else { &[] };
        assert_eq!(purged(), expected, "{event}");
        let answer = play.gesture(purge).await;
        assert!(
            answer.contains(&format!("answered {on_demand}")),
            "{event}: {answer}"
        );
        let expected = if on_demand == 200 { &caches[..] } else { &[] };
        assert_eq!(purged(), expected, "{event}, on demand");
    }
}

/// `retry_all` needs a finished Run, which it archives; the archive gives the Run's pages back.
#[tokio::test]
async fn a_finished_run_is_archived_once() {
    let play = Play::on("start -> a\na -> end").await;
    play.gesture("run_completed").await;
    let archived = play.gesture(r#"{"kind": "cleanup_run"}"#).await;
    assert!(archived.contains(r#""status":"archived""#), "{archived}");
    play.w.runs.teardowns_settled(None).await;
    assert_eq!(*play.w.pages.0.lock().unwrap(), ["r1"]);
    assert_eq!(state(&play.w, "r1").status, RunStatus::Archived);
    let again = play.gesture(r#"{"kind": "cleanup_run"}"#).await;
    let refused = "answered 409 {\"error\":\"run is already archived\"}";
    assert!(again.contains(refused), "{again}");
}
