---
level: patch
---

- A Run halted by an edge into `End` with a `reason:` now marks the branches it did not take as
  Skipped, as a completed Run does: they say why they did not run and offer their run button.
  Forcing a route or reopening the Run takes those skips back, so the branch can still run.
