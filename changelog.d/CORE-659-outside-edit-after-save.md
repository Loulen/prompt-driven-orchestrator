---
level: patch
---

- PDO no longer misses what you edit in a pipeline file outside PDO right after a save. It said nothing, and the next save erased that edit for good. PDO now needs about a second to notice the edit, then says that the file changed and keeps the edit as a version. A save made in PDO within that second still erases it, as before. A save that PDO reads again several times no longer passes for an outside edit.
