---
level: patch
---

- A Retry could still launch a node twice, be refused with "still live", or leave the Run running
  for good on a loop's old lap when a node of the same Run was finishing, or a command was moving
  the Run forward, at the same moment. A Retry now waits for the launches under way in its Run, and
  nothing else is launched there until it is done.
