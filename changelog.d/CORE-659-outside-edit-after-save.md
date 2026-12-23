---
level: patch
---

- A pipeline file edited outside PDO right after a save in PDO is no longer missed: PDO says so and keeps the edit as a version. A save that PDO reads again several times no longer passes for such an edit.
