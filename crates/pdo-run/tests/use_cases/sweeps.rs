//! What the daemon does of a Run by itself, when it looks at the sessions of its nodes and when it
//! starts again (`play.rs` and `machine.rs` say how to read a play).

use crate::play::plays;

/// A node whose session died waits for the operator, and its place goes to the next one.
#[tokio::test(start_paused = true)]
async fn a_session_that_died() {
    plays(
        r#"
start -> a
start -> b
a -> c
b -> c
c -> end
"#,
        r#"
> cap 1
> launch
  node_started a#1
  node_waiting b#1 {"cap":1,"live_sessions":1}
> sweep
> session a dies
> sweep
  node_interrupted a#1 {"diagnostics":{"correlated_deaths":0,"harness_error":null,"tmux_server_alive":true},"reason":"session_died: tmux session pdo-r1-a-iter-1 no longer exists · it ended within 2 s of its start: check that its harness is logged in and knows the node's model"}
  node_started b#1
  (awaiting_user)
> sweep
  (awaiting_user)
> retry a
  command_issued {"command":"reopen_run"}
  node_invalidated a, c, end
  node_waiting a#2 {"cap":1,"live_sessions":1}
  answered 200 {"invalidated":["c","end"],"ok":true,"reason":"node a iter 2 is queued behind the session cap: it will spawn when a slot frees — do not re-issue","waiting":true}
> b
  node_completed b#1
  node_started a#2
"#,
    )
    .await;
    // The whole server went down: each death says it was not the only one.
    plays(
        r#"
start -> a
start -> b
a -> c
b -> c
c -> end
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> session a dies
> session b dies
> sweep
  node_interrupted a#1 {"diagnostics":{"correlated_deaths":1,"harness_error":null,"tmux_server_alive":true},"reason":"session_died: tmux session pdo-r1-a-iter-1 no longer exists · it ended within 2 s of its start: check that its harness is logged in and knows the node's model"}
  node_interrupted b#1 {"diagnostics":{"correlated_deaths":1,"harness_error":null,"tmux_server_alive":true},"reason":"session_died: tmux session pdo-r1-b-iter-1 no longer exists · it ended within 2 s of its start: check that its harness is logged in and knows the node's model"}
  (awaiting_user)
"#,
    )
    .await;
    // Seen late, it lived no longer.
    plays(
        r#"
start -> a
a -> end
"#,
        r#"
> launch
  node_started a#1
> session a dies
> minutes 3
> sweep
  node_interrupted a#1 {"diagnostics":{"correlated_deaths":0,"harness_error":null,"tmux_server_alive":true},"reason":"session_died: tmux session pdo-r1-a-iter-1 no longer exists · it ended within 2 s of its start: check that its harness is logged in and knows the node's model"}
  (awaiting_user)
"#,
    )
    .await;
    // It had said it was done.
    plays(
        r#"
start -> a
a -> end
"#,
        r#"
> launch
  node_started a#1
> session a dies
> a answers
  node_completed a#1
> sweep
> tick
"#,
    )
    .await;
}

/// The end of a turn completes a node when the instance asks for it, its outputs are there and
/// nothing was written for a minute.
#[tokio::test(start_paused = true)]
async fn a_turn_that_ended() {
    plays(
        r#"
start -> a
a -> b
b -> end
"#,
        r#"
> launch
  node_started a#1
> a writes
> transcript a turn_state/turn_ended
> autocomplete on
> sweep
> minutes 2
> sweep
  node_auto_completed a#1
  node_started b#1
     - in: read a#1/out
"#,
    )
    .await;
    // The transcripts of a node with its own Claude account are under it.
    plays(
        r#"
start -> a
a -> end
"#,
        r#"
> launch
  node_started a#1
> account a alice
> a writes
> transcript a turn_state/turn_ended
> autocomplete on
> minutes 2
> sweep
  node_auto_completed a#1
  run_completed
  (completed)
"#,
    )
    .await;
    // Nobody asked for it.
    plays(
        r#"
start -> a
a -> end
"#,
        r#"
> launch
  node_started a#1
> a writes
> transcript a turn_state/turn_ended
> minutes 2
> sweep
> autocomplete on
> sweep
  node_auto_completed a#1
  run_completed
  (completed)
"#,
    )
    .await;
    // No outputs, then a turn that goes on.
    plays(
        r#"
start -> a
a -> end
"#,
        r#"
> launch
  node_started a#1
> autocomplete on
> transcript a turn_state/turn_ended
> minutes 2
> sweep
> a writes
> transcript a turn_state/in_tool_call
> minutes 2
> sweep
"#,
    )
    .await;
}

