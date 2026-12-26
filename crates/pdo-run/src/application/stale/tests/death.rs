//! What the end of a session does to its node, and what is said of it.

use pdo_runner::domain::contract::HostDiagnostics;
use pdo_runner::AttemptKey;
use pretty_assertions::assert_eq;

use super::super::restart_race::restarted_since;
use super::super::runner_death::{death_applies, death_event};
use super::*;
use crate::domain::projection::project;

fn dead(harness: &str, log: &str, closed_at: Option<SystemTime>, now: SystemTime) -> Vec<String> {
    let probes = Probes {
        dead: true,
        closed_at,
        transcript: transcript("copilot_starts + copilot_error", now),
        pane: "Stop and wait for limit to reset",
        ..Default::default()
    };
    let log = journal::events(log);
    let seen = assess_node(&probes, &log, "r1", "work", 1, now, true, harness);
    assert_eq!(seen.detection, Detection::SessionDied);
    assert!(!seen.blocked_on_limit);
    assert_eq!(seen.session_death_diagnostics.unwrap().correlated_deaths, 1);
    let looked_at = if harness == COPILOT {
        "session machine transcript closing time"
    } else {
        "session machine closing time"
    };
    assert_eq!(probes.looked_at.take().join(" "), looked_at);
    seen.events.iter().map(told).collect()
}

/// A dead session interrupts its node, with what its machine said. The journal of a harness that
/// exits without an error code says why.
#[test]
fn a_dead_session_interrupts_its_node_and_says_why() {
    let log = "> run_started\n> node_started work#1";
    let told = |harness, error: &str| {
        let expected = format!(
            "node_interrupted work#1 {{\"diagnostics\":{{\"correlated_deaths\":1,\
             \"harness_error\":{error},\"mem_available_kb\":2048,\"swap_free_kb\":512,\
             \"tmux_server_alive\":true}},\
             \"reason\":\"session_died: tmux session pdo-r1-work-iter-1 no longer exists\"}}"
        );
        assert_eq!(dead(harness, log, None, after(9, 0.0)), [expected]);
    };
    told(CLAUDE, "null");
    told(COPILOT, "\"No answer from the model\"");
    // What could not be read is not a zero.
    let gone = SessionDeathDiagnostics {
        tmux_server_alive: Some(false),
        ..Default::default()
    };
    assert_eq!(
        gone.to_json().to_string(),
        "{\"correlated_deaths\":0,\"harness_error\":null,\"mem_available_kb\":null,\
         \"swap_free_kb\":null,\"tmux_server_alive\":false}"
    );
}

/// A session that ends in its first half minute never got to work: its harness did not start.
#[test]
fn a_session_dead_at_its_start_says_what_to_check() {
    // Its start is event 1; what other sessions did does not count.
    let log = "> run_started\n> node_started work#1\n> node_started work#2\n> node_started other#1";
    for (closed, seen, within) in [
        (Some(4.0), 45.0, Some(5)),
        (Some(4.0), 5.0, Some(5)),
        (Some(4.2), 45.0, Some(6)),
        (Some(29.9), 45.0, Some(31)),
        (Some(30.0), 45.0, None),
        (Some(590.0), 600.0, None),
        // tmux drops the fraction of a second: closed in the second of its start.
        (Some(-0.4), 45.0, Some(1)),
        (Some(-1.0), 45.0, Some(1)),
        // The closing time of an older session: how long this one lived is only known to a point.
        (Some(-1.1), 19.0, Some(19)),
        (Some(-1.1), 45.0, None),
        (None, 18.5, Some(19)),
        (None, 30.0, None),
        (None, -1.0, None),
    ] {
        let closed_at = closed.map(|seconds| after(1, seconds));
        let events = dead(CLAUDE, log, closed_at, after(1, seen));
        let expected = within.map_or(String::new(), |seconds| {
            format!(
                " · it ended within {seconds} s of its start: check that its harness is logged in \
                 and knows the node's model"
            )
        });
        let end = format!("no longer exists{expected}\"}}");
        assert!(events[0].ends_with(&end), "{closed:?} {seen}: {events:?}");
    }
    let never_started = dead(CLAUDE, "> run_started", None, after(1, 0.0));
    assert!(never_started[0].ends_with("no longer exists\"}"));
}

