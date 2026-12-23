//! What a node leaves in the repository when it ends, told as plays (`repository.rs` says how to read
//! one), and what a completion that is refused leaves there.

use crate::play::plays_on_git;

/// Nodes that work in the tree of the Run commit there: what a node left behind is one commit, what
/// it committed itself is kept, and a node that changed nothing commits nothing.
#[tokio::test(start_paused = true)]
async fn nodes_that_work_in_the_tree_of_the_run() {
    plays_on_git(
        r#"
start -> build
build -> check
check -> fix
fix -> ship
ship -> end
"#,
        r#"
> launch
  node_started build#1
> build edits src/a.txt one
> build edits kept.txt changed
> build edits noise.log x
> build stages
> build
  node_delivered build#1 {"after":"<played > build iter-1: completed>","before":"<start>","isolated":false}
  node_completed build#1
  node_started check#1
     - in: read build#1/out
  pdo/run-r1: <played > build iter-1: completed> by CI M kept.txt, A src/a.txt
> check
  node_completed check#1
  node_started fix#1
     - in: read check#1/out
> fix edits src/a.txt two
> fix commits fix a
  pdo/run-r1: <fix a> by CI M src/a.txt
> fix edits b.txt one
> fix
  node_delivered fix#1 {"after":"<played > fix iter-1: completed>","before":"<played > build iter-1: completed>","isolated":false}
  node_completed fix#1
  node_started ship#1
     - in: read fix#1/out
  pdo/run-r1: <played > fix iter-1: completed> by CI A b.txt
> ship removes kept.txt
> ship commits drop kept
  pdo/run-r1: <drop kept> by CI D kept.txt
> ship
  node_delivered ship#1 {"after":"<drop kept>","before":"<played > fix iter-1: completed>","isolated":false}
  node_completed ship#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// The commit of a node bears the names of its Run and its own, as they are when it ends.
#[tokio::test(start_paused = true)]
async fn the_names_on_a_commit() {
    plays_on_git(
        r#"
start -> a
a -> b
b -> c
c -> end
node {"id": "a", "name": "Writer"}
node {"id": "b", "name": " "}
"#,
        r#"
> run_renamed {"name": "Untitled run 20261218-081407"}
  run_renamed {"name":"Untitled run 20261218-081407"}
> launch
  node_started a#1
> a edits a.txt 1
> a
  node_delivered a#1 {"after":"<played > Writer iter-1: completed>","before":"<start>","isolated":false}
  node_completed a#1
  node_started b#1
     - in: read a#1/out
  pdo/run-r1: <played > Writer iter-1: completed> by CI A a.txt
> run_renamed {"name": "  "}
  run_renamed {"name":"  "}
> b edits a.txt 2
> b
  node_delivered b#1 {"after":"<played > b iter-1: completed>","before":"<played > Writer iter-1: completed>","isolated":false}
  node_completed b#1
  node_started c#1
     - in: read b#1/out
  pdo/run-r1: <played > b iter-1: completed> by CI M a.txt
> run_renamed {"name": " Release\nnotes"}
  run_renamed {"name":" Release\nnotes"}
> c edits a.txt 3
> c
  node_delivered c#1 {"after":"<Release notes > c iter-1: completed>","before":"<played > b iter-1: completed>","isolated":false}
  node_completed c#1
  run_completed
  pdo/run-r1: <Release notes > c iter-1: completed> by CI M a.txt
  (completed)
"#,
    )
    .await;
}

/// Two nodes in one tree: the first to end commits what it finds there. The second keeps for its
/// own only what came after.
#[tokio::test(start_paused = true)]
async fn two_nodes_in_one_tree() {
    plays_on_git(
        r#"
start -> a
start -> b
a -> end
b -> end
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> a edits a.txt 1
> b edits b.txt 1
> b commits b by itself
  pdo/run-r1: <b by itself> by CI A a.txt, A b.txt
> b edits more.txt 1
> a
  node_delivered a#1 {"after":"<played > a iter-1: completed>","before":"<start>","isolated":false}
  node_completed a#1
  pdo/run-r1: <played > a iter-1: completed> by CI A more.txt
> b edits c.txt 1
> b commits c by itself
  pdo/run-r1: <c by itself> by CI A c.txt
> b edits d.txt 1
> b
  node_delivered b#1 {"after":"<played > b iter-1: completed>","before":"<c by itself>","isolated":false}
  node_completed b#1
  run_completed
  pdo/run-r1: <played > b iter-1: completed> by CI A d.txt
  (completed)
"#,
    )
    .await;
}

/// A node that works apart starts from what was delivered, and is merged when it ends.
#[tokio::test(start_paused = true)]
async fn nodes_that_work_apart() {
    plays_on_git(
        r#"
start -> plan
plan -> a
plan -> b
a -> report
b -> report
plan -> idle
idle -> report
report -> end
node {"id": "a", "isolated_worktree": true}
node {"id": "b", "isolated_worktree": true}
node {"id": "idle", "isolated_worktree": true}
"#,
        r#"
> launch
  node_started plan#1
> plan edits plan.txt 1
> plan
  node_delivered plan#1 {"after":"<played > plan iter-1: completed>","before":"<start>","isolated":false}
  node_completed plan#1
  node_started a#1
  node_started b#1
  node_started idle#1
  pdo/run-r1: <played > plan iter-1: completed> by CI A plan.txt
> a edits a.txt 1
> b edits b.txt 1
> b commits b by itself
> b edits plan.txt 2
> show a.txt
  no such file
> a
  node_delivered a#1 {"after":"<played > a iter-1: completed>","before":"<played > plan iter-1: completed>","isolated":true}
  node_completed a#1
  pdo/run-r1: <played > a iter-1: completed> by CI A a.txt
> show a.txt
  1
> b
  node_delivered b#1 {"after":"<Merge commit '<played > b iter-1: completed>' into pdo/run-r1>","before":"<played > a iter-1: completed>","isolated":true}
  node_completed b#1
  pdo/run-r1: <b by itself> by CI A b.txt
  pdo/run-r1: <played > b iter-1: completed> by CI M plan.txt
  pdo/run-r1: <Merge commit '<played > b iter-1: completed>' into pdo/run-r1> by CI A b.txt, M plan.txt
> idle
  node_completed idle#1
  node_started report#1
     - in: read a#1/out
     - in: read b#1/out
     - in: read idle#1/out
> report edits kept.txt changed
> report
  node_delivered report#1 {"after":"<played > report iter-1: completed>","before":"<Merge commit '<played > b iter-1: completed>' into pdo/run-r1>","isolated":false}
  node_completed report#1
  run_completed
  pdo/run-r1: <played > report iter-1: completed> by CI M kept.txt
  (completed)
"#,
    )
    .await;
}

/// Two nodes that worked apart on the same lines: the second one stops the Run with its work in
/// place, and may deliver it once it took in the other.
#[tokio::test(start_paused = true)]
async fn two_nodes_that_changed_the_same_lines() {
    plays_on_git(
        r#"
start -> a
start -> b
a -> end
b -> end
node {"id": "a", "isolated_worktree": true}
node {"id": "b", "isolated_worktree": true}
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> a edits kept.txt from a
> b edits kept.txt from b
> b edits b.txt 1
> a
  node_delivered a#1 {"after":"<played > a iter-1: completed>","before":"<start>","isolated":true}
  node_completed a#1
  pdo/run-r1: <played > a iter-1: completed> by CI M kept.txt
> b
  merge_conflict_detected b#1 {"conflicting_files":["kept.txt"],"detail":["CONFLICT (content): Merge conflict in kept.txt"],"node_tip":"<played > b iter-1: completed>","pipeline_tip":"<played > a iter-1: completed>","reason":"conflict merging b into pipeline branch"}
  node_interrupted b#1 {"reason":"merge_conflict: merge conflict on b: 1 conflicting file(s) merging <played > b iter-1: completed> into the pipeline branch at <played > a iter-1: completed>","reason_code":"merge_conflict"}
  (awaiting_user)
  answered 409 {"error":"merge_conflict","message":"merge conflict on b","recoverable":false}
> show kept.txt
  (awaiting_user)
  from a
> show b.txt
  (awaiting_user)
  no such file
> b merges
  (awaiting_user)
> done b
  (awaiting_user)
  answered 409 {"error":"completion_rejected","message":"node b iter 1 is Interrupted: cannot complete","recoverable":false}
> {"kind": "restart_node", "node_id": "b"}
  command_issued {"command":"reopen_run"}
  command_issued b#1 {"command":"restart_node","iter":1,"node_id":"b"}
  node_started b#1
  answered 200 {"base_sha":"<start>","interrupted_git_ops":[],"ok":true,"reused_sub_worktree":true,"spawned":[{"iter":1,"node_id":"b"}]}
> b
  node_delivered b#1 {"after":"<b takes in the Run>","before":"<played > a iter-1: completed>","isolated":true}
  node_completed b#1
  run_completed
  pdo/run-r1: <played > b iter-1: completed> by CI A b.txt, M kept.txt
  pdo/run-r1: <b takes in the Run> by CI
  (completed)
> show kept.txt
  (completed)
  from b
> show b.txt
  (completed)
  1
"#,
    )
    .await;
}

/// A node that put its branch on top of `main` wrote the history of the Run again. Its side wins when
/// nothing else was delivered since it started, and only then.
#[tokio::test(start_paused = true)]
async fn a_node_that_rebased() {
    let graph = r#"
start -> build
build -> ship
build -> other
ship -> end
other -> end
node {"id": "ship", "isolated_worktree": true}
"#;
    plays_on_git(
        graph,
        r#"
> launch
  node_started build#1
> build edits VERSION 1.5
> build
  node_delivered build#1 {"after":"<played > build iter-1: completed>","before":"<start>","isolated":false}
  node_completed build#1
  node_started ship#1
  node_started other#1
     - in: read build#1/out
  pdo/run-r1: <played > build iter-1: completed> by CI A VERSION
> main gets VERSION 1.4
> main gets main.txt 1
> ship rebases
> {"kind": "restart_node", "node_id": "ship"}
  command_issued ship#1 {"command":"restart_node","iter":1,"node_id":"ship"}
  node_started ship#1
  answered 200 {"base_sha":"<played > build iter-1: completed>","interrupted_git_ops":[],"ok":true,"reused_sub_worktree":true,"spawned":[{"iter":1,"node_id":"ship"}]}
> ship edits VERSION 1.6
> ship
  merge_resolved_in_node_favour ship#1 {"conflicting_files":["VERSION"],"merge_commit":"<ship iter-1: merge-back resolved in the node's favour>","node_tip":"<played > ship iter-1: completed>","pipeline_tip":"<played > build iter-1: completed>","reason":"merge-back of ship conflicted on 1 file(s) and was resolved in the node's favour","rule":"the pipeline branch's tip is still the commit this node's sub-worktree was cut from, so the divergence is the run's own history rewritten by the node"}
  node_delivered ship#1 {"after":"<ship iter-1: merge-back resolved in the node's favour>","before":"<played > build iter-1: completed>","isolated":true}
  node_completed ship#1
  pdo/run-r1: <main gets VERSION> by CI A VERSION
  pdo/run-r1: <main gets main.txt> by CI A main.txt
  pdo/run-r1: <played > build iter-1: completed> by CI M VERSION
  pdo/run-r1: <played > ship iter-1: completed> by CI M VERSION
  pdo/run-r1: <ship iter-1: merge-back resolved in the node's favour> by CI M VERSION, A main.txt
> show VERSION
  1.6
> show main.txt
  1
"#,
    )
    .await;
    plays_on_git(
        graph,
        r#"
> launch
  node_started build#1
> build edits VERSION 1.5
> build
  node_delivered build#1 {"after":"<played > build iter-1: completed>","before":"<start>","isolated":false}
  node_completed build#1
  node_started ship#1
  node_started other#1
     - in: read build#1/out
  pdo/run-r1: <played > build iter-1: completed> by CI A VERSION
> main gets VERSION 1.4
> ship rebases
> ship edits VERSION 1.6
> other edits other.txt 1
> other
  node_delivered other#1 {"after":"<played > other iter-1: completed>","before":"<played > build iter-1: completed>","isolated":false}
  node_completed other#1
  pdo/run-r1: <played > other iter-1: completed> by CI A other.txt
> ship
  merge_conflict_detected ship#1 {"conflicting_files":["VERSION"],"detail":["CONFLICT (add/add): Merge conflict in VERSION"],"node_tip":"<played > ship iter-1: completed>","pipeline_tip":"<played > other iter-1: completed>","reason":"conflict merging ship into pipeline branch"}
  node_interrupted ship#1 {"reason":"merge_conflict: merge conflict on ship: 1 conflicting file(s) merging <played > ship iter-1: completed> into the pipeline branch at <played > other iter-1: completed>","reason_code":"merge_conflict"}
  (awaiting_user)
  answered 409 {"error":"merge_conflict","message":"merge conflict on ship","recoverable":false}
> show VERSION
  (awaiting_user)
  1.5
"#,
    )
    .await;
}

/// The commits of a node, and those that deliver it, bear the identity its session was given.
#[tokio::test(start_paused = true)]
async fn whose_name_is_on_the_commits() {
    plays_on_git(
        r#"
start -> build
build -> ship
ship -> last
last -> end
node {"id": "ship", "isolated_worktree": true}
"#,
        r#"
> sessions sign as Alice
> launch
  node_started build#1
> build edits VERSION 1.5
> sessions sign as Bob
> build
  node_delivered build#1 {"after":"<played > build iter-1: completed>","before":"<start>","isolated":false}
  node_completed build#1
  node_started ship#1
  pdo/run-r1: <played > build iter-1: completed> by Alice A VERSION
> ship edits a.txt 1
> sessions sign as Carol
> {"kind": "restart_node", "node_id": "ship"}
  command_issued ship#1 {"command":"restart_node","iter":1,"node_id":"ship"}
  node_started ship#1
  answered 200 {"base_sha":"<played > build iter-1: completed>","interrupted_git_ops":[],"ok":true,"reused_sub_worktree":true,"spawned":[{"iter":1,"node_id":"ship"}]}
> ship
  node_delivered ship#1 {"after":"<played > ship iter-1: completed>","before":"<played > build iter-1: completed>","isolated":true}
  node_completed ship#1
  node_started last#1
     - in: read ship#1/out
  pdo/run-r1: <played > ship iter-1: completed> by Carol A a.txt
> last edits VERSION 1.6
> last
  node_delivered last#1 {"after":"<played > last iter-1: completed>","before":"<played > ship iter-1: completed>","isolated":false}
  node_completed last#1
  run_completed
  pdo/run-r1: <played > last iter-1: completed> by Carol M VERSION
  (completed)
"#,
    )
    .await;
    plays_on_git(
        r#"
start -> build
build -> ship
ship -> end
node {"id": "ship", "isolated_worktree": true}
"#,
        r#"
> launch
  node_started build#1
> build edits VERSION 1.5
> sessions sign as Alice
> build
  node_delivered build#1 {"after":"<played > build iter-1: completed>","before":"<start>","isolated":false}
  node_completed build#1
  node_started ship#1
  pdo/run-r1: <played > build iter-1: completed> by CI A VERSION
> main gets VERSION 1.4
> ship rebases
> ship edits VERSION 1.6
> ship
  merge_resolved_in_node_favour ship#1 {"conflicting_files":["VERSION"],"merge_commit":"<ship iter-1: merge-back resolved in the node's favour>","node_tip":"<played > ship iter-1: completed>","pipeline_tip":"<played > build iter-1: completed>","reason":"merge-back of ship conflicted on 1 file(s) and was resolved in the node's favour","rule":"the pipeline branch's tip is still the commit this node's sub-worktree was cut from, so the divergence is the run's own history rewritten by the node"}
  node_delivered ship#1 {"after":"<ship iter-1: merge-back resolved in the node's favour>","before":"<played > build iter-1: completed>","isolated":true}
  node_completed ship#1
  run_completed
  pdo/run-r1: <main gets VERSION> by CI A VERSION
  pdo/run-r1: <played > build iter-1: completed> by CI M VERSION
  pdo/run-r1: <played > ship iter-1: completed> by Alice M VERSION
  pdo/run-r1: <ship iter-1: merge-back resolved in the node's favour> by Alice M VERSION
  (completed)
"#,
    )
    .await;
}

/// A node started again in the tree of the Run answers for what it did since.
#[tokio::test(start_paused = true)]
async fn a_node_started_again() {
    plays_on_git(
        "start -> build\nbuild -> end",
        r#"
> launch
  node_started build#1
> build edits a.txt 1
> build commits a by itself
  pdo/run-r1: <a by itself> by CI A a.txt
> {"kind": "restart_node", "node_id": "build"}
  command_issued build#1 {"command":"restart_node","iter":1,"node_id":"build"}
  node_started build#1
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"build"}]}
> build edits b.txt 1
> build commits b by itself
  pdo/run-r1: <b by itself> by CI A b.txt
> build
  node_delivered build#1 {"after":"<b by itself>","before":"<a by itself>","isolated":false}
  node_completed build#1
  run_completed
  (completed)
> {"kind": "restart_node", "node_id": "build"}
  (completed)
  answered 409 {"error":"restart_refused","message":"node build iter 1 already completed: refusing to re-run it","recoverable":true,"session_killed":false}
"#,
    )
    .await;
}