/// An agent that goes back to work ends the wait of its turn, no other wait.
#[tokio::test(start_paused = true)]
async fn a_turn_that_goes_on() {
    plays(
        r#"
start -> a
a -> end
node {"id": "a", "interactive": true}
"#,
        r#"
> launch
  node_started a#1
> node_awaiting_user a#1 {"cause": "turn_ended"}
  node_awaiting_user a#1 {"cause":"turn_ended"}
  (awaiting_user)
> transcript a turn_state/turn_ended
  (awaiting_user)
> sweep
  (awaiting_user)
> transcript a turn_state/in_tool_call
  (awaiting_user)
> sweep
  node_resumed a#1 {"source":"agent_resumed"}
"#,
    )
    .await;
    plays(
        r#"
start -> a
a -> end
node {"id": "a", "interactive": true}
"#,
        r#"
> launch
  node_started a#1
> node_awaiting_user a#1 {"cause": "declared", "message": "Which one?"}
  node_awaiting_user a#1 {"cause":"declared","message":"Which one?"}
  (awaiting_user)
> transcript a turn_state/in_tool_call
  (awaiting_user)
> autocomplete on
  (awaiting_user)
> minutes 2
  (awaiting_user)
> sweep
  (awaiting_user)
> session a dies
  (awaiting_user)
> sweep
  node_interrupted a#1 {"diagnostics":{"correlated_deaths":0,"harness_error":null,"tmux_server_alive":true},"reason":"session_died: tmux session pdo-r1-a-iter-1 no longer exists"}
  (awaiting_user)
"#,
    )
    .await;
}

/// A harness that does not say its turn ended is read for it.
#[tokio::test(start_paused = true)]
async fn a_turn_no_harness_reports() {
    plays(
        r#"
start -> a
a -> end
node {"id": "a", "interactive": true, "pin_harness": "copilot"}
"#,
        r#"
> launch
  node_started a#1
> transcript a transcript/copilot
> sweep
> minutes 2
> sweep
  a#1 is said to wait for its user
"#,
    )
    .await;
    // An agent that works alone waits for nobody.
    plays(
        r#"
start -> a
a -> end
node {"id": "a", "pin_harness": "copilot"}
"#,
        r#"
> launch
  node_started a#1
> transcript a transcript/copilot
> minutes 2
> sweep
"#,
    )
    .await;
}

/// A Run where nothing runs any more and nothing will is given back to the operator, after the time a
/// start may take.
#[tokio::test(start_paused = true)]
async fn a_run_that_stopped_by_itself() {
    // Its next nodes were never started.
    plays(
        r#"
start -> a
a -> b
a -> c
b -> end
c -> end
"#,
        r#"
> launch
  node_started a#1
> a answers
  node_completed a#1
> sweep
> minutes 3
> sweep
  run_interrupted {"reason":"run_stalled: ready node(s) never driven — no live node, idle 180s (silent spawn-abort, #279): b, c","reason_code":"run_stalled"}
  (awaiting_user)
> sweep
  (awaiting_user)
"#,
    )
    .await;
    // What failed holds all the rest.
    plays(
        r#"
start -> a
start -> b
a -> c
b -> c
c -> end
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_failed a#1 {"reason": "out of credit"}
  node_failed a#1 {"reason":"out of credit"}
> sweep
> b
  node_completed b#1
> sweep
  run_interrupted {"reason":"run_stalled: no live node and nothing schedulable; blocked behind: a","reason_code":"run_stalled"}
  (awaiting_user)
"#,
    )
    .await;
    // Past its first lap, a loop is for the operator to route.
    plays(
        r#"
start -> build
build -> check
check -> build when {"ok": {"eq": false}}
check -> end when {"ok": {"eq": true}}
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#,
        r#"
> launch
  node_started build#1
     - in: not available yet — its upstream check has produced nothing in this Run. Work without it.
> build
  node_completed build#1
  node_started check#1
     - in: read build#1/out
> check {"ok": false}
  node_completed check#1
  loop_iter_started {"iter":2,"loop_node_id":"fix","max_iter":3}
  node_started build#2
     - in: read check#1/out
> node_failed build#2 {"reason": "out of credit"}
  node_failed build#2 {"reason":"out of credit"}
> minutes 3
> sweep
"#,
    )
    .await;
}

