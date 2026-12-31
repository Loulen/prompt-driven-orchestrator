---
level: minor
---

- In the Chat view, the Path of a Run with no node at work ends with the last node that ran, then one
  sentence: "The Run reached End", "The Run was cancelled", "The Run failed" or "The Run waits for
  you". "Current node" is kept for a node at work or that waits for you.
- When a loop is out of laps, "Add laps...", "Continue to ..." and "Cancel run" follow that sentence,
  even while another node is at work.
- A skipped node says "Skipped." and why, in the conversation and in the Path when you open it. The
  Chat view opens on the last node that ran, not on a skipped one.
- The prompt of a node that was skipped before it ran is no longer requested, which answered with an
  error.
- In the Path, the card of a next node sits under its arrow, and a node that waits for its first session
  slot is no longer listed among those that ran.
