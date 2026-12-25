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
- A route forced on a halted Run now always runs its target. The target was sometimes skipped again
  before it started, and the Run stayed running with nothing at work.