/// A question the harness asks before it takes its prompt waits for a person, and leaves the screen
/// when it is answered. One answer closes the harness: its node fails, saying what was asked.
#[tokio::test(start_paused = true)]
async fn a_question_of_the_harness() {
    const GRAPH: &str = "start -> a\na -> end";
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
> screen a clear
> screen a trust
  node_awaiting_user a#1 {"cause":"harness_dialog","dialog":{"hint":"The node resumes as soon as you answer. « No, exit » exits Claude Code: the node then fails.","id":"folder_trust","summary":"Claude Code asks whether you trust the Run's folder","title":"Claude Code is asking you"},"message":"Trust the files in this folder? Answer « Yes, I trust this folder » or « No, exit » in the terminal"}
  (awaiting_user)
> screen a trust
  (awaiting_user)
> screen a clear
  node_resumed a#1 {"source":"harness_dialog_answered"}
> screen a trust
> minutes 1
> session a dies
> sweep
  node_interrupted a#1 {"diagnostics":{"correlated_deaths":0,"harness_error":null,"tmux_server_alive":true},"reason":"session_died: tmux session pdo-r1-a-iter-1 no longer exists"}
  (awaiting_user)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
> screen a trust
  node_awaiting_user a#1 {"cause":"harness_dialog","dialog":{"hint":"The node resumes as soon as you answer. « No, exit » exits Claude Code: the node then fails.","id":"folder_trust","summary":"Claude Code asks whether you trust the Run's folder","title":"Claude Code is asking you"},"message":"Trust the files in this folder? Answer « Yes, I trust this folder » or « No, exit » in the terminal"}
  (awaiting_user)
> session a dies
  (awaiting_user)
> sweep
  node_failed a#1 {"diagnostics":{"correlated_deaths":0,"harness_error":null,"tmux_server_alive":true},"reason":"harness_dialog_exit: Claude Code asks whether you trust the Run's folder, and the answer exited it · restart the node to be asked again","reason_code":"harness_dialog_exit"}
  run_interrupted {"reason":"harness_dialog_exit: a: Claude Code asks whether you trust the Run's folder, and the answer exited it · restart the node to be asked again","reason_code":"harness_dialog_exit"}
  (awaiting_user)
"#,
    )
    .await;
    plays(
        GRAPH,
        r#"
> launch
  node_started a#1
> screen a trust
  node_awaiting_user a#1 {"cause":"harness_dialog","dialog":{"hint":"The node resumes as soon as you answer. « No, exit » exits Claude Code: the node then fails.","id":"folder_trust","summary":"Claude Code asks whether you trust the Run's folder","title":"Claude Code is asking you"},"message":"Trust the files in this folder? Answer « Yes, I trust this folder » or « No, exit » in the terminal"}
  (awaiting_user)
> screen a clear
  node_resumed a#1 {"source":"harness_dialog_answered"}
> session a dies
> runner says a attempt 1 died
  node_failed a#1 {"reason":"harness_dialog_exit: Claude Code asks whether you trust the Run's folder, and the answer exited it · restart the node to be asked again","reason_code":"harness_dialog_exit"}
  run_interrupted {"reason":"harness_dialog_exit: a: Claude Code asks whether you trust the Run's folder, and the answer exited it · restart the node to be asked again","reason_code":"harness_dialog_exit"}
  (awaiting_user)
  Applied
"#,
    )
    .await;
}

/// The Runner of a Run says that a session died before any sweep: what it says of an attempt that is
/// over changes nothing.
#[tokio::test(start_paused = true)]
async fn a_death_told_by_the_runner() {
    plays(
        r#"
start -> a
start -> b
a -> c
b -> c
c -> end
"#,
        r#"
> cap 1
> launch
  node_started a#1
  node_waiting b#1 {"cap":1,"live_sessions":1}
> {"kind": "restart_node", "node_id": "a"}
  command_issued a#1 {"command":"restart_node","iter":1,"node_id":"a"}
  node_started a#1
  answered 200 {"base_sha":null,"interrupted_git_ops":[],"ok":true,"reused_sub_worktree":false,"spawned":[{"iter":1,"node_id":"a"}]}
> runner says a attempt 1 died
  Moot
> session a dies
> runner says a attempt 2 died
  node_interrupted a#1 {"reason":"session_died: exit code 3","reason_code":"session_died","source":"runner"}
  node_started b#1
  (awaiting_user)
  Applied
> runner says a attempt 2 died
  (awaiting_user)
  Moot
> b
  node_completed b#1
  (awaiting_user)
"#,
    )
    .await;
}

/// The Runner tells a death again until the log has it.
#[tokio::test(start_paused = true)]
async fn a_death_the_log_refused() {
    plays(
        r#"
start -> a
a -> end
"#,
        r#"
> launch
  node_started a#1
> session a dies
> log fails
> runner says a attempt 1 died
  Failed
> runner says a attempt 1 died
  node_interrupted a#1 {"reason":"session_died: exit code 3","reason_code":"session_died","source":"runner"}
  (awaiting_user)
  Applied
"#,
    )
    .await;
}

