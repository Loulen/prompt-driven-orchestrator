---
level: patch
---

- A node where several branches meet now reads only the branches whose edge fired. A node that ran
  but whose conditional edge into it did not match is no longer handed as an input: its agent is
  told "the branch from its upstream was not taken in this Run", and a script gets an empty
  `PDO_INPUT_<PORT>` for it, so a port fed by several conditional edges carries the file of the
  edge that fired. The node panel's inputs list the same branches, for a past lap too. Inside a
  loop, a lap no longer reads a member that only ran at an earlier lap.
  A loop exit that never fired (the loop ran out of laps) is now not taken for the node it feeds:
  add an `else` edge to keep reading the last lap. A script that scanned every upstream folder to
  find the fired branch can drop that workaround.
