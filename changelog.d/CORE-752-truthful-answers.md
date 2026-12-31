---
level: minor
---

- The answers of `force_route`, `resume_run`, `reopen_run`, `bump_region`, `end_region`,
  `set_region_max_iter`, `set_region_max_cost` and `extend_cycle` carry `run_status`, the state of
  the Run after the command. They say `noop` only when no node started and the Run is in the same
  state: a command that completed the Run, parked it or set it going again no longer says `noop`, nor
  does a forced route whose target waits for other branches. `pdo run resume`, `reopen`,
  `force-route` and `region` print that state, or why nothing started.
- A Run that waits on a loop closed by `end_region` says that the loop is closed and names the node to
  force the route from, instead of advising to raise its cap. Giving laps or a cap to a closed loop
  answers the same, and leaves the Run as it is.
- The prompt of a node after a collection whose list was empty says so, instead of announcing an input
  that is not available yet.
