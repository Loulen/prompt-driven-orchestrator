---
level: patch
---

- Archiving a Run keeps the name and the status of its open tab, and End keeps its check when the Run had completed. Opening an archived Run, or reloading its page, no longer shows its pipeline's name first.
- A node still at work when its Run is archived reads stopped from then on: its timer no longer runs on.
