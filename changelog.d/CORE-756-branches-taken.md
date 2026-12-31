---
level: minor
---

- The panel of an edge opens on "In this run": whether the edge was taken, lap by lap, the latest
  first, with the value its condition read. An unconditional edge, an `else` and a "limit reached"
  edge say it too, and two edges between the same nodes each have their own answer. A route forced
  by hand reads "taken, forced", and an edge whose target still waits names the nodes it waits for.
  A lap that is not over reads "not judged yet"; one whose output is gone, or whose edge was drawn or
  rewritten since, reads "cannot be judged". Finished and archived Runs answer too.
- On the canvas of a Run, the edges the latest lap took are green, the ones it did not are faded,
  and the condition of a forced one ends with "forced". The Path of the Chat mode reads the same
  answer.
- An edge no longer reads as taken because its target ran by another way.
- `pdo run branches <run-id>` and `GET /runs/{run_id}/branches` give the same answers.
- On any canvas, edges between the same two nodes no longer hide each other: they run side by side,
  each with its own condition.
