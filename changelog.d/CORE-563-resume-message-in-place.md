---
level: patch
---

- `pdo node recover` on the same Runner now tells the agent that its session was resumed: its last
  command may have been cut, and the background tasks, services and files under `/tmp` of its node
  may be gone. It checks them and carries on by itself, instead of sitting idle until someone writes
  to it. A node that was waiting for a person waits again after a recover, with the same question
  and proposed answers, and its agent is told to keep waiting; so does a node relaunched after its
  Runner was lost.
