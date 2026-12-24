//! What each event does in each status.

use pretty_assertions::{assert_eq, assert_str_eq};

use super::*;

/// A table of `rows` by `columns`, each cell what `cell` says.
fn table(
    rows: &[(&str, &str)],
    columns: &[(&str, &str)],
    cell: impl Fn(&str, &str) -> String,
) -> String {
    let mut lines = vec![columns
        .iter()
        .fold(format!("{:<20}", ""), |line, (name, _)| {
            format!("{line} {name:<14}")
        })];
    lines.extend(rows.iter().map(|(name, before)| {
        columns
            .iter()
            .fold(format!("{name:<20}"), |line, (_, event)| {
                format!("{line} {:<14}", cell(before, event))
            })
    }));
    let lines: Vec<_> = lines.iter().map(|line| line.trim_end()).collect();
    lines.join("\n")
}

fn word(status: impl serde::Serialize) -> String {
    json!(status).as_str().unwrap().to_string()
}

#[test]
fn what_each_event_does_to_a_run_in_each_status() {
    let rows = [
        ("running", ""),
        ("awaiting_user", "> run_interrupted {\"reason\": \"x\"}"),
        ("completed", "> run_completed"),
        ("failed", "> run_failed"),
        ("skipped", "> run_skipped"),
        ("halted", "> run_halted"),
        ("paused", "> run_paused"),
        ("archived", "> run_archived"),
        ("waiting_for_runner", "> run_waiting_for_runner"),
        ("preparing", "> run_preparing {\"runner\": \"r\"}"),
    ];
    let columns = [
        ("paused", "> run_paused"),
        ("resumed", "> run_resumed"),
        ("interrupted", "> run_interrupted"),
        ("waiting", "> run_waiting_for_runner"),
        ("preparing", "> run_preparing {\"runner\": \"r\"}"),
        ("assigned", "> run_assigned {\"runner\": \"r\"}"),
        (
            "reopen_run",
            "> command_issued {\"command\": \"reopen_run\"}",
        ),
        (
            "resume_run",
            "> command_issued {\"command\": \"resume_run\"}",
        ),
        ("modified", "> pipeline_modified"),
        ("conflict", "> merge_conflict_detected a#1"),
    ];
    let seen = table(&rows, &columns, |before, event| {
        word(run(&format!("> run_started\n{before}\n{event}")).status)
    });
    assert_str_eq!(
        seen,
        r#"                     paused         resumed        interrupted    waiting        preparing      assigned       reopen_run     resume_run     modified       conflict
running              paused         running        awaiting_user  waiting_for_runner preparing      running        running        running        running        running
awaiting_user        paused         awaiting_user  awaiting_user  awaiting_user  awaiting_user  awaiting_user  running        running        awaiting_user  awaiting_user
completed            completed      completed      completed      completed      completed      completed      running        running        completed      completed
failed               failed         failed         failed         failed         failed         failed         running        running        failed         failed
skipped              skipped        skipped        skipped        skipped        skipped        skipped        running        running        skipped        skipped
halted               halted         halted         halted         halted         halted         halted         running        running        halted         halted
paused               paused         running        awaiting_user  paused         paused         paused         paused         paused         paused         paused
archived             archived       archived       archived       archived       archived       archived       archived       archived       archived       archived
waiting_for_runner   waiting_for_runner waiting_for_runner awaiting_user  waiting_for_runner waiting_for_runner running        waiting_for_runner waiting_for_runner waiting_for_runner waiting_for_runner
preparing            preparing      preparing      awaiting_user  preparing      preparing      running        preparing      preparing      preparing      preparing"#
    );
    let live = rows.map(|(name, before)| {
        let status = run(&format!("> run_started\n{before}")).status;
        assert_eq!(word(&status), name);
        (
            name,
            status.is_live(),
            status.is_terminal(),
            status.before_first_node(),
        )
    });
    assert_eq!(
        live,
        [
            ("running", true, false, false),
            ("awaiting_user", true, false, false),
            ("completed", false, true, false),
            ("failed", false, true, false),
            ("skipped", false, true, false),
            ("halted", false, true, false),
            ("paused", true, false, false),
            ("archived", false, true, false),
            ("waiting_for_runner", true, false, true),
            ("preparing", true, false, true)
        ]
    );
}