/// The daemon starts again while the sessions go on: it looks for the questions of the harness it had
/// not seen, on the nodes that still start, and for the end of those it had seen.
#[tokio::test(start_paused = true)]
async fn a_daemon_that_starts_again_under_live_sessions() {
    plays(
        r#"
start -> a
start -> b
b -> c
a -> end
c -> end
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> minutes 4
> b
  node_completed b#1
  node_started c#1
     - in: read b#1/out
> restart
> sweep
> screen a trust
> screen c trust
  node_awaiting_user c#1 {"cause":"harness_dialog","dialog":{"hint":"The node resumes as soon as you answer. « No, exit » exits Claude Code: the node then fails.","id":"folder_trust","summary":"Claude Code asks whether you trust the Run's folder","title":"Claude Code is asking you"},"message":"Trust the files in this folder? Answer « Yes, I trust this folder » or « No, exit » in the terminal"}
  (awaiting_user)
> restart
  (awaiting_user)
> sweep
  (awaiting_user)
> screen c clear
  node_resumed c#1 {"source":"harness_dialog_answered"}
"#,
    )
    .await;
    // Another wait is not one of the harness.
    plays(
        r#"
start -> a
a -> end
"#,
        r#"
> launch
  node_started a#1
> node_awaiting_user a#1 {"cause": "declared", "message": "Which one?"}
  node_awaiting_user a#1 {"cause":"declared","message":"Which one?"}
  (awaiting_user)
> restart
  (awaiting_user)
> sweep
  (awaiting_user)
> screen a trust
  (awaiting_user)
> screen a clear
  (awaiting_user)
"#,
    )
    .await;
}

/// The daemon starts again: the sessions are gone, not the work.
#[tokio::test(start_paused = true)]
async fn a_daemon_that_starts_again() {
    plays(
        r#"
start -> a
start -> b
a -> c
b -> c
c -> end
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> node_awaiting_user b#1 {"cause": "declared"}
  node_awaiting_user b#1 {"cause":"declared"}
  (awaiting_user)
> reboot
  node_interrupted a#1 {"reason":"session_died: tmux session pdo-r1-a-iter-1 no longer exists (daemon restarted while the node held a session)"}
  node_interrupted b#1 {"reason":"session_died: tmux session pdo-r1-b-iter-1 no longer exists (daemon restarted while the node held a session)"}
  (awaiting_user)
> reboot
  (awaiting_user)
"#,
    )
    .await;
    // A Run that is over holds no session.
    plays(
        r#"
start -> a
start -> b
a -> c
b -> c
c -> end
"#,
        r#"
> launch
  node_started a#1
  node_started b#1
> run_failed
  run_failed
  (failed)
> reboot
  node_interrupted a#1 {"reason":"boot_recovery: run is Failed (terminal) but node left session-holding (Running) across a daemon restart (session pdo-r1-a-iter-1)"}
  node_interrupted b#1 {"reason":"boot_recovery: run is Failed (terminal) but node left session-holding (Running) across a daemon restart (session pdo-r1-b-iter-1)"}
  (failed)
> reboot
  (failed)
"#,
    )
    .await;
    // A node held by its child Runs does not need its session.
    plays(
        r#"
start -> boss
boss -> after
after -> end
"#,
        r#"
> launch
  node_started boss#1
> boss launches c1
> boss
  node_awaiting_user boss#1 {"active":1,"failed":0,"reason":"children_pending"}
  (awaiting_user)
  answered 409 {"active":1,"error":"children_pending","failed":0,"message":"node `boss` is held by its child runs: 1 active — wait for them with `pdo run wait --all`, then complete again","node_id":"boss","recoverable":true}
> reboot
  (awaiting_user)
> child c1 run_completed
  node_completed boss#1 {"source":"children_settled"}
  node_started after#1
     - in: read boss#1/out
"#,
    )
    .await;
    // The place it held goes to the next one.
    plays(
        r#"
start -> a
start -> b
a -> c
b -> c
c -> end
"#,
        r#"
> cap 1
> launch
  node_started a#1
  node_waiting b#1 {"cap":1,"live_sessions":1}
> reboot
  node_interrupted a#1 {"reason":"session_died: tmux session pdo-r1-a-iter-1 no longer exists (daemon restarted while the node held a session)"}
  node_started b#1
  (awaiting_user)
"#,
    )
    .await;
}
