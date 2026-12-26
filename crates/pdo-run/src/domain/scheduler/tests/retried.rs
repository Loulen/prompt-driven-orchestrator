//! A loop after a Retry of the node before it (CORE-681).

use super::*;

/// The Retry resets the loop and opens its next lap: its members run that lap, whoever starts them.
/// Lap 1 again would see its way back dropped as an old lap, and the Run would stay there.
#[test]
fn a_loop_after_a_retry_of_the_node_before_it() {
    let graph = r#"
start -> gen
gen -> build
build -> check
check -> build when {"verdict": {"eq": "FAIL"}}
check -> end when {"verdict": {"eq": "PASS"}}
loop {"id": "fix", "kind": "bounded", "members": ["build", "check"], "max_iter": 3}
"#;
    decides(
        graph,
        r#"
> run_started
  ready: gen
> node_started gen#1
> node_completed gen#1
  routes: lap 1 of 3 in fix, start build#1
  ready: build
> loop_iter_started {"loop_node_id": "fix", "iter": 1, "max_iter": 3}
  ready: build
> node_started build#1
> node_completed build#1
  routes: start check#1
  ready: check
> node_started check#1
> node_completed check#1 {"read": {"verdict": "FAIL"}}
  routes: lap 2 of 3 in fix, start build#2
> loop_iter_started {"loop_node_id": "fix", "iter": 2, "max_iter": 3}
> node_started build#2
> node_stopped build#2
> node_invalidated build
  ready: build#2
> node_invalidated check
  ready: build#2
> node_invalidated gen
  ready: gen
> command_issued {"command": "set_region_max_iter", "region_id": "fix", "max_iter": 5}
  ready: gen
> loop_iter_started {"loop_node_id": "fix", "iter": 3, "max_iter": 5, "relap_from": 2}
  ready: gen
> node_started gen#2
> node_completed gen#2
  routes: start build#3
  ready: build#3
> node_started build#3
> node_completed build#3
  routes: start check#3
  ready: check#3
> node_started check#3
> node_completed check#3 {"read": {"verdict": "FAIL"}}
  routes: lap 4 of 5 in fix, start build#4
"#,
    );
    // The cap is lowered under that lap before it starts: nothing routes to it, a later pass plays it.
    // A Retry gives one lap at least.
    decides(
        graph,
        r#"
> run_started
  ready: gen
> loop_iter_started {"loop_node_id": "fix", "iter": 2, "max_iter": 3}
  ready: gen
> node_started build#2
  ready: gen
> node_invalidated build
  ready: gen
> loop_iter_started {"loop_node_id": "fix", "iter": 3, "max_iter": 5, "relap_from": 2}
  ready: gen
> command_issued {"command": "set_region_max_iter", "region_id": "fix", "max_iter": 2}
  ready: gen
> node_started gen#2
> node_completed gen#2
  ready: build#3
"#,
    );
}
