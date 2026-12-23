//! What the sweep reads of the turn of an agent.

use pretty_assertions::{assert_eq, assert_str_eq};

use super::super::turn_end_wait::assess_swept_turn_end;
use super::super::turn_resume::assess_turn_resume;
use super::*;
use crate::domain::projection::project;

/// Started at minute 1, waiting for its user since minute 2.
const WAITS: &str = "> run_started\n> node_started work#1\n\
                     > node_awaiting_user work#1 {\"cause\": \"turn_ended\"}";

/// What the transcript of an agent says a minute after its last line: its work is over
/// (`completes`, when its outputs are there), it waits for its user (`waits`, for a harness that does
/// not say so itself), it went back to work after it had waited (`resumes`).
#[test]
fn the_turn_of_an_agent_read_in_its_transcript() {
    let table = "
claude   | turn_state/turn_ended | completes
claude   | turn_state/turn_ended + claude_woken | resumes
claude   | turn_state/in_tool_call | resumes
claude   | turn_state/awaiting_assistant | resumes
claude   | turn_state/metadata_only | -
claude   | background_work/bash_launched + turn_state/turn_ended | resumes
claude   | background_work/bash_launched + background_work/bash_completed + turn_state/turn_ended | completes
claude   | none | -
copilot  | transcript/copilot | completes waits
copilot  | copilot_ends + copilot_starts | resumes
copilot  | copilot_starts + copilot_error | -
copilot  | none | -
copilot  | background_work/copilot_shell_launched | resumes
copilot  | background_work/copilot_shell_launched + background_work/copilot_shell_completed | completes waits
pi       | pi_ends | completes
pi       | pi_ends + pi_user | resumes
pi       | pi_error | -
opencode | turn_state/turn_ended | -
opencode | turn_state/in_tool_call | -
";
    let log = journal::events(WAITS);
    let run = project(&log).unwrap();
    let wait = run.nodes["work"].awaiting.as_ref().unwrap();
    let mut told = String::from("\n");
    for row in table.trim().lines() {
        let (known, _) = row.rsplit_once(" | ").unwrap();
        let (harness, names) = known.split_once(" | ").unwrap();
        let harness = harness.trim();
        let probes = Probes {
            transcript: transcript(names, after(2, 1.0)),
            outputs: true,
            ..Default::default()
        };
        let (events, now) = (&log[..2], after(3, 1.0));
        let seen = assess_node(&probes, events, "r1", "work", 1, now, true, harness);
        assert!(seen.events.is_empty(), "{row}");
        let completes = seen.detection == Detection::TurnEnded;
        let waits = assess_swept_turn_end(&probes, events, "work", 1, true, harness, now);
        let resumes = assess_turn_resume(&probes, "r1", "work", 1, wait, harness);
        let verdicts = [
            (completes, "completes"),
            (waits, "waits"),
            (resumes.is_some(), "resumes"),
        ];
        let verdicts = verdicts.iter().filter(|(yes, _)| *yes);
        let verdicts = verdicts.map(|(_, name)| *name).collect::<Vec<_>>();
        let verdicts = if verdicts.is_empty() {
            "-".to_string()
        } else {
            verdicts.join(" ")
        };
        told += &format!("{known} | {verdicts}\n");
    }
    assert_str_eq!(told, table);
}

/// A finished turn completes its node when the instance asks for it, after a quiet minute and with
/// the outputs there. What is not needed to decide is not looked at.
#[test]
fn a_finished_turn_completes_its_node_only_when_nothing_is_missing() {
    let quiet_minute = (CLAUDE, true, 60.0, true);
    for ((harness, setting, quiet, outputs), completes, looked_at) in [
        (quiet_minute, true, "session pane transcript outputs"),
        ((CLAUDE, true, 59.0, true), false, "session pane transcript"),
        ((CLAUDE, true, -9.0, true), false, "session pane transcript"),
        (
            (CLAUDE, true, 60.0, false),
            false,
            "session pane transcript outputs",
        ),
        ((CLAUDE, false, 60.0, true), false, "session pane"),
        ((OPENCODE, true, 60.0, true), false, "session"),
    ] {
        let now = after(5, 0.0);
        let written = after(5, -quiet);
        let probes = Probes {
            transcript: transcript("turn_state/turn_ended", written),
            outputs,
            ..Default::default()
        };
        let seen = assess_node(&probes, &[], "r1", "work", 1, now, setting, harness);
        let case = format!("{harness} setting {setting} quiet {quiet} outputs {outputs}");
        assert_eq!(seen.detection == Detection::TurnEnded, completes, "{case}");
        assert_eq!(probes.looked_at.take().join(" "), looked_at, "{case}");
    }
    let still_works = Probes {
        transcript: transcript("turn_state/in_tool_call", after(5, -60.0)),
        ..Default::default()
    };
    let now = after(5, 0.0);
    assess_node(&still_works, &[], "r1", "work", 1, now, true, CLAUDE);
    assert_eq!(
        still_works.looked_at.take().join(" "),
        "session pane transcript"
    );
}

