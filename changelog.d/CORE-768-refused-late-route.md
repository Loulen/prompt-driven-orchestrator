---
level: minor
---

- A route forced to a node whose next node already ran, or is at work, is refused: "Continue to ...",
  `pdo run force-route` (exit 1) and `force_route` (`409`, `next_node_already_ran`) name the node that
  ran and send to the Start button of the target. Nothing is written, and a Run that is over stays
  over. It used to answer that the Run completed, or to start the target though nothing would read
  it. A next node that ran in an earlier lap only, or that was skipped, failed or stopped, refuses
  nothing.
- A route forced from a node of a loop to another node of that loop starts it in the lap in progress,
  though it ran an earlier lap. It used to start nothing and leave the Run "running" with nothing at
  work.