/// The answer to the question a harness asks when it starts may close it: the node fails, and the
/// Run waits, both with that question.
#[test]
fn a_harness_closed_by_the_answer_to_its_question_fails_its_node() {
    let dialog =
        crate::domain::harness_dialog::awaiting_payload(&pdo_harness::probes::CLAUDE_DIALOGS[0]);
    let log = format!(
        "> run_started\n> node_started work#1\n> node_awaiting_user work#1 {dialog}\n\
         > node_resumed work#1"
    );
    let summary = pdo_harness::probes::CLAUDE_DIALOGS[0].summary;
    let reason =
        format!("{summary}, and the answer exited it · restart the node to be asked again");
    let closed_by_its_answer = |events: Vec<String>| {
        let failed = format!("\"reason\":\"harness_dialog_exit: {reason}\"");
        let parked = format!("\"reason\":\"harness_dialog_exit: work: {reason}\"");
        events.len() == 2
            && events[0].starts_with("node_failed work#1 {\"diagnostics\":{\"correlated_deaths\":1")
            && events[0].contains(&failed)
            && events[1].starts_with("run_interrupted {")
            && events[1].contains(&parked)
    };
    // The session closed a little after the answer, which was event 3.
    let now = after(4, 0.0);
    let still_asked = log.rsplit_once('\n').unwrap().0;
    assert!(closed_by_its_answer(dead(CLAUDE, still_asked, None, now)));
    assert!(closed_by_its_answer(dead(
        CLAUDE,
        &log,
        Some(after(3, 9.0)),
        now
    )));
    assert!(!closed_by_its_answer(dead(
        CLAUDE,
        &log,
        Some(after(3, 11.0)),
        now
    )));
    assert!(!closed_by_its_answer(dead(CLAUDE, &log, None, now)));
}

/// A session found dead by a look that began before a Restart is the one the Restart killed.
#[test]
fn a_node_restarted_during_the_look_is_left_alone() {
    let log = "> run_started\n> node_started work#1";
    let snapshot = journal::events(log);
    for (since, restarted) in [
        ("", false),
        ("> command_issued work#1", false),
        ("> node_started other#1\n> node_started work#2", false),
        ("> node_started work#1", true),
    ] {
        let fresh = journal::events(&format!("{log}\n{since}"));
        let seen = restarted_since(&snapshot, &fresh, "work", 1);
        assert_eq!(seen, restarted, "{since}");
    }
}

/// The death a Runner tells interrupts the attempt it names, if that one still runs.
#[test]
fn the_death_of_an_attempt_told_by_its_runner() {
    let attempt = |n| format!("> node_started work#1 {{\"attempt\": {n}}}\n");
    let (first, second) = (attempt(1), attempt(2));
    for (log, attempt, applies) in [
        (first.clone(), 1, true),
        (format!("{first}{second}"), 1, false),
        (format!("{first}{second}"), 2, true),
        (format!("{first}> node_completed work#1"), 1, false),
    ] {
        let log = journal::events(&format!("> run_started\n{log}"));
        let key = AttemptKey::new("r1", "work", 1, attempt);
        let run = project(&log).unwrap();
        assert_eq!(death_applies(&log, &run, &key), applies, "{log:?}");
        assert!(!death_applies(
            &log,
            &run,
            &AttemptKey::new("r1", "work", 2, attempt)
        ));
    }
}

/// It says what the Runner read of its own machine, and nothing of this one.
#[test]
fn a_death_told_by_a_runner_carries_what_its_machine_said() {
    let key = AttemptKey::new("r1", "work", 1, 2);
    let told = |host: Option<&HostDiagnostics>| told(&death_event(&key, "exit code 3", host));
    let bare = "node_interrupted work#1 {\"reason\":\"session_died: exit code 3\",\
                \"reason_code\":\"session_died\",\"source\":\"runner\"}";
    assert_eq!(told(None), bare);
    assert_eq!(told(Some(&HostDiagnostics::default())), bare);
    let host = HostDiagnostics {
        mem_available_kb: Some(812 * 1024),
        swap_free_kb: Some(0),
        tmux_server_alive: Some(true),
    };
    assert_eq!(
        told(Some(&host)),
        "node_interrupted work#1 {\"diagnostics\":{\"mem_available_kb\":831488,\"swap_free_kb\":0,\
         \"tmux_server_alive\":true},\"reason\":\"session_died: exit code 3 (memory available 812 \
         MiB, swap free 0 MiB, tmux server alive)\",\"reason_code\":\"session_died\",\
         \"source\":\"runner\"}"
    );
}
