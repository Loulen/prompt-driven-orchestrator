---
level: patch
---

- Fixed: on a remote Runner, a Run clones, fetches and pushes with the git identity of its Project,
  as New Run announces, also after a daemon restart or once the Run is resumed.
