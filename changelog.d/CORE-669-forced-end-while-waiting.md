---
level: patch
---

- With "wait for started nodes" on, a Run no longer forgets how it reached End while another node
  works: a route forced to End completes it, and a loop that leaves through another member than the
  one closing the lap ends it as it left, halted with its reason or completed. Some Runs that ended
  completed over a loop that gave up now end halted.
