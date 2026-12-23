//! What the Pipeline Manager is told it can do, tried.

use pdo_kernel::Actor;
use pdo_run::application::node::prompt::{build_manager_preamble, RunNameHint};

use crate::fakes::world;

/// Every command its manual shows is one the daemon takes, those of a loop first.
#[tokio::test]
async fn the_commands_of_the_manual_exist() {
    let manual = build_manager_preamble("r1", "http://daemon:1", RunNameHint::UserProvided);
    let mut shown = Vec::new();
    let lines: Vec<_> = manual.lines().map(str::trim).collect();
    for call in lines.windows(3) {
        let example = call[2].strip_prefix("-d '");
        let Some(example) = example.and_then(|line| line.strip_suffix('\'')) else {
            continue;
        };
        let sent = [
            "curl -X POST http://daemon:1/runs/r1/commands \\",
            "-H 'Content-Type: application/json' \\",
        ];
        assert_eq!(call[..2], sent, "{example}");
        let example = example.replace("<USD>|null", "null").replace("<N>", "1");
        let example: serde_json::Value = serde_json::from_str(&example).expect(&example);
        shown.push(example["kind"].as_str().unwrap().to_string());
        let command = serde_json::from_value(example).unwrap();
        // An unknown command or a missing field answers 400 before the Run is looked for.
        let runs = world().runs;
        let answer = Box::pin(runs.run_command(&Actor::LocalOperator, "r1".into(), command)).await;
        assert_ne!(answer.status(), 400, "{shown:?}");
    }
    let expected = "bump_region end_region set_region_max_cost set_region_max_iter resume_run \
                    kill_node restart_node mark_node_done release_node_completion inject_artifact \
                    cleanup_run rename_run start_node extend_cycle";
    assert_eq!(shown.join(" "), expected);
    let mut sections = manual.split("\n### ");
    let cleanup = sections.find(|section| section.contains(". cleanup_run\n"));
    let warned = "**Never call `cleanup_run` on your own initiative.**";
    assert!(cleanup.unwrap().contains(warned));
}
