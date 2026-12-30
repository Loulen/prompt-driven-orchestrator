---
level: patch
---

- A cancelled Run stays cancelled when the provider of its lost Runner relaunches one of its nodes,
  before or during the cancel. The relaunch is refused (`relaunch_refused`) with the Run's status,
  for any Run that ended. Only a person reopens such a Run, with "Relaunch node".
