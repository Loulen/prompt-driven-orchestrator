---
level: patch
---

- A Run cancelled just as it ends no longer answers "halted" to then show "completed": it stays halted, or, if it had already ended, the cancel is refused and the Run stays completed.
- A Run paused just as it ends, or parked because a loop ran out of laps, no longer shows as completed: it ends on resume, or waits for you. If it had already ended, the pause is refused.
- The same holds when a node ends its Run with `pdo fail` (with `auto_fail`) or `pdo skip`: a cancel or a pause accepted at that moment is no longer lost. On a paused Run, the failure or the skip takes effect on resume.