/// A node whose outputs are not there, or do not say what they must, delivers nothing. It has one
/// more try, whoever says that it is done.
#[tokio::test(start_paused = true)]
async fn outputs_that_are_refused() {
    let graph = r#"
start -> check
check -> end
node {"id": "check", "isolated_worktree": true, "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "enum", "allowed": ["PASS", "FAIL"]}}}, {"name": "more"}]}
"#;
    plays_on_git(
        graph,
        r#"
> launch
  node_started check#1
> check edits a.txt 1
> done check
  answered 409 {"error":"missing_outputs","missing":["out","more"],"recoverable":true}
> {"kind": "mark_node_done", "node_id": "check"}
  answered 409 {"error":"missing_outputs","missing":["out","more"],"recoverable":true}
> check {"verdict": "MAYBE"}
  frontmatter_retry_pending check#1 {"violations":[{"field":"verdict","port":"out","reason":"value 'MAYBE' not in allowed values: [\"PASS\", \"FAIL\"]"}]}
  answered 409 {"error":"frontmatter_retry_pending","recoverable":true,"violations":[{"field":"verdict","port":"out","reason":"value 'MAYBE' not in allowed values: [\"PASS\", \"FAIL\"]"}]}
> check {"verdict": "PASS"}
  node_delivered check#1 {"after":"<played > check iter-1: completed>","before":"<start>","isolated":true}
  node_completed check#1
  run_completed
  pdo/run-r1: <played > check iter-1: completed> by CI A a.txt
  (completed)
"#,
    )
    .await;
    plays_on_git(
        graph,
        r#"
> launch
  node_started check#1
> check edits a.txt 1
> check writes {"verdict": "MAYBE"}
> {"kind": "mark_node_done", "node_id": "check"}
  frontmatter_retry_pending check#1 {"violations":[{"field":"verdict","port":"out","reason":"value 'MAYBE' not in allowed values: [\"PASS\", \"FAIL\"]"}]}
  answered 409 {"error":"frontmatter_retry_pending","recoverable":true,"violations":[{"field":"verdict","port":"out","reason":"value 'MAYBE' not in allowed values: [\"PASS\", \"FAIL\"]"}]}
> done check
  node_interrupted check#1 {"reason":"frontmatter_retry_exhausted: node check failed output validation after retry at iter 1","reason_code":"frontmatter_retry_exhausted","violations":[{"field":"verdict","port":"out","reason":"value 'MAYBE' not in allowed values: [\"PASS\", \"FAIL\"]"}]}
  (awaiting_user)
  answered 409 {"error":"frontmatter_retry_exhausted","recoverable":false,"violations":[{"field":"verdict","port":"out","reason":"value 'MAYBE' not in allowed values: [\"PASS\", \"FAIL\"]"}]}
> {"kind": "restart_node", "node_id": "check"}
  command_issued {"command":"reopen_run"}
  command_issued check#1 {"command":"restart_node","iter":1,"node_id":"check"}
  node_started check#1
  answered 200 {"base_sha":"<start>","interrupted_git_ops":[],"ok":true,"reused_sub_worktree":true,"spawned":[{"iter":1,"node_id":"check"}]}
> check {"verdict": "PASS"}
  node_delivered check#1 {"after":"<played > check iter-1: completed>","before":"<start>","isolated":true}
  node_completed check#1
  run_completed
  pdo/run-r1: <played > check iter-1: completed> by CI A a.txt
  (completed)
"#,
    )
    .await;
}

/// The process of a script is gone when its outputs are read: it has no second try.
#[tokio::test(start_paused = true)]
async fn outputs_of_a_script_that_are_refused() {
    let graph = r#"
start -> lint
lint -> end
node {"id": "lint", "type": "script", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
"#;
    plays_on_git(
        graph,
        r#"
> launch
  node_started lint#1
> lint edits a.txt 1
> done lint
  node_interrupted lint#1 {"detail":{"kind":"missing_outputs","missing":["out"]},"reason":"script_validation_failed: script node lint failed output validation at iter 1","reason_code":"script_validation_failed"}
  (awaiting_user)
  answered 409 {"detail":{"kind":"missing_outputs","missing":["out"]},"error":"script_validation_failed","recoverable":false}
"#,
    )
    .await;
    plays_on_git(
        graph,
        r#"
> launch
  node_started lint#1
> lint {"note": 1}
  node_interrupted lint#1 {"detail":{"kind":"frontmatter_mismatch","violations":[{"field":"verdict","port":"out","reason":"missing required field"}]},"reason":"script_validation_failed: script node lint failed output validation at iter 1","reason_code":"script_validation_failed"}
  (awaiting_user)
  answered 409 {"detail":{"kind":"frontmatter_mismatch","violations":[{"field":"verdict","port":"out","reason":"missing required field"}]},"error":"script_validation_failed","recoverable":false}
"#,
    )
    .await;
}

/// What git or the log refuses stops the Run, with the work still there to deliver.
#[tokio::test(start_paused = true)]
async fn a_delivery_that_fails() {
    plays_on_git(
        "start -> build\nbuild -> end",
        r#"
> launch
  node_started build#1
> build edits a.txt 1
> build locks
> build
  node_interrupted build#1 {"reason":"delivery_failed: could not deliver build iter-1: git add -A in <repo>/.pdo/runs/r1/worktree failed, refusing to report a delivery that would drop the node's work: fatal: Unable to create '<repo>/.git/worktrees/worktree/index.lock': File exists.","reason_code":"delivery_failed"}
  (awaiting_user)
  answered 500 {"error":"delivery_failed","message":"failed to deliver build's work: git add -A in <repo>/.pdo/runs/r1/worktree failed, refusing to report a delivery that would drop the node's work: fatal: Unable to create '<repo>/.git/worktrees/worktree/index.lock': File exists.","recoverable":false}
> build unlocks
  (awaiting_user)
> {"kind": "restart_node", "node_id": "build"}
  command_issued {"command":"reopen_run"}
  command_issued build#1 {"command":"restart_node","iter":1,"node_id":"build"}
  node_started build#1
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"build"}]}
> build
  node_delivered build#1 {"after":"<played > build iter-1: completed>","before":"<start>","isolated":false}
  node_completed build#1
  run_completed
  pdo/run-r1: <played > build iter-1: completed> by CI A a.txt
  (completed)
"#,
    )
    .await;
    plays_on_git(
        "start -> build\nbuild -> end",
        r#"
> launch
  node_started build#1
> build edits a.txt 1
> log fails
> build
  node_completed build#1
  run_completed
  pdo/run-r1: <played > build iter-1: completed> by CI A a.txt
  (completed)
> done build
  (completed)
  answered 409 {"error":"completion_rejected","message":"run r1 is Completed: cannot complete node build iter 1 — resume the run first","recoverable":false}
"#,
    )
    .await;
}