#[test]
fn what_each_event_does_to_a_node_in_each_status() {
    let started = "> node_started a#2";
    let rows = [
        ("(absent)", String::new()),
        ("waiting", "> node_waiting a#2".to_string()),
        ("running", started.to_string()),
        (
            "awaiting_user",
            format!("{started}\n> node_awaiting_user a#2"),
        ),
        ("completed", format!("{started}\n> node_completed a#2")),
        (
            "skipped",
            "> node_completed a#2 {\"skipped\": true}".to_string(),
        ),
        ("failed", format!("{started}\n> node_failed a#2")),
        ("stopped", format!("{started}\n> node_stopped a#2")),
        ("stale", format!("{started}\n> node_stale a#2")),
        ("interrupted", format!("{started}\n> node_interrupted a#2")),
    ];
    let columns = [
        ("waiting", "> node_waiting a#2"),
        ("started", "> node_started a#2"),
        ("released", "> node_completion_released a#2"),
        ("resumed", "> node_resumed a#2"),
        ("awaiting", "> node_awaiting_user a#2"),
        ("completed", "> node_completed a#2"),
        ("skipped", "> node_completed a#2 {\"skipped\": true}"),
        (
            "by hand",
            "> node_completed a#2 {\"skipped\": true, \"source\": \"skip_node\"}",
        ),
        ("failed", "> node_failed a#2"),
        ("failed #1", "> node_failed a#1"),
        ("interrupted", "> node_interrupted a#2"),
        ("stopped", "> node_stopped a#2"),
        ("stale", "> node_stale a#2"),
        ("run_resumed", "> run_resumed"),
        (
            "reopen_run",
            "> command_issued {\"command\": \"reopen_run\"}",
        ),
    ];
    let node = |journal: &str| run(journal).nodes.remove("a");
    let rows = rows
        .each_ref()
        .map(|(name, before)| (*name, before.as_str()));
    // Left open: a completed node that is stopped, which no document allows. A node cut short stays as
    // it is when its Run, not finished, reopens: the command itself starts it again (CORE-655).
    let open = |before: &str, event: &str| {
        event.contains("node_stopped") && before.contains("node_completed")
    };
    let seen = table(&rows, &columns, |before, event| {
        if open(before, event) {
            return "?".into();
        }
        node(&format!("> run_started\n{before}\n{event}")).map_or("-".into(), |a| word(a.status))
    });
    assert_str_eq!(
        seen,
        r#"                     waiting        started        released       resumed        awaiting       completed      skipped        by hand        failed         failed #1      interrupted    stopped        stale          run_resumed    reopen_run
(absent)             waiting        running        -              -              -              -              skipped        skipped        -              -              interrupted    -              -              -              -
waiting              waiting        running        running        waiting        awaiting_user  completed      completed      completed      failed         waiting        interrupted    stopped        stale          waiting        waiting
running              waiting        running        running        running        awaiting_user  completed      completed      completed      failed         running        interrupted    stopped        stale          running        running
awaiting_user        waiting        running        running        running        awaiting_user  completed      completed      completed      failed         awaiting_user  interrupted    stopped        stale          awaiting_user  awaiting_user
completed            waiting        running        running        completed      awaiting_user  completed      completed      completed      failed         completed      interrupted    ?              stale          completed      completed
skipped              waiting        running        running        skipped        awaiting_user  completed      skipped        skipped        failed         skipped        interrupted    ?              stale          skipped        skipped
failed               waiting        running        running        failed         awaiting_user  completed      completed      completed      failed         failed         interrupted    stopped        stale          failed         failed
stopped              waiting        running        running        stopped        awaiting_user  completed      completed      skipped        failed         stopped        interrupted    stopped        stale          stopped        stopped
stale                waiting        running        running        stale          awaiting_user  completed      completed      completed      failed         stale          interrupted    stopped        stale          stale          stale
interrupted          waiting        running        running        interrupted    awaiting_user  completed      completed      skipped        failed         interrupted    interrupted    stopped        stale          interrupted    interrupted"#
    );
    let says = rows.map(|(name, before)| {
        let Some(NodeState { status, .. }) = node(&format!("> run_started\n{before}")) else {
            return (name, [false; 4]);
        };
        assert_eq!(word(&status), name);
        (
            name,
            [
                status.holds_session(),
                status.can_progress(),
                status.is_interrupted(),
                status.is_settled_complete(),
            ],
        )
    });
    assert_eq!(
        says,
        [
            ("(absent)", [false, false, false, false]),
            ("waiting", [false, true, false, false]),
            ("running", [true, true, false, false]),
            ("awaiting_user", [true, true, false, false]),
            ("completed", [false, false, false, true]),
            ("skipped", [false, false, false, true]),
            ("failed", [false, false, false, false]),
            ("stopped", [false, false, false, false]),
            ("stale", [false, false, false, false]),
            ("interrupted", [false, false, true, false])
        ]
    );
    // No journal tells it: a node that has not started, in a list of nodes.
    let pending = NodeStatus::Pending;
    assert!(!pending.holds_session() && !pending.can_progress());
}

