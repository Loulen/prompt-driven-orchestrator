---
level: patch
---

- A cancelled Run stays cancelled when the provider of its lost Runner relaunches one of its nodes,
  before or during the cancel. The relaunch is refused (`relaunch_refused`) with the Run's status,
  for any Run that ended. Only a person reopens such a Run, with "Relaunch node".
- A Run moved to another Runner while it was ended names that Runner, no longer the lost one, once
  a person reopens it or when the relaunch is refused.
- A Runner lost while it launches a node loses that node like any other: it reads "Runner lost" and
  its provider can relaunch it. Until the loss is declared, its reason code is `runner_unreachable`,
  no longer `spawn_aborted`.
- A Run cancelled while it is cloned on the Runner it was just given names no Runner: it never
  went there.
