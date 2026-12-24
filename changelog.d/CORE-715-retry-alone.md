---
level: patch
---

- Retry on a node while another node of the same Run was finishing could launch a node twice, be
  refused with "still live", or leave the Run running for good on a loop's old lap. A Retry now
  waits for the launches under way in its Run, and nothing else is launched there until it is done.
