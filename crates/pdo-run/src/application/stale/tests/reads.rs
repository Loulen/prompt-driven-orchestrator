//! What the sweep reads before it decides.

use pretty_assertions::assert_eq;

use super::*;

/// The nodes with a session to look at: those at work, and those whose agent waits in its session.
#[test]
fn the_nodes_that_hold_a_session() {
    let waits = |cause| format!("> node_awaiting_user work#2 {{\"cause\": \"{cause}\"}}");
    let held = |waiting| Some(("work".to_string(), 2, waiting));
    for (then, expected) in [
        (String::new(), held(false)),
        (waits("declared"), held(true)),
        (waits("turn_ended"), held(true)),
        (waits("completion_not_released"), held(true)),
        (waits("children_pending"), None),
        ("> node_completed work#2".into(), None),
        ("> node_interrupted work#2 {\"reason\": \"\"}".into(), None),
        (
            "> node_completed work#2\n> node_waiting work#3".into(),
            None,
        ),
    ] {
        let journal = format!("> run_started\n> node_started work#2\n{then}");
        let (events, mut run) = (journal::events(&journal), journal::run(&journal));
        assert_eq!(
            session_holding_nodes(&events, &run).pop(),
            expected,
            "{then}"
        );
        run.nodes.get_mut("work").unwrap().set_aside = true;
        assert_eq!(
            session_holding_nodes(&events, &run),
            [],
            "{then}, set aside"
        );
    }
}

/// Every item of a collection at work is looked at, whatever its node reads, and each on its own wait
/// (CORE-670).
#[test]
fn the_items_that_hold_a_session() {
    let items = |then: &str| {
        let journal = format!(
            r#"> run_started
> collection_started {{"region_id": "fan", "entry": "work", "members": ["work"], "total_items": 3}}
> node_started work#1
> node_started work#2
> node_started work#3
{then}"#
        );
        let held =
            session_holding_nodes(&journal::events(&journal), &journal::run(&journal)).into_iter();
        held.map(|(_, item, waits)| (item, waits))
            .collect::<Vec<_>>()
    };
    assert_eq!(items(""), [(1, false), (2, false), (3, false)]);
    assert_eq!(items("> node_completed work#3"), [(1, false), (2, false)]);
    let asks = r#"> node_awaiting_user work#1 {"cause": "declared"}
> node_awaiting_user work#2 {"cause": "children_pending"}"#;
    assert_eq!(items(asks), [(1, true), (3, false)]);
}

/// `stored`, then the environment, then off. A word that means nothing is not a no.
#[test]
fn completing_at_the_end_of_a_turn_is_asked_for() {
    let resolved = [None, Some(0), Some(1), Some(7)].map(autocomplete_turn_end_with);
    assert_eq!(resolved, [false, false, true, true]);
    let words = |words: &str| words.split(',').map(parse_bool_setting).collect::<Vec<_>>();
    assert_eq!(words("1,true,YES, on "), [Some(true); 4]);
    assert_eq!(words("0,False,no,off"), [Some(false); 4]);
    assert_eq!(words("maybe,,2"), [None; 3]);
}

/// Only the end of a long transcript is read, with the time of its last line.
#[test]
fn the_end_of_a_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    assert!(read_transcript_tail(&path).is_none());
    let written = after(1, 0.0);
    let read = |text: String| {
        std::fs::write(&path, text).unwrap();
        let file = std::fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(written).unwrap();
        let tail = read_transcript_tail(&path).unwrap();
        assert_eq!(tail.mtime, written);
        tail.text
    };
    let window = "x".repeat(256 * 1024 - 4);
    assert_eq!(read("short".into()), "short");
    assert_eq!(read(format!("{window}end\n")), format!("{window}end\n"));
    // Cut in the middle of a letter.
    let long = read(format!("before\u{e9}{}end\n", &window[1..]));
    assert_eq!(long, format!("\u{fffd}{}end\n", &window[1..]));
}

/// The outputs of a node hold when its pipeline can be read and says so.
#[test]
fn the_outputs_of_a_node() {
    let dir = tempfile::tempdir().unwrap();
    let pipeline = dir.path().join("pipeline.yaml");
    let valid = |iter| validate_outputs(&pipeline, "work", iter, dir.path());
    assert!(!valid(1), "no pipeline");
    std::fs::write(&pipeline, "name: [").unwrap();
    assert!(!valid(1), "not a pipeline");
    let graph = crate::domain::graph_text::pipeline("start -> work\nwork -> end");
    std::fs::write(&pipeline, graph.to_string()).unwrap();
    assert!(!valid(1), "nothing written");
    let lap = dir.path().join("work/iter-1/out");
    std::fs::create_dir_all(&lap).unwrap();
    std::fs::write(lap.join("output.md"), "done").unwrap();
    assert_eq!([valid(1), valid(2)], [true, false]);
}
