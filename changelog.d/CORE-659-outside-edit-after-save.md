---
level: patch
---

- PDO no longer misses what you edit in a pipeline file outside PDO right after a save. It said nothing, and the next save erased that edit for good. PDO now says within a few seconds that the file changed, and keeps your edit as a version. A save that PDO reads again several times no longer passes for such an edit.
