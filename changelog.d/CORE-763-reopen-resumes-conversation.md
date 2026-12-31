---
level: minor
---

- **Reopen takes the conversation up again.** On an interrupted agent node, "Reopen" resumes the
  agent where it was, at the same iteration: it keeps the partial files and the nodes after it, and
  asks for no confirmation. It used to start a new agent. When the node stopped because its outputs
  were refused, its work conflicted or its delivery failed, the agent is told why, in its own
  session if it is still there. When no conversation can be resumed, a new agent starts on the
  partial files and a message says why. When the harness is missing or unknown, nothing starts and
  the node says so, instead of "Session died", also when a Run set aside resumes on a Runner without
  it: once the harness is there, "Reopen" resumes the agent, which asks its question again if it was
  waiting for an answer. Every gesture named "Retry" still starts afresh, and so does "Reopen" on a
  script node. `pdo node recover` does the same as the button. A role that grants "retry" but not
  "recover" on a node sees "Reopen" greyed out.
- **A Run set aside keeps the whole conversation of its agents.** What was said in the last seconds
  before could be missing once the Run resumed, and lost for good on the same Runner. The Runner now
  sends all of it before the sessions stop; when it cannot, the set aside is refused and the
  sessions go on. A `pi` conversation is no longer damaged when its Run resumes on a Runner whose
  path is longer or shorter.
- **A Retry goes to its end when its page is closed or reloaded.** Its node could be left pending,
  with nothing started and no cause shown.
- **An answer that could not be delivered stays announced** on the node until its agent is back,
  also after a "Reopen" that was refused.
- **A refused `pdo complete` says the node is interrupted, not failed**, and that a person can
  reopen it: the agent no longer reports a dead end.
