---
level: patch
---

- A `claude` node no longer loses two minutes, or hangs for ever in a subagent, on an `rm` whose
  target Claude Code cannot read (`rm -f $DIR/*.png`, `cd /tmp/x; rm shots/*`): PDO refuses it at
  once and tells the agent how to write it, and the preamble says how to delete files. What Claude
  Code lets through still runs.
- Any other permission question Claude Code leaves on the screen of a `claude` node, at any moment
  of its session, now shows "Awaiting you" within seconds, with what to do in the terminal, instead
  of a misleading "Running". The wait lifts once the question is answered. A question that counts
  down to its own refusal alerts nobody.
