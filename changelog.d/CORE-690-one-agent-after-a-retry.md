---
level: patch
---

- A Retry pressed while a node's session is still being created (a slow machine, after a wait for a
  free session slot, a Restart or a recovery) leaves one agent at work: the late session is stopped
  when it arrives. Two agents used to work in the same folder, the first one absent from the Run
  view. A Stop pressed while `pdo node recover` creates the session leaves none either, and a node
  stopped while its Run resumes after being set aside stays stopped.
- A terminal open while the session of its node is still being created on the daemon's machine (a
  Retry on a slow machine) attaches by itself once the session exists. It used to stay on "Terminal
  connection closed" until Reconnect was pressed.
