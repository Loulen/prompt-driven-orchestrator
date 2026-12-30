---
level: patch
---

- In a bounded loop, a node fed by several nodes of the loop now waits for them at every lap, not
  at the first one only. It used to start on the first of them from lap 2 on, and judged what the
  others had written a lap earlier, or left the Run running with nothing at work. A node after the
  loop waits the same way for the nodes that feed it, and a branch not taken at a lap never holds
  anyone.
- A node still at work when its loop starts another lap now runs that lap too once it is done, when
  the lap leads to it. It used to miss it. This can add one execution per node and lap.
- A route forced to a branch that was not taken now always runs its target, then what follows it. On
  a halted Run, the target or the node after it was sometimes skipped again before the target
  started. On a Run waiting for a route, on a failed one, or while another branch worked, nothing
  was launched and the Run could stay running with nothing at work.
- On a Run waiting for a route or stopped at the cap of a loop, a branch not taken no longer stays
  skipped once you edit its condition and re-open the Run, start one of its nodes by hand, or raise
  the cap: what follows it runs.
- A Run paused just as a loop starts another lap goes on after Resume. Nothing started any more, and
  the Run stayed running with nothing at work, or waited for you on a launch reported as aborted. A
  pause that falls during the launch of the next node now leaves the Run paused, and Resume launches it.
- `pdo run region <run> <loop> --bump N` gives N more laps to a loop whose cap is a number too, where
  it did nothing. For a cap given by a variable, a bump of several laps gave one only.
- In a loop whose cap is a variable, a condition that reads this variable, such as an exit at the
  last lap, now follows the cap in force: raised or lowered by hand, or by a Retry before the loop.
  The exit used to fire at the former last lap, along with the next one.
- In a loop with a cost cap, two nodes that end almost together no longer leave the Run waiting on
  "budget reached" while the next lap runs, after which it never completed. A lap that started under
  the cap runs to its end, and the cap holds the one after it.
- A Run waiting on an exhausted loop keeps saying so when you resume it, re-open it or set the same
  cap again. It could name a node before the loop and advise a route from it. Without a loop, the
  message names the node whose routing left no way to the end, not one before it.
- A route forced from a node out of a loop always starts its target, even when another node of the
  loop ran out of laps on a refusal. The Run then waits for you and names that loop and its cap: it
  does not complete, on a Resume, a Reopen or a Retry of the target either, and a node that ends
  later beside the loop no longer replaces that reason. One more lap given to the loop from there
  runs before the Run ends.
