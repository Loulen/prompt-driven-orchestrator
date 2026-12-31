---
level: minor
---

- **Reopen takes the conversation up again.** On an interrupted agent node, "Reopen" resumes the
  agent where it was, at the same iteration: it keeps the partial files and the nodes after it, and
  asks for no confirmation. It used to start a new agent. When the node stopped because its outputs
  were refused, its work conflicted or its delivery failed, the agent is told why, in its own
  session if it is still there. When no conversation can be resumed, a new agent starts on the
  partial files and a message says why. Every gesture named "Retry" still starts afresh, and so does
  "Reopen" on a script node. `pdo node recover` does the same as the button. A role that grants
  "retry" but not "recover" on a node sees "Reopen" greyed out.
