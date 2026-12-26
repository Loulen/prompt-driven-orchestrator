---
level: patch
---

- In the conditions of an edge, a value can be typed by hand again: a list under `in` or `not in`
  reads `PASS, FAIL` as you type it, instead of filling up with brackets and quotes, and a decimal
  such as `1.5` is no longer saved as `15`. The numbers of a list are now saved as numbers, so
  `iter in 3, 4` matches laps 3 and 4. A list of numbers saved before this version keeps its quotes
  (`["3","4"]` in the Value field) and still never matches a number: type it again to repair it.
- `pdo pipeline draft save` now lands on an edge whose condition was edited in the editor, and on
  an output added there: it answered "saved" while the draft kept the old value. Its answer names
  only what changed in the draft: "unchanged" when the same edge was edited again since the last
  `draft show`.