/// A second repository may be changed, unless it was given to be read: a new file is no change.
#[tokio::test(start_paused = true)]
async fn the_repositories_beside() {
    plays_on_git(
        "start -> build\nbuild -> end",
        r#"
> beside lib
  run_repos_edited {"target_repos":[{"alias":"lib","read_only":false,"repo":"<repo>/beside/lib","sha":"<start>"}]}
> beside doc read-only
  run_repos_edited {"target_repos":[{"alias":"lib","repo":"<repo>/beside/lib","sha":"<start>"},{"alias":"doc","read_only":true,"repo":"<repo>/beside/doc","sha":"<start>"}]}
> launch
  node_started build#1
> build edits lib:kept.txt changed
> build edits doc:new.txt 1
> build edits doc:kept.txt changed
> build
  answered 409 {"alias":"doc","error":"secondary_repo_dirtied","message":"the read-only secondary repo 'doc' (<repo>/.pdo/runs/r1/repos/doc) has uncommitted changes to tracked files; revert them (git checkout) before completing — a secondary is read-only (#465)","recoverable":true}
> build edits doc:kept.txt kept
> build
  node_completed build#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// The user lets an interactive node go; until then neither its agent nor the end of its turn does.
#[tokio::test(start_paused = true)]
async fn a_node_its_user_has_not_released() {
    plays_on_git(
        r#"
start -> chat
chat -> end
node {"id": "chat", "interactive": true}
"#,
        r#"
> launch
  node_started chat#1
> chat edits a.txt 1
> chat writes
> done chat {"auto": true}
  answered 409 {"error":"completion_not_released","message":"this interactive node has not been released; ask the user to choose \"Auto-approve when ready\" in the Approve menu (or to click \"Approve\"), then retry","recoverable":true}
> done chat
  answered 409 {"error":"completion_not_released","message":"this interactive node has not been released; ask the user to choose \"Auto-approve when ready\" in the Approve menu (or to click \"Approve\"), then retry","recoverable":true}
> release chat
  node_completion_released chat#1
  answered 200 {"ok":true,"released":true}
> done chat {"auto": true}
  node_delivered chat#1 {"after":"<played > chat iter-1: completed>","before":"<start>","isolated":false}
  node_auto_completed chat#1
  run_completed
  pdo/run-r1: <played > chat iter-1: completed> by CI A a.txt
  (completed)
  answered 200 ok
> done chat
  (completed)
  answered 409 {"error":"completion_rejected","message":"run r1 is Completed: cannot complete node chat iter 1 — resume the run first","recoverable":false}
"#,
    )
    .await;
}

/// The tree a node worked in apart is gone: nothing is delivered, and the Run waits for its user.
#[tokio::test(start_paused = true)]
async fn a_node_whose_files_are_gone() {
    plays_on_git(
        r#"
start -> build
build -> end
node {"id": "build", "isolated_worktree": true}
"#,
        r#"
> launch
  node_started build#1
> build edits a.txt 1
> build loses its files
> build
  node_interrupted build#1 {"reason":"delivery_failed: could not deliver build iter-1: git add -A failed to run in <repo>/.pdo/runs/r1/nodes/build/iter-1: No such file or directory (os error 2)","reason_code":"delivery_failed"}
  (awaiting_user)
  answered 500 {"error":"delivery_failed","message":"failed to deliver build's work: git add -A failed to run in <repo>/.pdo/runs/r1/nodes/build/iter-1: No such file or directory (os error 2)","recoverable":false}
"#,
    )
    .await;
}

/// A live artifact is never asked for, and what it says is never checked.
#[tokio::test(start_paused = true)]
async fn a_live_artifact() {
    plays_on_git(
        r#"
start -> check
check -> end
node {"id": "check", "live_artifacts": [{"name": "preview", "frontmatter": {"verdict": {"type": "enum", "allowed": ["PASS", "FAIL"]}}}]}
"#,
        r#"
> launch
  node_started check#1
> done check
  answered 409 {"error":"missing_outputs","missing":["out"],"recoverable":true}
> check edits .pdo/artifacts/check/iter-1/live/preview.md ---|verdict: MAYBE|---
> check
  node_completed check#1
  run_completed
  (completed)
"#,
    )
    .await;
}

/// The end of a node does not end a Run while another one waits for its user. The user may end both.
#[tokio::test(start_paused = true)]
async fn a_node_that_ends_while_another_waits() {
    let graph = r#"
start -> work
work -> end
node {"id": "chat", "interactive": true, "on_demand": true}
"#;
    plays_on_git(
        graph,
        r#"
> launch
  node_started work#1
> start chat
  node_started chat#1
  answered 200 {"iter":1,"ok":true}
> chat writes
> done chat
  answered 409 {"error":"completion_not_released","message":"this interactive node has not been released; ask the user to choose \"Auto-approve when ready\" in the Approve menu (or to click \"Approve\"), then retry","recoverable":true}
> work
  node_completed work#1
  run_completed
  (completed)
"#,
    )
    .await;
    plays_on_git(
        graph,
        r#"
> launch
  node_started work#1
> start chat
  node_started chat#1
  answered 200 {"iter":1,"ok":true}
> chat writes
> done chat
  answered 409 {"error":"completion_not_released","message":"this interactive node has not been released; ask the user to choose \"Auto-approve when ready\" in the Approve menu (or to click \"Approve\"), then retry","recoverable":true}
> work writes
> {"kind": "mark_node_done", "node_id": "work"}
  node_completed work#1 {"source":"mark_node_done"}
  command_issued work#1 {"command":"mark_node_done","iter":1,"node_id":"work"}
  run_completed
  (completed)
  answered 200 {"ok":true}
"#,
    )
    .await;
}

/// An end that is said again changes nothing, whoever says it and whatever became of the Run. One that
/// comes too soon or too late is refused, and the user may still settle a Run that failed.
#[tokio::test(start_paused = true)]
async fn an_end_said_again_too_soon_or_too_late() {
    plays_on_git(
        r#"
start -> work
work -> check
check -> end
"#,
        r#"
> {"kind": "mark_node_done", "node_id": "work"}
  answered 409 {"error":"completion_rejected","message":"node work iter 1 was never started (no node_started event): cannot complete","recoverable":false}
> done check
  answered 409 {"error":"completion_rejected","message":"node check iter 1 was never started (no node_started event): cannot complete","recoverable":false}
> launch
  node_started work#1
> work
  node_completed work#1
  node_started check#1
     - in: read work#1/out
> {"kind": "mark_node_done", "node_id": "work"}
  answered 200 {"noop":true,"ok":true,"reason":"node work iter 1 is already completed: duplicate completion ignored"}
> done work
  answered 200 {"noop":true,"ok":true,"reason":"node work iter 1 is already completed: duplicate completion ignored"}
> {"kind": "mark_node_done", "node_id": "check", "iter": 2}
  answered 409 {"error":"completion_rejected","message":"node check iter 2 was never started (no node_started event): cannot complete","recoverable":false}
> check writes
> run_failed {"reason": "boom"}
  run_failed {"reason":"boom"}
  (failed)
> done check
  (failed)
  answered 409 {"error":"completion_rejected","message":"run r1 is Failed: cannot complete node check iter 1 — resume the run first","recoverable":false}
> {"kind": "mark_node_done", "node_id": "check"}
  command_issued {"command":"reopen_run"}
  node_completed check#1 {"source":"mark_node_done"}
  command_issued check#1 {"command":"mark_node_done","iter":1,"node_id":"check"}
  run_completed
  (completed)
  answered 200 {"ok":true}
> {"kind": "mark_node_done", "node_id": "check"}
  (completed)
  answered 200 {"noop":true,"ok":true,"reason":"node check iter 1 is already completed: duplicate completion ignored"}
> {"kind": "skip_node", "node_id": "work", "reason": "no need"}
  (completed)
  answered 200 {"noop":true,"ok":true,"reason":"node work iter 1 is already completed: duplicate completion ignored"}
> done check
  (completed)
  answered 409 {"error":"completion_rejected","message":"run r1 is Completed: cannot complete node check iter 1 — resume the run first","recoverable":false}
"#,
    )
    .await;
}

/// The user may end an interactive node without letting it go. To let it go is to let its running lap
/// go, unless they name one.
#[tokio::test(start_paused = true)]
async fn the_lap_its_user_lets_go() {
    plays_on_git(
        r#"
start -> chat
chat -> end
node {"id": "chat", "interactive": true}
"#,
        r#"
> launch
  node_started chat#1
> chat writes
> {"kind": "mark_node_done", "node_id": "chat"}
  node_completed chat#1 {"source":"mark_node_done"}
  command_issued chat#1 {"command":"mark_node_done","iter":1,"node_id":"chat"}
  run_completed
  (completed)
  answered 200 {"ok":true}
> retry chat
  command_issued {"command":"reopen_run"}
  node_invalidated chat, end
  node_started chat#2
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"chat"}]}
> chat writes
> release chat {"iter": 1}
  answered 409 {"error":"node_session_not_live","message":"node chat iter 1 has no live session","recoverable":false}
> done chat
  answered 409 {"error":"completion_not_released","message":"this interactive node has not been released; ask the user to choose \"Auto-approve when ready\" in the Approve menu (or to click \"Approve\"), then retry","recoverable":true}
> release chat {}
  node_completion_released chat#2
  answered 200 {"ok":true,"released":true}
> done chat
  node_completed chat#2
  run_completed
  (completed)
  answered 200 ok
"#,
    )
    .await;
}