/// The turn end a person already answered is not declared again: only one written after the last
/// answer of this start counts.
#[test]
fn the_sweep_declares_a_wait_once_per_turn() {
    let started = "> run_started\n> node_started work#1\n";
    // The transcript was last written half a minute after this event.
    for (since, written, waits) in [
        ("", 1, true),
        ("> node_resumed work#1", 1, false),
        ("> node_resumed work#1", 2, true),
        ("> node_resumed work#1\n> node_started work#1", 1, true),
        ("> node_resumed other#1", 1, true),
        ("> node_resumed work#2", 1, true),
    ] {
        let probes = |written| Probes {
            transcript: transcript("copilot_ends", written),
            ..Default::default()
        };
        let log = journal::events(&format!("{started}{since}"));
        let written = after(written, 30.0);
        let waits_at = |interactive, harness, seconds| {
            let (probes, now) = (probes(written), written + Duration::from_secs(seconds));
            let waits = assess_swept_turn_end(&probes, &log, "work", 1, interactive, harness, now);
            (waits, probes.looked_at.take().len())
        };
        assert_eq!(
            waits_at(true, COPILOT, 60),
            (waits, 1),
            "{since} {written:?}"
        );
        assert_eq!(waits_at(true, COPILOT, 59), (false, 1), "too early");
        assert_eq!(waits_at(false, COPILOT, 60), (false, 0), "not interactive");
        assert_eq!(waits_at(true, CLAUDE, 60), (false, 0), "its hook says it");
    }
}

/// Only the wait of a turn end is lifted by the agent, and only by what it wrote since.
#[test]
fn an_agent_that_goes_on_lifts_the_wait_of_its_turn_end() {
    for (harness, cause, seconds, lifts, looked_at) in [
        (CLAUDE, "turn_ended", 1.0, true, 1),
        (CLAUDE, "turn_ended", 0.0, false, 1),
        (CLAUDE, "turn_ended", -1.0, false, 1),
        (OPENCODE, "turn_ended", 1.0, false, 0),
        (CLAUDE, "declared", 1.0, false, 0),
        (CLAUDE, "completion_not_released", 1.0, false, 0),
        (CLAUDE, "harness_dialog", 1.0, false, 0),
        (CLAUDE, "children_pending", 1.0, false, 0),
    ] {
        let run = journal::run(&WAITS.replace("turn_ended", cause));
        let wait = run.nodes["work"].awaiting.as_ref().unwrap();
        // It works, or its turn is over and something it launched goes on.
        let left_open = "background_work/bash_launched + turn_state/turn_ended";
        for agent in ["turn_state/in_tool_call", left_open] {
            let probes = Probes {
                transcript: transcript(agent, after(2, seconds)),
                ..Default::default()
            };
            let lifted = assess_turn_resume(&probes, "r1", "work", 1, wait, harness);
            let expected =
                lifts.then(|| "node_resumed work#1 {\"source\":\"agent_resumed\"}".into());
            let case = format!("{harness} {cause} {seconds} {agent}");
            assert_eq!(lifted.as_ref().map(told), expected, "{case}");
            assert_eq!(probes.looked_at.take().len(), looked_at, "{case}");
        }
    }
}

/// The menu of the usage limit: counted at each look, written once for a lap. It says nothing of the
/// turn.
#[test]
fn a_node_stopped_at_the_usage_limit_is_counted_and_told_once() {
    let menu = "❯ 1. Stop and wait for limit to reset";
    let told_before = "> run_started\n> node_blocked_on_limit work#1";
    let elsewhere = "> node_blocked_on_limit work#2\n> node_blocked_on_limit other#1\n\
                     > node_started work#1";
    for (harness, pane, log, blocked, written) in [
        (CLAUDE, menu, "", true, true),
        (CLAUDE, menu, elsewhere, true, true),
        (CLAUDE, menu, told_before, true, false),
        (CLAUDE, "● Running: cargo test", "", false, false),
        (COPILOT, menu, "", false, false),
        (OPENCODE, menu, "", false, false),
    ] {
        let probes = Probes {
            pane,
            outputs: true,
            transcript: transcript("turn_state/turn_ended", after(0, 0.0)),
            ..Default::default()
        };
        let log = journal::events(log);
        let now = after(9, 0.0);
        let seen = assess_node(&probes, &log, "r1", "work", 1, now, true, harness);
        assert_eq!(seen.blocked_on_limit, blocked, "{harness} {pane}");
        let expected = "node_blocked_on_limit work#1 {\"signal\":\"usage_limit_menu\"}";
        let expected = if written {
            vec![expected.to_string()]
        } else {
            vec![]
        };
        let events: Vec<_> = seen.events.iter().map(told).collect();
        assert_eq!(events, expected, "{harness} {pane} {log:?}");
        assert_eq!(seen.detection == Detection::TurnEnded, harness == CLAUDE);
    }
}
