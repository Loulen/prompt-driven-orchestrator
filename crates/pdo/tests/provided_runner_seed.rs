//! A Run on a provided Runner whose artifacts outgrow one frame of the link
//! (CORE-504): the seed before a launch goes in several `Seed`s, so the link,
//! which breaks on a frame over 16 MiB as a WebSocket transport's does, stays
//! up and the next node launches.

use std::time::Duration;

use crate::provided_runner::{create_run, events, fixture_of, wait_for, worktree};

/// `start → a → b → c → end`, three scripts.
const YAML: &str = r#"name: two-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: a
    name: a
    type: script
    outputs:
      - name: out
  - id: b
    name: b
    type: script
    outputs:
      - name: out
  - id: c
    name: c
    type: script
    outputs:
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: a, port: in }
  - source: { node: a, port: out }
    target: { node: b, port: in }
  - source: { node: b, port: out }
    target: { node: c, port: in }
  - source: { node: c, port: out }
    target: { node: end, port: result }
"#;

/// A script leaving two 5 MB captures beside its output: each Fin de nœud
/// stays under a frame, the two nodes together do not.
fn heavy(node: &str) -> String {
    format!(
        "#!/usr/bin/env bash\nset -euo pipefail\n\
         out=\"$(dirname \"$PDO_OUTPUT_OUT\")\"\n\
         head -c 5000000 /dev/urandom > \"$out/capture-1.bin\"\n\
         head -c 5000000 /dev/urandom > \"$out/capture-2.bin\"\n\
         printf 'output of {node}\\n' > \"$PDO_OUTPUT_OUT\"\n"
    )
}

#[tokio::test]
async fn a_node_launches_on_a_runner_once_the_runs_artifacts_outgrow_a_frame() {
    let c = "#!/usr/bin/env bash\nset -euo pipefail\nprintf 'c ran\\n' > \"$PDO_OUTPUT_OUT\"\n";
    let f = fixture_of(
        YAML,
        vec![("a", heavy("a")), ("b", heavy("b")), ("c", c.to_string())],
        |_| {},
    )
    .await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(120),
        |r| {
            r["status"] == "completed"
                || r["status"] == "failed"
                || r["nodes"]["c"]["status"] == "interrupted"
        },
    )
    .await;
    assert_eq!(run["status"], "completed", "{run:#}");
    assert_eq!(run["nodes"]["c"]["status"], "completed", "{run:#}");

    let events = events(&f.daemon, &run_id).await;
    let text = serde_json::to_string(&events).unwrap();
    assert!(!text.contains("spawn_aborted"), "{text}");
    assert!(!text.contains("runner_lost"), "{text}");
}

/// `start → g → end`, `g` declaring a walkthrough image.
const IMAGE_YAML: &str = r#"name: image-on-runner
version: "1.0"
nodes:
  - id: start
    name: Start
    type: start
    outputs:
      - name: user_prompt
  - id: g
    name: g
    type: script
    outputs:
      - name: walk
        port_type: image
      - name: out
  - id: end
    name: End
    type: end
    inputs:
      - name: result
edges:
  - source: { node: start, port: user_prompt }
    target: { node: g, port: in }
  - source: { node: g, port: out }
    target: { node: end, port: result }
"#;

/// A declared output over the link's 8 MiB file limit stays on the Runner
/// (CORE-504): the completion ships its note in its place, the port is
/// written, and the node completes instead of failing its output validation.
#[tokio::test]
async fn a_declared_output_too_large_to_ship_completes_the_node_with_its_note() {
    let g = "#!/usr/bin/env bash\nset -euo pipefail\n\
             mkdir -p \"$PDO_OUTPUT_WALK\"\n\
             head -c 9437184 /dev/urandom > \"$PDO_OUTPUT_WALK/walkthrough.gif\"\n\
             printf 'g ran\\n' > \"$PDO_OUTPUT_OUT\"\n";
    let f = fixture_of(IMAGE_YAML, vec![("g", g.to_string())], |_| {}).await;
    let run_id = create_run(&f.daemon).await;
    let run = wait_for(
        &f.daemon,
        &run_id,
        "the Run to end",
        Duration::from_secs(120),
        |r| {
            r["status"] == "completed"
                || r["status"] == "failed"
                || r["nodes"]["g"]["status"] == "interrupted"
        },
    )
    .await;
    assert_eq!(run["nodes"]["g"]["status"], "completed", "{run:#}");

    let walk = worktree(&f.daemon, &run_id).join(".pdo/artifacts/g/iter-1/walk");
    assert!(!walk.join("walkthrough.gif").exists());
    let note = std::fs::read_to_string(walk.join("walkthrough.gif.not-shipped.md")).unwrap();
    assert!(note.contains("9437184 bytes"), "{note}");
}
