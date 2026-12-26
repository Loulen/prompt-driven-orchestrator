//! A node one input of which is marked `required`, when the branch that feeds it is not taken.

use super::decides;

/// It is pruned, whatever else would feed it. While one branch may still feed the input, it waits,
/// but not for a node on demand that nobody launched.
#[test]
fn a_required_input_that_can_no_longer_come() {
    decides(
        r#"
start -> gen
start -> x
gen -> n.must when {"go": {"eq": true}}
x -> n.may
n -> end
node {"id": "n", "inputs": [{"name": "must", "required": true}, {"name": "may"}]}
"#,
        r#"
> run_started
  ready: gen, x
> node_started gen#1
  ready: x
> node_started x#1
> node_completed gen#1 {"read": {"go": false}}
  dead: n
> node_completed n#1 {"skipped": true, "source": "auto_skip_unreachable"}
  releases: park unrouted
"#,
    );
    decides(
        r#"
start -> gen
start -> other
start -> x
gen -> n.must when {"go": {"eq": true}}
other -> n.must when {"go": {"eq": true}}
x -> aside
aside -> n.must
x -> n.may
n -> end
node {"id": "aside", "on_demand": true}
node {"id": "n", "inputs": [{"name": "must", "required": true}, {"name": "may"}]}
"#,
        r#"
> run_started
  ready: gen, other, x
> node_started gen#1
  ready: other, x
> node_started other#1
  ready: x
> node_started x#1
> node_completed gen#1 {"read": {"go": false}}
> node_completed other#1 {"read": {"go": false}}
  dead: n
"#,
    );
    // An input that only a node on demand feeds prunes nothing.
    decides(
        r#"
start -> x
x -> aside
aside -> n.must
x -> n.may
n -> end
node {"id": "aside", "on_demand": true}
node {"id": "n", "inputs": [{"name": "must", "required": true}, {"name": "may"}]}
"#,
        r#"
> run_started
  ready: x
> node_started x#1
"#,
    );
}
