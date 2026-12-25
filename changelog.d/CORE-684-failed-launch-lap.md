---
level: patch
---

- In a loop, a node whose launch fails at lap 2 or later (a missing `claude`, a worktree git cannot make) now stays at that lap instead of going back to lap 1. Reopen, Retry, Restart, Recover and Start all start that lap and the loop goes on: before, some were refused, and others left the Run running for good or ended it with a lap missing. The node panel shows the lap that failed, and the earlier laps can still be picked.
- The node panel no longer shows the prompt of another iteration, nor "Loading" for ever: an iteration that never started says "No prompt", and its own prompt appears once it starts.
- A node started again from a terminal or another browser while its panel is open unfolds its terminal, instead of keeping it folded and marked "ended".