/// What a terminal showed can still be read once its session is over.
#[tokio::test(start_paused = true)]
async fn the_terminal_of_a_node_that_ended() {
    plays_on_git(
        r#"
start -> lint
lint -> build
build -> check
check -> end
node {"id": "lint", "type": "script"}
node {"id": "check", "type": "script", "outputs": [{"name": "out", "frontmatter": {"verdict": {"type": "string"}}}]}
"#,
        r#"
> launch
  node_started lint#1
> lint prints no warning and leaves
> lint
  node_completed lint#1
  node_started build#1
     - in: read lint#1/out
> terminals
  lint#1: no warning
> build prints half done
> retry build
  node_stopped build#1 {"reason":"stopped_by_user"}
  node_invalidated build, check, end
  node_started build#2
     - in: read lint#1/out
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"invalidated":["check","end"],"iter":2,"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":2,"node_id":"build"}]}
> terminals
  build#1: half done
  lint#1: no warning
> build prints all done
> build
  node_completed build#2
  node_started check#1
> check prints cannot tell and leaves
> check
  node_interrupted check#1 {"detail":{"kind":"frontmatter_mismatch","violations":[{"field":"verdict","port":"out","reason":"missing required field"}]},"reason":"script_validation_failed: script node check failed output validation at iter 1","reason_code":"script_validation_failed"}
  (awaiting_user)
  answered 409 {"detail":{"kind":"frontmatter_mismatch","violations":[{"field":"verdict","port":"out","reason":"missing required field"}]},"error":"script_validation_failed","recoverable":false}
> terminals
  (awaiting_user)
  build#1: half done
  build#2: all done
  check#1: cannot tell
  lint#1: no warning
"#,
    )
    .await;
    plays_on_git(
        r#"
start -> build
build -> end
"#,
        r#"
> launch
  node_started build#1
> build prints gave up and leaves
> fail build {"reason": "cannot build"}
  node_failed build#1 {"reason":"cannot build"}
  run_interrupted {"reason":"agent_fail_awaiting: node build failed (awaiting your confirmation): cannot build","reason_code":"agent_fail_awaiting"}
  (awaiting_user)
  answered 200 ok
> terminals
  (awaiting_user)
  build#1: gave up
"#,
    )
    .await;
}
