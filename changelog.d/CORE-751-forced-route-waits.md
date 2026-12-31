---
level: minor
---

- A route forced to a node or to End replaces the condition of an edge, not the wait: the target
  starts once the branches still at work that lead to it are done, and reads their results. Forced to
  End, the Run completes after them instead of stopping their agents. A branch that can no longer
  reach the target is not waited for. Start on the target still launches it at once.
- The answer of `force_route` names the nodes the target waits for (`waits_for`), and so does
  `pdo run force-route`.
- After a forced route, a Run left without any way to End is no longer parked while the target of
  that route is about to start.
- Lowering the cap of a loop under its current lap, or a Retry before the loop that opens a lap past
  the cap, no longer leaves that lap half done: it goes to its end, no other lap starts, and the Run
  then waits for its user, out of laps.
- A node that failed or was stopped in a lap holds the exits of its loop open: a new cap on that loop
  no longer replaces the reason the Run waits for with "unrouted", skips the nodes after the loop nor
  starts a stopped node again.
- A Run left waiting by a node its user stopped names that node ("blocked behind: ...") as soon as
  the last other node ends, instead of the loop or the node that comes after it.
- A route forced in a Run that waits behind a node its user stopped leaves that node stopped: the
  answer names it, and the Run waits for its user at once instead of reading "running" with nothing
  at work. Forced in a cancelled Run, the route starts again the nodes the cancel stopped.
