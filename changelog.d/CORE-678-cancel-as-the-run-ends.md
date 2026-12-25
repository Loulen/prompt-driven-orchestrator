---
level: patch
---

- A Run cancelled just as it ends no longer answers "halted" to then show "completed": it stays halted, or, if it had already ended, the cancel is refused and the Run stays completed.
- A Run paused just as it ends, or parked because a loop ran out of laps, no longer shows as completed: it ends on resume, or waits for you. If it had already ended, the pause is refused.