/// A Run is stalled when it runs, a node went stale and no node is active.
#[test]
fn a_stalled_run() {
    let start = "> run_started\n> node_started a#1\n";
    let rows = [
        ("no stale node", "> node_completed a#1"),
        ("stale", "> node_stale a#1"),
        ("another runs", "> node_stale a#1\n> node_started b#1"),
        ("another waits", "> node_stale a#1\n> node_waiting b#1"),
        (
            "another is done",
            "> node_started b#1\n> node_completed b#1\n> node_stale a#1",
        ),
        ("back", "> node_stale a#1\n> node_started a#1"),
        ("paused", "> node_stale a#1\n> run_paused"),
        ("completed", "> node_stale a#1\n> run_completed"),
        (
            "old resolver",
            "> node_stale a#1\n> merge_resolver_started a#1",
        ),
    ];
    let seen = rows.map(|(name, events)| (name, is_stalled(&run(&format!("{start}{events}")))));
    let stalled = ["stale", "another is done", "old resolver"];
    assert_eq!(seen, rows.map(|(name, _)| (name, stalled.contains(&name))));
}

#[test]
fn whether_every_node_of_a_list_is_completed() {
    let run = run("> run_started\n> node_started a#1\n> node_completed a#1\n> node_started b#1\n> node_failed b#1\n\
                   > node_completed off#1 {\"skipped\": true}");
    let rows: [(&[&str], bool); 6] = [
        (&["a"], true),
        (&["a", "off"], true),
        (&[], false),
        (&["a", "b"], false),
        (&["b"], false),
        (&["a", "missing"], false),
    ];
    let seen = rows.map(|(ids, _)| {
        (
            ids,
            run.all_nodes_completed(&ids.iter().map(|id| id.to_string()).collect::<Vec<_>>()),
        )
    });
    assert_eq!(seen, rows);
    assert_eq!(run.node_status("b"), Some(&NodeStatus::Failed));
    assert_eq!(run.node_status("missing"), None);
    assert_eq!(
        (
            run.latest_completed_iter("missing"),
            run.completed_iters("missing")
        ),
        (None, vec![])
    );
    // The states written before the laps were kept: the lap of the node itself.
    let mut old = run.clone();
    old.nodes.get_mut("a").unwrap().iterations.clear();
    assert_eq!(
        (old.latest_completed_iter("a"), old.completed_iters("a")),
        (Some(1), vec![1])
    );
}

/// The operator's gestures on regions and cycles, summed over the whole journal.
#[test]
fn the_laps_an_operator_grants() {
    let events = events(
        r#"
> run_started {"command": "bump_region", "region_id": "r", "additional_iter": 9, "node_id": "a"}
> command_issued {"command": "bump_region", "region_id": "r", "additional_iter": 2}
> command_issued {"command": "bump_region", "region_id": "r", "additional_iter": 3}
> command_issued {"command": "bump_region", "region_id": "s"}
> command_issued {"command": "end_region", "region_id": "s"}
> command_issued {"command": "end_region"}
> command_issued {"command": "extend_cycle", "node_id": "a", "additional_iter": 2}
> command_issued {"command": "extend_cycle", "node_id": "a", "additional_iter": 3}
> command_issued {"command": "extend_cycle", "node_id": "b"}
> command_issued
"#,
    );
    let mut routes: Vec<_> = collect_region_routes(&events).into_iter().collect();
    routes.sort_by(|a, b| a.0.cmp(&b.0));
    let route = |bumped_by, ended| RegionRoute { bumped_by, ended };
    assert_eq!(
        routes,
        [("r".into(), route(5, false)), ("s".into(), route(0, true))]
    );
    let extensions: Vec<_> = collect_cycle_extensions(&events).into_iter().collect();
    assert_eq!(extensions, [("a".to_string(), 5)]);
}

#[test]
fn the_code_at_the_head_of_a_reason() {
    let rows = [
        ("session_died: its session is gone", Some("session_died")),
        ("code_2: x", Some("code_2")),
        ("Session died: gone", None),
        ("two words: gone", None),
        (": gone", None),
        ("session_died:  ", None),
        ("session_died", None),
    ];
    assert_eq!(
        rows.map(|(reason, _)| (reason, parse_reason_code(reason))),
        rows.map(|(reason, code)| (reason, code.map(String::from)))
    );
    assert_eq!(
        interrupt_payload("a_code", "why"),
        json!({ "reason_code": "a_code", "reason": "why" })
    );
}

/// `project` runs on every append: whatever the journal holds, it answers.
#[test]
fn a_journal_that_makes_no_run() {
    assert!(project(&[]).is_none());
    for fragment in [
        "> command_issued {\"command\": \"stop_node\"}",
        "> node_started a#1",
        "> run_completed",
    ] {
        assert!(project(&events(fragment)).is_none(), "{fragment}");
    }
    let started: Event = events("> node_started a#1").remove(0);
    let mut state = RunState::new("run-1".into(), String::new());
    apply_run_event(&mut state, &started);
    assert!(
        state.nodes.is_empty(),
        "{:?} belongs to another applier",
        EventKind::NodeStarted
    );
}
