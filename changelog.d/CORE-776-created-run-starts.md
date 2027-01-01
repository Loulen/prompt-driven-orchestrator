---
level: patch
api: patch
---

- A Run created just before PDO stopped starts by itself when PDO is back, whoever created it: by
  hand, by a Trigger or by an extension, and even when its first node was recorded as started but
  its session had not opened yet. It used to show Running with nobody at work, then to wait
  for the user after two minutes. Its extensions are told of it and its Runner is asked for before
  its first node starts; a Run paused in between has its creation finished when it is resumed. For
  extension authors: `on_create` and `on_create_with_data` may come twice for the same Run, and the
  reference now says so.
- A node that could not be launched says why, down to the first cause. On a Runner provided by an
  extension, the reason used to stop at `seed batch 1/1 of run ...`. A node started by hand (the
  Start button, `pdo node start`) now says it too, at once: it used to answer "started", then to
  show "session_died" with a wrong cause. The node's panel then reads "Launch failed", or "Launch
  unanswered" when its Runner did not answer, instead of "Session died".
- A node started by hand on a Runner slow to answer no longer holds back the nodes of every other
  Run until its launch ends.
- A node started by hand just as its Run is paused is refused with the reason, and no session opens.
  The answer used to be "started" while its agent was stopped at once.
- A node started again just after its Run ended keeps its agent. The clean-up of ended Runs could
  stop it a few seconds later, mostly on a Runner provided by an extension while a process of
  another ended Run was slow to stop; the node then read "Session died".
